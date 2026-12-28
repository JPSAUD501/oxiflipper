// SPDX-License-Identifier: GPL-3.0-only

use crate::Layout;

/// What comes before each piece of [`News::Written`](crate::News::Written), and before each value of an app, when they
/// wait one after the other in a line of bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Head {
    /// See [`Layout`].
    pub channel: u8,
    pub length: u16,
    pub starts: bool,
    pub goes_on: bool,
}

/// Makes one packet again of what the other device wrote at once and the radio cut.
#[derive(Debug)]
pub struct Joiner {
    bytes: [u8; Layout::LONGEST_VALUE],
    length: usize,
    /// Whose pieces are here.
    channel: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Joined {
    /// This was the last piece, and [`Joiner::whole`] has all of it.
    Whole(u8),
    /// More of it is to come.
    Piece,
    /// Its start is missing, or it is too long.
    Broken(u8),
}

impl Head {
    pub const LENGTH: usize = 2;
    const MOST: u16 = 0x3FF;

    pub const fn bytes(self) -> [u8; Self::LENGTH] {
        let word = self.length & Self::MOST
            | (self.channel as u16 & 0xF) << 10
            | (self.starts as u16) << 14
            | (self.goes_on as u16) << 15;
        word.to_le_bytes()
    }

    pub const fn read(bytes: [u8; Self::LENGTH]) -> Self {
        let word = u16::from_le_bytes(bytes);
        Self {
            channel: (word >> 10 & 0xF) as u8,
            length: word & Self::MOST,
            starts: word & 1 << 14 != 0,
            goes_on: word & 1 << 15 != 0,
        }
    }
}

const _: () = assert!(Layout::LONGEST_VALUE <= Head::MOST as usize && Layout::MOST_PARTS <= 16);

impl Joiner {
    pub const fn new() -> Self {
        Self { bytes: [0; Layout::LONGEST_VALUE], length: 0, channel: None }
    }

    pub fn add(&mut self, head: Head, piece: &[u8]) -> Joined {
        if head.starts {
            (self.channel, self.length) = (Some(head.channel), 0);
        }
        let end = self.length + piece.len();
        let is_next = self.channel == Some(head.channel);
        let Some(room) = self.bytes.get_mut(self.length..end).filter(|_| is_next) else {
            self.channel = None;
            return Joined::Broken(head.channel);
        };
        room.copy_from_slice(piece);
        self.length = end;
        if head.goes_on {
            return Joined::Piece;
        }
        self.channel = None;
        Joined::Whole(head.channel)
    }

    /// The packet after [`Joined::Whole`], until something is added.
    pub fn whole(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or_default()
    }
}

impl Default for Joiner {
    fn default() -> Self {
        Self::new()
    }
}
