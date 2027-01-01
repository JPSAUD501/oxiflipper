// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Carrier;

use crate::{Lasts, Refusal, rfid::Waves};

/// The antenna for cards of 125 kHz. It knows none of them: `oxiflipper-kit-cards` reads, writes and is whole cards with
/// it, and is a part of the apps that want that.
pub trait Rfid {
    /// From now on [`News::Field`](crate::News::Field) says when a reader is there, and when it is not any more. It
    /// [`Listens`](crate::Nature::Listens). That of [`Nfc`](crate::Nfc) can be watched at the same time.
    fn watch_field(&mut self) -> Result<(), Refusal>;

    /// Makes this field, and gives all that is heard in it as [`News::Pulses`](crate::News::Pulses). A high pulse is one in
    /// which the card loads the field. It takes the place of [`watch_field`](Self::watch_field), and
    /// [`Listens`](crate::Nature::Listens).
    fn listen(&mut self, field: Carrier) -> Result<(), Refusal>;

    /// Turns the coil on and off as these waves say. There are at most [`WAVES`](crate::WAVES) of them. It
    /// [`Sends`](crate::Nature::Sends).
    fn send(&mut self, how: OnCoil, waves: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal>;
}

/// What the waves of [`Rfid::send`] are for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnCoil {
    /// Says something to a card: this field is off between them, as a blank wants its commands. Then it stays on until
    /// [`stop`](crate::Hardware::stop), and what comes back is [`News::Pulses`](crate::News::Pulses). Without any waves it
    /// is only the field, as a sensor in a tire wants it.
    ///
    /// What locks something of a T5577 or an EM4305 is for ever. So the key that begins it has an action that `commits`
    /// too, and [`keep_sending`](crate::Hardware::keep_sending) is not enough. The same goes for a command that is as long
    /// as one of those and is none that the firmware knows.
    Ask(Carrier),
    /// Is a card: it loads the field of a reader. The times count its waves, 8 for each, because a card has no clock but
    /// them: at 125 kHz they are microseconds.
    Load(Lasts),
    /// Without a field of its own: a reader of magnetic stripes takes the coil for one that is pulled through.
    Bare(Lasts),
}

/// The most that go out in one call of [`Rfid`] or [`ContactKeys`](crate::ContactKeys). The same one many times after the
/// other is one of them, so a card takes a few.
pub const WAVES: usize = 1365;
