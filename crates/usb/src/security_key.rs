// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::poll_fn,
    task::{Context, Poll},
};

use oxiflipper_u2f::{Packet, REPORT_MAP};

use crate::{
    End, Gone, Kind, Line, MANUFACTURER, RELEASE, Room, VENDOR,
    device::{Looks, Request, Role},
    hid,
    page::Page,
};

const PRODUCT: u16 = 0x5741;
const NAME: &str = "U2F Token";
/// The computer asks for a packet, and may bring one, this often in milliseconds.
const INTERVAL: u8 = 5;
const TO_COMPUTER: End = End::to_computer(1);
const FROM_COMPUTER: End = End::from_computer(1);

/// A security key for logins, which only moves packets. What they mean is for `oxiflipper-u2f`.
#[derive(Clone, Copy)]
pub struct SecurityKey<'d>(&'d Line<'d>);

pub struct SecurityKeyState;

impl<'d> SecurityKey<'d> {
    pub const fn new(room: &'d Room<'d, SecurityKeyState>) -> Self {
        Self(&room.line)
    }

    pub const fn line(&self) -> &'d Line<'d> {
        self.0
    }

    /// The next packet. One that came short has zeros at its end.
    pub async fn read(&self) -> Result<Packet, Gone> {
        poll_fn(|cx| self.poll_read(cx)).await
    }

    pub(crate) fn poll_read(&self, cx: &mut Context<'_>) -> Poll<Result<Packet, Gone>> {
        let mut packet = [0; _];
        self.0.poll_read(cx, FROM_COMPUTER, &mut packet).map_ok(|_| packet)
    }

    /// Ends when the packet has the hardware's one place, so when the computer took the one before it.
    pub async fn write(&self, packet: &Packet) -> Result<(), Gone> {
        poll_fn(|cx| self.poll_write(cx, packet)).await
    }

    pub(crate) fn poll_write(&self, cx: &mut Context<'_>, packet: &Packet) -> Poll<Result<(), Gone>> {
        self.0.poll_write(cx, TO_COMPUTER, packet)
    }

    /// Ends when the computer has taken every packet, so do it before the key goes away.
    pub async fn settle(&self) -> Result<(), Gone> {
        poll_fn(|cx| self.poll_settle(cx)).await
    }

    pub(crate) fn poll_settle(&self, cx: &mut Context<'_>) -> Poll<Result<(), Gone>> {
        self.0.poll_settle(cx, TO_COMPUTER)
    }
}

impl Role for SecurityKeyState {
    fn looks(&self) -> Looks<'_> {
        Looks {
            vendor: VENDOR,
            product: PRODUCT,
            release: RELEASE,
            class: Looks::IN_GROUPS,
            texts: [MANUFACTURER, NAME, ""],
            power: 500,
            can_wake: false,
            is_for_windows: false,
        }
    }

    fn parts(&self, page: &mut Page<'_>) {
        let size = size_of::<Packet>() as u16;
        page.group(1, [0; 3]);
        page.interface([hid::CLASS, 0, 0], 2, 0);
        hid::describe(page, &REPORT_MAP);
        page.end(TO_COMPUTER, Kind::Interrupt, size, INTERVAL, 1);
        page.end(FROM_COMPUTER, Kind::Interrupt, size, INTERVAL, 1);
    }

    fn told(&self, _: &Line<'_>, request: Request, _: &[u8]) -> Option<()> {
        (request.is_of_class(0) && request.request == hid::SET_IDLE).then_some(())
    }

    fn asked(&self, request: Request, page: &mut Page<'_>) -> Option<()> {
        hid::asked(request, 0, &REPORT_MAP, page)
    }
}
