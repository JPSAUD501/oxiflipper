// SPDX-License-Identifier: GPL-3.0-only

use crate::Refusal;

/// The keys that are held to a reader, such as an iButton.
pub trait ContactKeys {
    /// Each key that is held to the device comes as [`News::ContactKey`](crate::News::ContactKey). While it stays there it
    /// comes once. It [`Listens`](crate::Nature::Listens).
    fn read(&mut self) -> Result<(), Refusal>;

    /// Puts all of the last key in an `.ibtn` file, with what is in its memory, in the place of the one with this name.
    /// The name is as [`Files`](crate::Files) takes it.
    fn save(&mut self, file: &str) -> Result<(), Refusal>;

    /// The device is this key for a reader. Each time that one took the number of a key of Dallas it is a
    /// [`News::Served`](crate::News::Served). The other two only say their number, and nobody can tell whether a reader
    /// heard it. It [`Sends`](crate::Nature::Sends).
    fn be(&mut self, key: KeyRole<'_>) -> Result<(), Refusal>;

    /// Makes a blank this key, and reads it back. The firmware tries the kinds of blanks until one took it. It ends with
    /// [`Ending::Whole`](crate::Ending::Whole) once the key is right, and waits for one until then. How each try went is
    /// [`News::Tried`](crate::News::Tried). It
    /// [`Sends`](crate::Nature::Sends).
    fn write(&mut self, key: KeyRole<'_>) -> Result<(), Refusal>;
}

/// What a key says to a reader.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContactKey {
    /// All eight bytes, in the order in which they go over the wire: the family, the number, and the checksum.
    Dallas([u8; 8]),
    Cyfral(u16),
    Metakom(u32),
}

/// The key that the device is, or that a blank becomes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyRole<'a> {
    Key(ContactKey),
    /// The one in this `.ibtn` file, with its memory.
    File(&'a str),
}
