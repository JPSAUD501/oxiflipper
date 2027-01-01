// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;
use oxiflipper_stays::Stays;

/// A name of up to `N` bytes.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub struct Name<const N: usize> {
    bytes: [u8; N],
    length: usize,
}

/// A Bluetooth address in the order in which a person reads it. The radio wants it the other way round.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Address(pub [u8; 6]);

/// The radio says it beside the address, and to the other side the same bytes with another kind are another device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AddressKind {
    Public,
    /// Made by the device, and kept.
    RandomStatic,
}

impl<const N: usize> Name<N> {
    /// In bytes.
    pub const LONGEST: usize = N;
    pub const EMPTY: Self = Self { bytes: [0; N], length: 0 };

    /// As much of the text as there is room for, up to a whole letter.
    pub fn new(text: &str) -> Self {
        let mut name = Self::EMPTY;
        name.push(text);
        name
    }

    /// Adds as much of the text as there is room for, up to a whole letter.
    pub fn push(&mut self, text: &str) {
        for letter in text.chars() {
            let end = self.length + letter.len_utf8();
            let Some(room) = self.bytes.get_mut(self.length..end) else { return };
            letter.encode_utf8(room);
            self.length = end;
        }
    }

    pub fn as_str(&self) -> &str {
        self.bytes.get(..self.length).and_then(|bytes| str::from_utf8(bytes).ok()).unwrap_or("")
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }
}

impl<const N: usize> fmt::Debug for Name<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}

impl Address {
    /// What a person wrote as an address. In scripts and in the settings zeros say that there is none.
    pub fn chosen(bytes: [u8; 6]) -> Option<Self> {
        (bytes != [0; 6]).then_some(Self(bytes))
    }

    /// The one that the chip was made with. The number is that of the chip, which the radio of ST calls UDN, and the rest
    /// is ST's: the phone apps look for its first three bytes.
    pub const fn of_chip(number: u32) -> Self {
        let [_, high, middle, low] = number.to_be_bytes();
        Self([0x80, 0xE1, 0x26, high, middle, low])
    }

    /// The one of a device whose name was chosen. It is the one that upstream makes from the same name, so a phone that knew
    /// the device there knows it here.
    pub fn of_name(name: &str) -> Self {
        let mut number = [0; 4];
        number.iter_mut().zip(name.bytes()).for_each(|(to, from)| *to = from);
        Self::of_chip(u32::from_le_bytes(number))
    }

    /// As the radio and the files of upstream have it, last byte first. The same step goes there and back.
    pub const fn reversed(self) -> [u8; 6] {
        let [a, b, c, d, e, f] = self.0;
        [f, e, d, c, b, a]
    }
}
