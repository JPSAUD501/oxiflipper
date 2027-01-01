// SPDX-License-Identifier: GPL-3.0-only

use crate::{Refusal, WireTalk, ibutton::Speed, rfid::Waves};

/// The pins for the keys that are held to a reader, such as an iButton. It knows none of them: `oxiflipper-kit-cards`
/// reads, writes and is whole keys with it, and is a part of the apps that want that.
pub trait ContactKeys {
    /// Gives all that a key says by itself as [`News::Pulses`](crate::News::Pulses), and lets the app
    /// [`talk`](Self::talk) to one that waits to be asked. It [`Listens`](crate::Nature::Listens).
    fn listen(&mut self) -> Result<(), Refusal>;

    /// As [`OneWire::talk`](crate::OneWire::talk), with the key that is held there, once the app [listens](Self::listen).
    /// What changes a key [`Sends`](crate::Nature::Sends): the key for it, or
    /// [`keep_sending`](crate::Hardware::keep_sending), comes first.
    fn talk(&mut self, how: WireTalk, write: &[u8], read: &mut [u8]) -> Result<(), Refusal>;

    /// As [`OneWire::bit`](crate::OneWire::bit), and otherwise as [`talk`](Self::talk).
    fn bit(&mut self, bit: bool, speed: Speed) -> Result<bool, Refusal>;

    /// Is a key that says this again and again, whether somebody hears it or not. The wire is let go of while a wave is on.
    /// It [`Sends`](crate::Nature::Sends).
    fn say(&mut self, waves: &mut dyn Iterator<Item = Waves>) -> Result<(), Refusal>;

    /// Is the key of Dallas with this number, and with this in its memory, where the rest is zero. Each time that a reader
    /// took the number it is a [`News::Served`](crate::News::Served). It [`Sends`](crate::Nature::Sends).
    fn be(&mut self, number: [u8; 8], memory: &[u8]) -> Result<(), Refusal>;

    /// What is in the memory of the key that the device was last, after all that a reader wrote there. It gives how many
    /// bytes it took from this place on, which may be fewer than there is room for, and none only at the end.
    fn memory(&mut self, at: u16, into: &mut [u8]) -> Result<usize, Refusal>;
}
