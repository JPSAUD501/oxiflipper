// SPDX-License-Identifier: GPL-3.0-only

//! The cable to a computer. Each function here is one role, which lasts as long as its job, and what the roles are is in
//! `oxiflipper-usb`. A job that ends or is dropped, wherever it is, takes the device away from the computer.

use embassy_futures::select::{Either, select};
use embassy_stm32::{
    Peri, bind_interrupts, interrupt,
    interrupt::InterruptExt,
    peripherals::{PA11, PA12, USB},
    usb,
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_hid::UsbIdentity;
use oxiflipper_usb::{Device, GAP, Room};

use crate::{
    held::Held,
    sleep,
    turns::{Rest, reset},
};

bind_interrupts!(struct Interrupts {
    USB_LP => usb::InterruptHandler<USB>;
});

pub type Cable = oxiflipper_usb::Cable<CriticalSectionRawMutex, Wires>;
type Driver<'d> = usb::Driver<'d, USB>;
pub type Serial<'d> = oxiflipper_usb::Serial<'d, Driver<'d>>;
pub type Reader<'d> = oxiflipper_usb::Reader<'d, Driver<'d>>;
pub type Writer<'d> = oxiflipper_usb::Writer<'d, Driver<'d>>;
pub type Keyboard<'d> = oxiflipper_usb::Keyboard<'d, Driver<'d>>;
pub type SecurityKey<'d> = oxiflipper_usb::SecurityKey<'d, Driver<'d>>;
pub type Disk<'d> = oxiflipper_usb::Disk<'d, Driver<'d>>;
pub type CardReader<'d> = oxiflipper_usb::CardReader<'d, Driver<'d>>;

/// For a computer that stopped reading. One that reads takes a packet about every millisecond.
const LAST_WORDS: Duration = Duration::from_millis(100);

pub struct Wires {
    pub port: Peri<'static, USB>,
    pub minus: Peri<'static, PA11>,
    pub plus: Peri<'static, PA12>,
    /// Since when the computer sees nothing.
    pub quiet_since: Instant,
}

impl Rest for Wires {
    fn rest(&mut self) {
        interrupt::USB_LP.disable();
        // With the registers goes the resistor by which the computer knows that something is there.
        reset(&mut self.port);
        interrupt::USB_LP.unpend();
        self.quiet_since = Instant::now();
    }
}

/// One role's use of the wires, which leaves them at rest for another role of the same job.
struct Plugged<'w>(
    &'w mut Wires,
    #[expect(dead_code, reason = "the block needs its clock until this is dropped")] Held,
);

impl<'w> Plugged<'w> {
    async fn new(wires: &'w mut Wires) -> Self {
        let plugged = Self(wires, sleep::stay_awake());
        Timer::at(plugged.0.quiet_since + GAP).await;
        plugged
    }

    fn driver(&mut self) -> Driver<'_> {
        let Wires { port, minus, plus, .. } = &mut *self.0;
        Driver::new(port.reborrow(), plus.reborrow(), minus.reborrow(), Interrupts)
    }
}

impl Drop for Plugged<'_> {
    fn drop(&mut self) {
        self.0.rest();
    }
}

struct Running<'d>(Device<'d, Driver<'d>>);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        interrupt::USB_LP.disable();
        self.0.finish();
    }
}

async fn during<'d, R>(device: Device<'d, Driver<'d>>, job: impl Future<Output = R>) -> R {
    let mut device = Running(device);
    match select(device.0.run(), job).await {
        Either::First(never) => never,
        Either::Second(result) => result,
    }
}

/// The usual role: one serial port for the command line and for agents, with a session for each program that opens it, as
/// [`Serial::serve`] says. The computer goes on seeing the device between two sessions.
///
/// When a job wants the cable, or the device is locked, the session is dropped. What it had written still arrives, so it
/// can answer and then start a job.
pub async fn command_line(cable: &Cable, name: Option<&str>, session: impl AsyncFn(&mut Serial<'_>)) -> ! {
    loop {
        let mut wires = cable.idle().await;
        let mut room = Room::default();
        let Either::First(mut plugged) = select(Plugged::new(&mut wires), cable.recalled()).await else { continue };
        let (device, [mut port]) = Serial::start(plugged.driver(), &mut room, name);
        let sessions = async {
            select(port.serve(&session), cable.recalled()).await;
            select(port.writer.settle(), Timer::after(LAST_WORDS)).await;
        };
        during(device, sessions).await;
    }
}

/// One port, or two, of which the first is the command line. That one has to go when the cable is [closed](Cable::closed).
pub async fn serial<const PORTS: usize, R>(
    wires: &mut Wires,
    name: Option<&str>,
    job: impl for<'d> AsyncFnOnce([Serial<'d>; PORTS]) -> R,
) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(wires).await;
    let (device, ports) = Serial::start(plugged.driver(), &mut room, name);
    during(device, job(ports)).await
}

pub async fn keyboard<R>(
    wires: &mut Wires,
    identity: &UsbIdentity,
    job: impl for<'d> AsyncFnOnce(Keyboard<'d>) -> R,
) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(wires).await;
    let (device, keyboard) = Keyboard::start(plugged.driver(), &mut room, identity);
    during(device, job(keyboard)).await
}

pub async fn security_key<R>(wires: &mut Wires, job: impl for<'d> AsyncFnOnce(SecurityKey<'d>) -> R) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(wires).await;
    let (device, key) = SecurityKey::start(plugged.driver(), &mut room);
    during(device, job(key)).await
}

/// The image's name is the one of its file, without the ending.
pub async fn disk<R>(
    wires: &mut Wires,
    name: Option<&str>,
    image: &str,
    job: impl for<'d> AsyncFnOnce(Disk<'d>) -> R,
) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(wires).await;
    let (device, disk) = Disk::start(plugged.driver(), &mut room, name, image);
    during(device, job(disk)).await
}

pub async fn card_reader<R>(
    wires: &mut Wires,
    identity: &UsbIdentity,
    job: impl for<'d> AsyncFnOnce(CardReader<'d>) -> R,
) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(wires).await;
    let (device, reader) = CardReader::start(plugged.driver(), &mut room, identity);
    during(device, job(reader)).await
}
