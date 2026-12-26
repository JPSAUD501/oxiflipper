// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Pulse;

use crate::{
    Lasts, Refusal,
    rfid::{Card, t5577},
};

/// The cards and readers of 125 kHz. A file of one is a [`Card`] too: see [`CardReader`](crate::rfid::CardReader).
pub trait Rfid {
    /// Each card that is held to the device comes as [`News::Tag`](crate::News::Tag). While it stays there it comes once.
    /// It [`Listens`](crate::Nature::Listens).
    fn read(&mut self) -> Result<(), Refusal>;

    /// The device is this card for a reader. It [`Sends`](crate::Nature::Sends).
    fn be(&mut self, card: &Card) -> Result<(), Refusal>;

    /// Makes a blank this card, and reads it back. The firmware knows the kinds of blanks, and tries them until one took
    /// it. It ends with [`Ending::Whole`](crate::Ending::Whole) once the card is right, and waits for one until then. It
    /// [`Sends`](crate::Nature::Sends).
    fn write(&mut self, card: &Card) -> Result<(), Refusal>;

    /// The same with a T5577 block by block, for an app that makes its own. `old` opens the blank, and it has `new`
    /// afterwards. Nothing is read back, because only the app knows what it is, so it ends with
    /// [`Ending::Whole`](crate::Ending::Whole) once every block went out.
    fn write_t5577(&mut self, image: &t5577::Image, old: t5577::Password, new: t5577::Password) -> Result<(), Refusal>;

    /// From now on [`News::Field`](crate::News::Field) says when a reader is there, and when it is not any more. It
    /// [`Listens`](crate::Nature::Listens). That of [`Nfc`](crate::Nfc) can be watched at the same time.
    fn watch_field(&mut self) -> Result<(), Refusal>;

    /// Keeps a field of this many Hz on, and says nothing in it: a sensor in a tire wakes up. It
    /// [`Sends`](crate::Nature::Sends).
    fn hold_field(&mut self, frequency: u32) -> Result<(), Refusal>;

    /// Turns the coil on and off as these pulses say, without a wave of its own: a reader of magnetic stripes takes it for
    /// one that is pulled through. There are at most [`PULSES`](crate::PULSES) of them. It
    /// [`Sends`](crate::Nature::Sends).
    fn send_pulses(&mut self, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal>;
}
