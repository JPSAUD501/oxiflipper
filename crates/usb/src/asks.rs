// SPDX-License-Identifier: GPL-3.0-only

use embassy_futures::select::{Either3, select3};
use embassy_time::{Duration, Timer};
use embassy_usb::driver::{
    Bus, Driver, EndpointAddress, EndpointAllocError, EndpointConfig, EndpointDisabledError, EndpointError, Event,
    Speed, Unsupported,
};

use crate::{Line, desk::Desk};

/// How long an app has to answer the computer. Most of them wait for a second and longer, and until then nothing else that
/// they ask the device gets an answer.
const PATIENCE: Duration = Duration::from_secs(1);
/// By this number Windows asks which of its drivers the device wants. Any would do.
pub(crate) const WINDOWS: u8 = 0x20;

/// The hardware's driver, but for what the computer asks on the control channel that only the app knows. Embassy wants the
/// answer to that at once, and an app has it a while later. So those requests never get to Embassy.
pub struct Asks<'d, D> {
    pub(crate) driver: D,
    pub(crate) desk: &'d Desk,
    pub(crate) line: &'d Line,
    /// Windows asks something too, which Embassy knows.
    pub(crate) is_for_windows: bool,
}

/// The wires, in the same way.
pub struct AsksBus<'d, B> {
    bus: B,
    desk: &'d Desk,
    line: &'d Line,
    is_for_windows: bool,
}

impl<'d, D: Driver<'d>> Driver<'d> for Asks<'d, D> {
    type EndpointOut = D::EndpointOut;
    type EndpointIn = D::EndpointIn;
    type Bus = AsksBus<'d, D::Bus>;

    fn max_speed(&self) -> Speed {
        self.driver.max_speed()
    }

    fn alloc_endpoint_out(&mut self, config: &EndpointConfig) -> Result<Self::EndpointOut, EndpointAllocError> {
        self.driver.alloc_endpoint_out(config)
    }

    fn alloc_endpoint_in(&mut self, config: &EndpointConfig) -> Result<Self::EndpointIn, EndpointAllocError> {
        self.driver.alloc_endpoint_in(config)
    }

    fn start(self, control_max_packet_size: u16) -> Self::Bus {
        let Self { driver, desk, line, is_for_windows } = self;
        AsksBus { bus: driver.start(control_max_packet_size), desk, line, is_for_windows }
    }
}

impl<B: Bus> AsksBus<'_, B> {
    /// Whether it is of the class or of the maker, and not a standard one.
    const fn is_for_app(&self, setup: [u8; 8]) -> bool {
        let [kind, request, _, _, index, _, _, _] = setup;
        let is_of_windows = self.is_for_windows && matches!((kind, request, index), (0xC0, WINDOWS, 7));
        matches!(kind >> 5 & 3, 1 | 2) && !is_of_windows
    }

    /// Gives back what else happened on the wires, which ends this one.
    async fn ask_app(&mut self, setup: [u8; 8]) -> Option<Event> {
        let is_answer = setup[0] & 0x80 != 0;
        let length = usize::from(u16::from_le_bytes([setup[6], setup[7]]));
        // A device that goes away has no timers any more.
        if self.line.is_over() {
            self.bus.control_reject().await;
            return None;
        }
        let sent = if is_answer || length == 0 {
            Some(0)
        } else {
            self.desk.hear_request(length, async |room| self.bus.control_data_out(room).await.ok()).await
        };
        let Some(sent) = sent else {
            self.bus.control_reject().await;
            return None;
        };
        let question = self.desk.ask(setup, sent);
        let answer = match select3(self.bus.poll(), question.answered(), Timer::after(PATIENCE)).await {
            Either3::First(event) => return Some(event),
            Either3::Second(answer) => answer,
            Either3::Third(()) => None,
        };
        match answer {
            None => self.bus.control_reject().await,
            Some(answer) if is_answer && length > 0 => {
                let most = self.bus.control_max_packet_size();
                let sent = answer.min(length);
                let is_open = sent < length && sent.is_multiple_of(most);
                // One that did not take it asks again.
                self.desk.give_answer(sent, async |bytes| _ = self.bus.control_data_in(bytes, is_open).await).await;
            }
            Some(_) => self.bus.control_accept().await,
        }
        None
    }
}

impl<B: Bus> Bus for AsksBus<'_, B> {
    async fn enable(&mut self) {
        self.bus.enable().await;
    }

    async fn disable(&mut self) {
        self.bus.disable().await;
    }

    async fn poll(&mut self) -> Event {
        let mut event = self.bus.poll().await;
        loop {
            match event {
                Event::Setup(setup) if self.is_for_app(setup) => {
                    event = match self.ask_app(setup).await {
                        Some(event) => event,
                        None => self.bus.poll().await,
                    };
                }
                event => return event,
            }
        }
    }

    fn control_max_packet_size(&self) -> usize {
        self.bus.control_max_packet_size()
    }

    async fn control_data_out(&mut self, buf: &mut [u8]) -> Result<usize, EndpointError> {
        self.bus.control_data_out(buf).await
    }

    async fn control_data_in(&mut self, data: &[u8], needs_zlp: bool) -> Result<(), EndpointDisabledError> {
        self.bus.control_data_in(data, needs_zlp).await
    }

    async fn control_accept(&mut self) {
        self.bus.control_accept().await;
    }

    async fn control_reject(&mut self) {
        self.bus.control_reject().await;
    }

    async fn control_accept_set_address(&mut self, addr: u8) {
        self.bus.control_accept_set_address(addr).await;
    }

    async fn endpoint_set_enabled(&mut self, ep_addr: EndpointAddress, enabled: bool) {
        self.bus.endpoint_set_enabled(ep_addr, enabled).await;
    }

    fn endpoint_is_enabled(&mut self, ep_addr: EndpointAddress) -> bool {
        self.bus.endpoint_is_enabled(ep_addr)
    }

    async fn endpoint_set_stalled(&mut self, ep_addr: EndpointAddress, stalled: bool) {
        self.bus.endpoint_set_stalled(ep_addr, stalled).await;
    }

    fn endpoint_is_stalled(&mut self, ep_addr: EndpointAddress) -> bool {
        self.bus.endpoint_is_stalled(ep_addr)
    }

    async fn force_reset(&mut self) -> Result<(), Unsupported> {
        self.bus.force_reset().await
    }

    async fn remote_wakeup(&mut self) -> Result<(), Unsupported> {
        self.bus.remote_wakeup().await
    }
}
