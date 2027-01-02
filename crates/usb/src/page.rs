// SPDX-License-Identifier: GPL-3.0-only

use crate::{End, Kind, Wires};

const INTERFACE: u8 = 4;
const ENDPOINT: u8 = 5;
const GROUP: u8 = 11;
/// The longest text that its length, which is one byte, can say.
const LONGEST_TEXT: usize = 126;

/// What the device tells the computer about itself, for as much of it as there is room. It is written from the start each
/// time and only the part that is wanted stays, so nobody keeps the whole.
pub struct Page<'p> {
    room: &'p mut [u8],
    /// Where the part that is wanted begins.
    from: usize,
    length: usize,
    interfaces: u8,
    also: Also<'p>,
}

/// What else happens to the endpoints that are written here.
#[derive(Clone, Copy)]
enum Also<'p> {
    Nothing,
    Open(&'p dyn Wires),
    /// Those of one interface start over.
    Restart(&'p dyn Wires, u8),
}

impl<'p> Page<'p> {
    pub(crate) const fn new(room: &'p mut [u8], from: usize) -> Self {
        Self { room, from, length: 0, interfaces: 0, also: Also::Nothing }
    }

    pub(crate) const fn opening(wires: &'p dyn Wires) -> Self {
        Self { also: Also::Open(wires), ..Self::new(&mut [], 0) }
    }

    pub(crate) const fn restarting(wires: &'p dyn Wires, interface: u8) -> Self {
        Self { also: Also::Restart(wires, interface), ..Self::new(&mut [], 0) }
    }

    pub(crate) const fn length(&self) -> usize {
        self.length
    }

    pub(crate) const fn interfaces(&self) -> u8 {
        self.interfaces
    }

    pub fn put(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if let Some(place) = self.length.checked_sub(self.from).and_then(|at| self.room.get_mut(at)) {
                *place = *byte;
            }
            self.length += 1;
        }
    }

    pub fn put_pair(&mut self, number: u16) {
        self.put(&number.to_le_bytes());
    }

    /// In the letters of USB, of which each has two bytes, and no more of them than the length of a text can say.
    #[inline(never)]
    pub fn put_text(&mut self, text: &str) {
        for letter in text.encode_utf16().take(LONGEST_TEXT) {
            self.put_pair(letter);
        }
    }

    /// The next so many interfaces are one thing.
    pub(crate) fn group(&mut self, parts: u8, [class, subclass, protocol]: [u8; 3]) {
        self.put(&[8, GROUP, self.interfaces, parts, class, subclass, protocol, 0]);
    }

    /// The next one, which has so many endpoints. Its name is a number too, and 0 is none.
    pub(crate) fn interface(&mut self, [class, subclass, protocol]: [u8; 3], ends: u8, name: u8) {
        self.put(&[9, INTERFACE, self.interfaces, 0, ends, class, subclass, protocol, name]);
        self.interfaces += 1;
    }

    /// The computer asks it every so many milliseconds.
    pub(crate) fn end(&mut self, end: End, kind: Kind, size: u16, interval: u8, places: u8) {
        let [low, high] = size.to_le_bytes();
        self.put(&[7, ENDPOINT, end.0, kind as u8, low, high, interval]);
        match self.also {
            Also::Open(wires) => wires.open(end, kind, size, places),
            Also::Restart(wires, interface) if interface + 1 == self.interfaces => wires.halt(end, false),
            Also::Restart(..) | Also::Nothing => {}
        }
    }
}
