// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};
use oxiflipper_stays::Stays;

use oxiflipper_design::Text;
use oxiflipper_hid::{Address, Lamps, Name, Pairing, Report, UsbIdentity};

use crate::Permit;

/// The device as a keyboard of a computer, by the cable or by Bluetooth.
pub trait Keyboard {
    /// Becomes this keyboard. When it still is the same one, nothing changes for the computer.
    ///
    /// Something else may have the cable or the radio. Only with `takes_over`, which is a yes of the person to that, the
    /// driver ends what that one does.
    fn begin(&mut self, me: &Me, takes_over: bool) -> Result<(), NotReady>;

    /// Since when the computer listens, on the clock of the device, or nothing while there is none. It is ready when that is
    /// not `known`, and wakes the one who asked when it changes.
    fn poll_computer(&mut self, cx: &mut Context<'_>, known: Option<u64>) -> Poll<Option<u64>>;

    /// Ready when the report is on its way, so that the next one comes after it.
    fn poll_send(&mut self, cx: &mut Context<'_>, report: &Report) -> Poll<Result<(), Gone>>;

    /// The name that the other side reads by Bluetooth, which is the usual one when nobody chose another.
    fn called(&self) -> Name<19>;

    /// What the computer said last about its lamps.
    fn lamps(&self) -> Option<Lamps>;

    /// Nobody types any more. The driver lets go of all keys, and gives the cable or the radio back a second later. So
    /// whoever goes on at once, as after a pause, finds the same computer.
    fn rest(&mut self);
}

/// Who the device says it is while it types.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Me {
    Cable(UsbIdentity),
    Bluetooth {
        /// The driver has the usual one, which is made from that of the device.
        address: Option<Address>,
        name: Name<19>,
        pairing: Pairing,
        /// Whether the computer stays paired after this.
        remembers: bool,
    },
}

/// Why it is no keyboard.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotReady {
    /// This uses the cable or the radio, as the person calls it.
    InUse(Text<32>),
    /// The radio did not start.
    Failed,
}

/// The computer went away.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gone;

/// Types for as long as it is there. All keys are up after it.
pub struct Typing<'k> {
    keyboard: &'k mut dyn Keyboard,
}

impl<'k> Typing<'k> {
    pub fn begin(
        keyboard: &'k mut dyn Keyboard,
        _permit: &'k impl Permit,
        me: &Me,
        takes_over: bool,
    ) -> Result<Self, NotReady> {
        keyboard.begin(me, takes_over)?;
        Ok(Self { keyboard })
    }

    pub fn poll_computer(&mut self, cx: &mut Context<'_>, known: Option<u64>) -> Poll<Option<u64>> {
        self.keyboard.poll_computer(cx, known)
    }

    pub async fn send(&mut self, report: &Report) -> Result<(), Gone> {
        poll_fn(|cx| self.poll_send(cx, report)).await
    }

    /// Ready when the report is on its way.
    pub fn poll_send(&mut self, cx: &mut Context<'_>, report: &Report) -> Poll<Result<(), Gone>> {
        self.keyboard.poll_send(cx, report)
    }

    pub fn called(&self) -> Name<19> {
        self.keyboard.called()
    }

    pub fn lamps(&self) -> Option<Lamps> {
        self.keyboard.lamps()
    }
}

impl Drop for Typing<'_> {
    fn drop(&mut self) {
        self.keyboard.rest();
    }
}
