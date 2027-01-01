// SPDX-License-Identifier: GPL-3.0-only

//! The cards of 125 kHz and the keys that are held to a reader, as they cross.

use oxiflipper_kit::{OnCoil, WireTalk, ibutton::Speed, signal::Carrier};

use crate::wire::{crosses_as, crosses_whole};

/// What an app asks of the antenna for 125 kHz: each is a call of [`Rfid`](oxiflipper_kit::Rfid). The answers have nothing
/// more. It goes right after a [`Request::Rfid`](crate::Request::Rfid).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RfidUse<'a> {
    WatchField,
    Listen(Carrier),
    Send { how: OnCoil, piece: Piece<'a> },
}

/// The same for [`ContactKeys`](oxiflipper_kit::ContactKeys), after a [`Request::ContactKey`](crate::Request::ContactKey).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyUse<'a> {
    Listen,
    /// Writes this, and then reads so many bytes, which the answer has. At most [`ROW`](crate::ROW) go each way.
    Talk {
        how: WireTalk,
        write: &'a [u8],
        read: u16,
    },
    /// The answer has what was on the wire, as a `bool`.
    Bit {
        bit: bool,
        speed: Speed,
    },
    /// The bytes are [waves](oxiflipper_kit::rfid::Waves).
    Say(Piece<'a>),
    /// The bytes are what is in its memory.
    Be {
        number: [u8; 8],
        piece: Piece<'a>,
    },
    /// The answer has at most so many bytes of the memory, from this one on.
    Memory {
        at: u16,
        read: u16,
    },
}

/// A part of something that is longer than one [`ROW`](crate::ROW). Nothing goes out before the last one is there. A piece
/// of something else, or none, ends what the ones before it began.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Piece<'a> {
    pub bytes: &'a [u8],
    pub is_first: bool,
    pub is_last: bool,
}

crosses_as!(RfidUse<'a> { 0 => WatchField, 1 => Listen(field), 2 => Send { how, piece } });

crosses_as!(KeyUse<'a> {
    0 => Listen,
    1 => Talk { how, write, read },
    2 => Bit { bit, speed },
    3 => Say(piece),
    4 => Be { number, piece },
    5 => Memory { at, read },
});

crosses_whole!(Piece<'a> { bytes, is_first, is_last });

crosses_as!(OnCoil { 0 => Ask(field), 1 => Load(lasts), 2 => Bare(lasts) });
