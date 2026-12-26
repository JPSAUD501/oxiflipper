// SPDX-License-Identifier: GPL-3.0-only

use core::iter::FusedIterator;
use core::ops::Deref;

use crate::descriptor::PACKET;

/// The head of every message, in either direction: its kind, how much follows it, the slot, a number that the answer says
/// again, and three bytes of its own.
pub(crate) const HEAD: usize = 10;
/// The longest message, in either direction, with its head. It is Momentum's number.
pub(crate) const LONGEST: usize = 3072;

/// What the computer asks for, by the first byte of its message.
pub(crate) mod asks {
    pub const SET_PARAMETERS: u8 = 0x61;
    pub const TURN_ON: u8 = 0x62;
    pub const TURN_OFF: u8 = 0x63;
    pub const GET_STATE: u8 = 0x65;
    /// For a PIN that is typed on the reader, which has no keys.
    pub const SECURE: u8 = 0x69;
    pub const ESCAPE: u8 = 0x6B;
    pub const GET_PARAMETERS: u8 = 0x6C;
    pub const RESET_PARAMETERS: u8 = 0x6D;
    pub const TRANSFER: u8 = 0x6F;
    pub const ABORT: u8 = 0x72;
    pub const SET_SPEED: u8 = 0x73;
}

/// What the reader answers with.
pub(crate) mod tells {
    pub const DATA: u8 = 0x80;
    pub const STATE: u8 = 0x81;
    pub const PARAMETERS: u8 = 0x82;
    pub const ESCAPE: u8 = 0x83;
    pub const SPEED: u8 = 0x84;
    /// The only one on the endpoint for news.
    pub const SLOT_CHANGED: u8 = 0x50;
}

/// Why something was refused. The small ones are the place in the message of what is wrong with it.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Fault {
    NotSupported = 0,
    Length = 1,
    Slot = 5,
    Protocol = 7,
    Level = 8,
    Busy = 0xE0,
    ProtocolOfCard = 0xF6,
    Overrun = 0xFC,
    NoAnswer = 0xFE,
    Aborted = 0xFF,
}

/// How a command of the computer went.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Went {
    Well,
    Wrong(Fault),
    /// It goes on, and the computer should wait once more as long as it did.
    On,
}

#[derive(Clone, Copy)]
pub(crate) struct Head {
    pub kind: u8,
    pub slot: u8,
    pub number: u8,
    /// 0 is on, 1 is off, and 2 is not there.
    pub card: u8,
    pub went: Went,
    /// The protocol, or whether more follows.
    pub own: u8,
}

/// A message for the computer.
pub struct Message<'r> {
    head: [u8; HEAD],
    data: &'r [u8],
    status: [u8; 2],
    status_length: usize,
}

/// A message packet by packet. The last one is shorter than the others, and can be empty: that is how the computer knows.
pub struct Packets<'r> {
    message: &'r Message<'r>,
    at: usize,
    is_over: bool,
}

#[derive(Clone, Copy)]
pub struct Packet {
    bytes: [u8; PACKET],
    length: usize,
}

impl<'r> Message<'r> {
    pub(crate) fn new(head: Head, data: &'r [u8]) -> Self {
        Self::with_status(head, data, &[])
    }

    /// `status` is as much of the two bytes at the end of an answer as goes in this message.
    pub(crate) fn with_status(head: Head, data: &'r [u8], status: &[u8]) -> Self {
        let mut end = [0; 2];
        let mut status_length = 0;
        for (place, byte) in end.iter_mut().zip(status) {
            *place = *byte;
            status_length += 1;
        }
        let (went, why) = match head.went {
            Went::Well => (0, 0),
            Went::Wrong(fault) => (1 << 6, fault as u8),
            Went::On => (2 << 6, 1),
        };
        let [a, b, c, d] = ((data.len() + status_length) as u32).to_le_bytes();
        let head = [head.kind, a, b, c, d, head.slot, head.number, went | head.card, why, head.own];
        Self { head, data, status: end, status_length }
    }

    pub const fn packets(&self) -> Packets<'_> {
        Packets { message: self, at: 0, is_over: false }
    }
}

impl Iterator for Packets<'_> {
    type Item = Packet;

    fn next(&mut self) -> Option<Packet> {
        if self.is_over {
            return None;
        }
        let message = self.message;
        let status = message.status.iter().take(message.status_length);
        let bytes = message.head.iter().chain(message.data).chain(status).skip(self.at);
        let mut packet = Packet { bytes: [0; PACKET], length: 0 };
        for (place, byte) in packet.bytes.iter_mut().zip(bytes) {
            *place = *byte;
            packet.length += 1;
        }
        self.at += packet.length;
        self.is_over = packet.length < PACKET;
        Some(packet)
    }
}

impl FusedIterator for Packets<'_> {}

impl Deref for Packet {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or_default()
    }
}
