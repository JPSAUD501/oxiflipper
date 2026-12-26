// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_hid::{Lamps, Report};
use oxiflipper_kit::{
    Refusal,
    bluetooth::{Beacon, Characteristic},
};
use oxiflipper_ports::Silent;
use oxiflipper_second_core::{AppFolder, AppUse, Head, Layout};

/// The radio, as far as an app needs it. No call waits. What is polled wakes who asked when there is something new.
///
/// Whoever has it knows nothing of rights and keys, and [`AppBluetooth`](crate::AppBluetooth) asks for nothing that the app
/// may not do.
pub trait Radio {
    /// Becomes this for the app, in the place of whatever the device is by Bluetooth now. It says why it cannot, when that
    /// is known already.
    fn begin(&mut self, app: AppUse, layout: &Layout) -> Result<(), Refusal>;

    /// Ends what [`Radio::begin`] began. What was before comes back.
    fn end(&mut self);

    /// How it is with what began last.
    fn link(&self) -> Link;

    /// Ready when it is another one than `known`.
    fn poll_link(&mut self, cx: &mut Context<'_>, known: Link) -> Poll<Link>;

    /// Forgets who paired with the app of this folder, before anything else begins. False when it cannot now.
    fn forget(&mut self, folder: AppFolder) -> bool;

    fn set_beacon(&mut self, beacon: Option<Beacon>);

    /// Why the beacon does not go out, or would not.
    fn silent(&self) -> Option<Silent>;

    /// Ready when [`Radio::silent`] is another than `known`.
    fn poll_silent(&mut self, cx: &mut Context<'_>, known: Option<Silent>) -> Poll<Option<Silent>>;

    /// False when the one before is not on its way yet.
    fn report(&mut self, report: Report) -> bool;

    fn poll_reported(&mut self, cx: &mut Context<'_>) -> Poll<bool>;

    /// Bytes for the serial port, and how many there was room for.
    fn write(&mut self, bytes: &[u8]) -> usize;

    /// What the app said of the characteristic with this channel.
    fn part(&self, channel: u8) -> Option<Characteristic>;

    /// The value of a characteristic from now on. False when there is no room yet.
    fn set(&mut self, channel: u8, value: &[u8]) -> bool;

    /// Since it said that there is no room.
    fn poll_room(&mut self, cx: &mut Context<'_>) -> Poll<()>;

    /// A piece of what the other device wrote.
    fn poll_written(&mut self, cx: &mut Context<'_>, piece: &mut [u8; PIECE]) -> Poll<Head>;

    /// The channels where something was lost, a bit for each.
    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<u16>;

    fn poll_lamps(&mut self, cx: &mut Context<'_>) -> Poll<Lamps>;
}

/// The most bytes of one piece.
pub const PIECE: usize = 255;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    /// What was before is ending. What the app sends now would go there.
    Waits,
    /// It can be found, and nobody is there that the person paired.
    Nobody,
    /// Somebody is there. Another number is another time.
    There(u32),
    /// Another took the radio, or nothing may be in the air any more.
    Taken,
    /// The second core has no room for this.
    Impossible,
    /// There is no Bluetooth on this device.
    NoStack,
}
