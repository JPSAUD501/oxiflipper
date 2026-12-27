// SPDX-License-Identifier: GPL-3.0-only

use embassy_futures::{
    poll_once,
    select::{Either, select},
};
use embassy_time::{Duration, Instant, Timer};
use embassy_usb::{
    Builder, Config, EndpointOptions, Handler, InterfaceAltBuilder, UsbDevice, UsbVersion,
    control::{InResponse, OutResponse, Request},
    descriptor::{SynchronizationType, UsageType},
    driver::{Direction, Driver, Endpoint, EndpointAddress, EndpointIn, EndpointInterval, EndpointType},
    types::StringIndex,
};

use crate::{GAP, Gone, Line, RELEASE};

/// The control channel moves this much in each packet.
const CONTROL_PACKET: u8 = 8;
/// In the descriptors of USB. The computer asks for it first.
const DEVICE: u8 = 1;
/// Nobody may wake a computer before 5 ms of silence, and after 3 of them it counts as asleep.
const REST_OF_SILENCE: Duration = Duration::from_millis(3);

/// What a role answers when the computer asks something that is not of every device. `None` refuses it.
pub(crate) trait Role {
    /// The computer starts over.
    fn reset(&self) {}
    /// The computer set the device up, or woke, and is there from now on.
    fn begins(&self) {}
    fn told(&self, line: &Line, request: Request, data: &[u8]) -> Option<()>;
    fn asked<'a>(&'a self, request: Request, room: &'a mut [u8]) -> Option<&'a [u8]>;
    /// A name that is only of this role, by its number.
    fn text(&self, _: u8) -> Option<&str> {
        None
    }
}

/// Where a role lives for as long as the computer sees it.
pub struct Room<'d, S> {
    pub(crate) line: Line,
    pub(crate) state: S,
    pub(crate) pages: Pages,
    pub(crate) requests: Option<Requests<'d>>,
}

/// What the computer reads and writes on the control channel.
pub(crate) struct Pages {
    /// Two serial ports take 141.
    configuration: [u8; 144],
    capabilities: [u8; 16],
    /// The longest name that USB has takes 254, and Embassy leaves one byte free.
    control: [u8; 256],
}

/// The device as the computer sees it, which is only there while this runs.
pub struct Device<'d, D: Driver<'d>> {
    usb: UsbDevice<'d, D>,
    line: &'d Line,
}

pub(crate) struct Requests<'d> {
    line: &'d Line,
    role: Option<&'d dyn Role>,
}

impl<S: Default> Default for Room<'_, S> {
    fn default() -> Self {
        let pages = Pages { configuration: [0; _], capabilities: [0; _], control: [0; _] };
        Self { line: Line::new(), state: S::default(), pages, requests: None }
    }
}

impl Pages {
    pub fn builder<'d, D: Driver<'d>>(&'d mut self, driver: D, config: Config<'d>) -> Builder<'d, D> {
        Builder::new(driver, config, &mut self.configuration, &mut self.capabilities, &mut [], &mut self.control)
    }
}

/// What every role has in common, for a device whose parts each have a class.
pub(crate) fn config<'d>(vendor: u16, product: u16) -> Config<'d> {
    let mut config = Config::new(vendor, product);
    config.bcd_usb = UsbVersion::Two;
    config.device_release = RELEASE;
    config.max_packet_size_0 = CONTROL_PACKET;
    config.self_powered = true;
    config.max_power = 500;
    config
}

/// For a device whose class is the one of its interface.
pub(crate) fn plain(config: &mut Config<'_>) {
    config.composite_with_iads = false;
    (config.device_class, config.device_sub_class, config.device_protocol) = (0, 0, 0);
}

/// An endpoint for what goes to the computer, which asks for it every so many milliseconds.
pub(crate) fn add_in<'d, D: Driver<'d>>(
    interface: &mut InterfaceAltBuilder<'_, 'd, D>,
    number: u8,
    kind: EndpointType,
    size: u16,
    interval: u8,
) -> D::EndpointIn {
    let address = EndpointAddress::from_parts(number.into(), Direction::In);
    let every = EndpointInterval::from_ms(interval);
    let endpoint = interface.alloc_endpoint_in(kind, Some(address), size, every, options(kind));
    describe(interface, &endpoint, interval);
    endpoint
}

/// The same for what comes from the computer.
pub(crate) fn add_out<'d, D: Driver<'d>>(
    interface: &mut InterfaceAltBuilder<'_, 'd, D>,
    number: u8,
    kind: EndpointType,
    size: u16,
    interval: u8,
) -> D::EndpointOut {
    let address = EndpointAddress::from_parts(number.into(), Direction::Out);
    let every = EndpointInterval::from_ms(interval);
    let endpoint = interface.alloc_endpoint_out(kind, Some(address), size, every, options(kind));
    describe(interface, &endpoint, interval);
    endpoint
}

pub(crate) fn options(kind: EndpointType) -> EndpointOptions {
    let mut options = EndpointOptions::new();
    options.buffers = places(kind);
    options
}

/// How many packets an endpoint keeps. A bulk one has two, so that one goes while the other is made.
const fn places(kind: EndpointType) -> u8 {
    if matches!(kind, EndpointType::Bulk) { 2 } else { 1 }
}

/// Ends when the computer has taken all that was written. The last of these empty packets finds a place only then, and a
/// computer makes nothing of them.
pub(crate) async fn settle(line: &Line, endpoint: &mut impl EndpointIn) -> Result<(), Gone> {
    for _ in 0..places(endpoint.info().ep_type) {
        line.while_here(endpoint.write_transfer(&[], false)).await?;
    }
    Ok(())
}

pub(crate) fn describe<'d, D: Driver<'d>>(
    it: &mut InterfaceAltBuilder<'_, 'd, D>,
    endpoint: &impl Endpoint,
    interval: u8,
) {
    let (synchronization, usage) = (SynchronizationType::NoSynchronization, UsageType::DataEndpoint);
    it.endpoint_descriptor_raw(&endpoint.info(), interval, synchronization, usage, &[]);
}

impl<'d, D: Driver<'d>> Device<'d, D> {
    pub(crate) fn new(
        mut builder: Builder<'d, D>,
        line: &'d Line,
        requests: &'d mut Option<Requests<'d>>,
        role: Option<&'d dyn Role>,
    ) -> Self {
        builder.handler(requests.insert(Requests { line, role }));
        Self { usb: builder.build(), line }
    }

    pub const fn line(&self) -> &'d Line {
        self.line
    }

    pub async fn run(&mut self) -> ! {
        loop {
            match select(self.usb.run_until_suspend(), self.line.is_stuck()).await {
                Either::First(()) => self.sleep().await,
                Either::Second(()) => {
                    self.usb.disable().await;
                    Timer::after(GAP).await;
                }
            }
        }
    }

    /// For a device that goes away, after its interrupt is off. Embassy's driver keeps in statics that the computer asked
    /// something, and the next device would look for that question without end. So this one still takes it.
    ///
    /// It is not [`run`](Self::run), whose timers only take the waker of a task.
    pub fn finish(&mut self) {
        self.line.ends();
        let _ = poll_once(async {
            loop {
                self.usb.run_until_suspend().await;
                self.usb.wait_resume().await;
            }
        });
    }

    async fn sleep(&mut self) {
        let has_to_wake = async {
            self.line.has_to_wake().await;
            Timer::after(REST_OF_SILENCE).await;
        };
        if let Either::Second(()) = select(self.usb.wait_resume(), has_to_wake).await
            && self.usb.remote_wakeup().await.is_err()
        {
            self.line.stays_asleep();
        }
    }
}

impl Handler for Requests<'_> {
    fn enabled(&mut self, is_enabled: bool) {
        if !is_enabled {
            self.line.starts_over(None);
        }
    }

    fn reset(&mut self) {
        if let Some(role) = self.role {
            role.reset();
        }
        self.line.starts_over(Some(Instant::now()));
    }

    fn configured(&mut self, is_set_up: bool) {
        if let Some(role) = self.role.filter(|_| is_set_up) {
            role.begins();
        }
        self.line.set_up(is_set_up);
    }

    fn suspended(&mut self, is_asleep: bool) {
        if let Some(role) = self.role.filter(|_| !is_asleep) {
            role.begins();
        }
        self.line.sleeps(is_asleep);
    }

    fn remote_wakeup_enabled(&mut self, is_enabled: bool) {
        self.line.allows_waking(is_enabled);
    }

    fn get_descriptor_requested(&mut self, kind: u8, _: u8, _: u16) {
        if kind == DEVICE {
            self.line.was_asked();
        }
    }

    fn get_string(&mut self, index: StringIndex, _: u16) -> Option<&str> {
        self.role?.text(index.0)
    }

    fn control_out(&mut self, request: Request, data: &[u8]) -> Option<OutResponse> {
        self.role?.told(self.line, request, data).map(|()| OutResponse::Accepted)
    }

    fn control_in<'a>(&'a mut self, request: Request, room: &'a mut [u8]) -> Option<InResponse<'a>> {
        self.role?.asked(request, room).map(InResponse::Accepted)
    }
}
