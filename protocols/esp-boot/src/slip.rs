// SPDX-License-Identifier: GPL-3.0-only

//! RFC 1055: a packet is between two of the same byte, which never comes inside of it.

pub const END: u8 = 0xC0;
const ESCAPE: u8 = 0xDB;
const ESCAPED_END: u8 = 0xDC;
const ESCAPED_ESCAPE: u8 = 0xDD;

/// The byte or the two bytes to send for one.
pub const fn escape(byte: u8) -> (u8, Option<u8>) {
    match byte {
        END => (ESCAPE, Some(ESCAPED_END)),
        ESCAPE => (ESCAPE, Some(ESCAPED_ESCAPE)),
        byte => (byte, None),
    }
}

/// The longest answer: its head, 64 bytes of the flash, and a status, of which some chips send two bytes and others four.
const LONGEST: usize = 8 + 64 + 4;

#[derive(Clone, Debug)]
pub struct Reader {
    at: At,
    bytes: [u8; LONGEST],
    length: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    /// Between packets.
    Outside,
    Inside,
    Escaped,
    /// It has a byte that cannot be, and is not worth waiting for.
    Broken,
}

/// What a byte ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Packet,
    Broken,
}

impl Reader {
    pub const fn new() -> Self {
        Self { at: At::Outside, bytes: [0; LONGEST], length: 0 }
    }

    pub fn feed(&mut self, byte: u8) -> Option<End> {
        match (self.at, byte) {
            (At::Outside, END) => {
                self.at = At::Inside;
                self.length = 0;
            }
            (At::Outside, _) => {}
            // The ROM sends some ends more after the speed of the line changed.
            (At::Inside, END) if self.length == 0 => {}
            (At::Inside, END) => {
                self.at = At::Outside;
                return Some(End::Packet);
            }
            (At::Broken, END) => {
                self.at = At::Outside;
                return Some(End::Broken);
            }
            (At::Broken, _) => {}
            (At::Inside, ESCAPE) => self.at = At::Escaped,
            (At::Inside, byte) => self.keep(byte),
            (At::Escaped, ESCAPED_END) => self.keep(END),
            (At::Escaped, ESCAPED_ESCAPE) => self.keep(ESCAPE),
            (At::Escaped, END) => {
                self.at = At::Outside;
                return Some(End::Broken);
            }
            (At::Escaped, _) => self.at = At::Broken,
        }
        None
    }

    /// What is too much is left out.
    fn keep(&mut self, byte: u8) {
        self.at = At::Inside;
        if let Some(place) = self.bytes.get_mut(self.length) {
            *place = byte;
            self.length += 1;
        }
    }

    /// The packet that ended last.
    pub fn packet(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}
