// SPDX-License-Identifier: GPL-3.0-only

use embassy_usb::{
    control::Request,
    driver::{Driver, EndpointIn, EndpointOut, EndpointType},
};
use oxiflipper_u2f::{Packet, REPORT_MAP};

use crate::{
    Device, Gone, Line, MANUFACTURER, Room, VENDOR,
    device::{Role, add_in, add_out, config, settle},
    hid,
};

const PRODUCT: u16 = 0x5741;
const NAME: &str = "U2F Token";
/// The computer asks for a packet, and may bring one, this often in milliseconds.
const INTERVAL: u8 = 5;

/// A security key for logins, which only moves packets. What they mean is for `oxiflipper-u2f`.
pub struct SecurityKey<'d, D: Driver<'d>> {
    pub(crate) from_computer: D::EndpointOut,
    pub(crate) to_computer: D::EndpointIn,
    pub(crate) line: &'d Line,
}

#[derive(Default)]
pub struct SecurityKeyState;

impl<'d, D: Driver<'d>> SecurityKey<'d, D> {
    pub fn start(driver: D, room: &'d mut Room<'d, SecurityKeyState>) -> (Device<'d, D>, Self) {
        let (line, state) = (&room.line, &room.state);
        let mut config = config(VENDOR, PRODUCT);
        config.manufacturer = Some(MANUFACTURER);
        config.product = Some(NAME);
        let mut builder = room.pages.builder(driver, config);

        let mut function = builder.function(0, 0, 0);
        let mut interface = function.interface();
        let mut it = interface.alt_setting(hid::CLASS, 0, 0, None);
        hid::describe(&mut it, &REPORT_MAP);
        let size = size_of::<Packet>() as u16;
        let to_computer = add_in(&mut it, 1, EndpointType::Interrupt, size, INTERVAL);
        let from_computer = add_out(&mut it, 1, EndpointType::Interrupt, size, INTERVAL);
        drop(function);
        (Device::new(builder, line, &mut room.requests, Some(state)), Self { from_computer, to_computer, line })
    }

    pub const fn line(&self) -> &'d Line {
        self.line
    }

    /// The next packet. One that came short has zeros at its end.
    pub async fn read(&mut self) -> Result<Packet, Gone> {
        let mut packet = [0; _];
        self.line.while_here(self.from_computer.read_transfer(&mut packet)).await?;
        Ok(packet)
    }

    /// Ends when the packet has the hardware's one place, so when the computer took the one before it.
    pub async fn write(&mut self, packet: &Packet) -> Result<(), Gone> {
        self.line.while_here(self.to_computer.write_transfer(packet, false)).await
    }

    /// Ends when the computer has taken every packet, so do it before the key goes away.
    pub async fn settle(&mut self) -> Result<(), Gone> {
        settle(self.line, &mut self.to_computer).await
    }
}

impl Role for SecurityKeyState {
    fn told(&self, _: &Line, request: Request, _: &[u8]) -> Option<()> {
        (hid::is_of_class(request) && request.request == hid::SET_IDLE).then_some(())
    }

    fn asked<'a>(&'a self, request: Request, room: &'a mut [u8]) -> Option<&'a [u8]> {
        hid::asked(request, &REPORT_MAP, room)
    }
}
