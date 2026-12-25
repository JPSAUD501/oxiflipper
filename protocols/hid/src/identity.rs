// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use crate::usb;

/// A name of up to `N` bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name<const N: usize> {
    bytes: [u8; N],
    length: usize,
}

/// A Bluetooth address in the order in which a person reads it. The radio wants it the other way round.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Address(pub [u8; 6]);

/// Who the device says it is at a cable. A name that is empty is not told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UsbIdentity {
    pub vendor: u16,
    pub product: u16,
    pub manufacturer: Name<31>,
    pub name: Name<31>,
}

/// Who the device says it is by Bluetooth.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BluetoothIdentity {
    pub address: Address,
    pub name: Name<19>,
}

impl<const N: usize> Name<N> {
    pub const EMPTY: Self = Self { bytes: [0; N], length: 0 };

    /// As much of the text as there is room for, up to a whole letter.
    pub fn new(text: &str) -> Self {
        let mut name = Self::EMPTY;
        name.push(text);
        name
    }

    fn push(&mut self, text: &str) {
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

impl Default for UsbIdentity {
    fn default() -> Self {
        Self { vendor: usb::VENDOR, product: usb::PRODUCT, manufacturer: Name::EMPTY, name: Name::EMPTY }
    }
}

impl BluetoothIdentity {
    /// The one of a Flipper whose person chose none. The address is next to the Flipper's own, so that a phone that
    /// knows the Flipper does not take the keyboard for it.
    pub fn of(flipper: Address, name: &str) -> Self {
        let mut keyboard = flipper;
        let [_, _, _, middle, _, last] = &mut keyboard.0;
        *middle = middle.wrapping_add(1);
        *last ^= 2;
        let mut full = Name::new("BadKB ");
        full.push(name);
        Self { address: keyboard, name: full }
    }
}
