// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Over;

use crate::{
    Rest,
    wire::{Bad, Crosses, Reader},
};

/// What a [`Request`](crate::Request) has, as whoever answers it reads it: each part in a place of its own, whatever the
/// request is. So one reader does for all of them, and nothing large goes from hand to hand.
pub struct Asked<'a> {
    pub what: What,
    pub name: &'a str,
    /// The other file, which is `to` in some and `from` in others.
    pub other: &'a str,
    /// From where on, at what place, how large, or how fast.
    pub at: u32,
    pub most: u16,
    pub over: Over,
    pub bytes: &'a [u8],
    /// What only that request has, for whoever does it. It was not looked at yet.
    pub rest: Rest<'a>,
}

/// The parts that a request can have, in the order in which they cross.
const NAME: u8 = 1;
const OTHER: u8 = 1 << 1;
const AT: u8 = 1 << 2;
const MOST: u8 = 1 << 3;
const OVER: u8 = 1 << 4;
const BYTES: u8 = 1 << 5;
const REST: u8 = 1 << 6;

macro_rules! whats {
    ($($number:literal => $what:ident $($part:ident)*),+ $(,)?) => {
        /// The name of a [`Request`](crate::Request), without what it has.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum What {
            $($what = $number),+
        }

        impl What {
            /// By their numbers, each with what it has.
            const ALL: &[(Self, u8)] = &[$((Self::$what, 0 $(| $part)*)),+];
        }
    };
}

whats! {
    0 => List NAME AT,
    1 => Read NAME AT MOST,
    2 => Save NAME OVER,
    3 => Piece BYTES,
    4 => Keep,
    5 => Write NAME AT BYTES,
    6 => Add NAME BYTES,
    7 => AddFrom NAME OTHER AT MOST,
    8 => Lengthen NAME AT,
    9 => Shorten NAME AT,
    10 => Replace NAME OTHER,
    11 => Rename NAME OTHER,
    12 => Delete NAME,
    13 => Size NAME,
    14 => Space,
    15 => MakeFolder NAME,
    16 => Play REST,
    17 => PlayNext REST,
    18 => Stream AT,
    19 => Silence,
    20 => Light REST,
    21 => Blink REST,
    22 => Vibrate REST,
    23 => Backlight REST,
    24 => RandomBytes MOST,
    25 => Tell REST,
    26 => Fact REST,
    27 => BatteryDetails,
    28 => Modules,
    29 => Micros,
    30 => Log REST,
    31 => LogLevel,
    32 => OwnKey,
    33 => UseSlot REST,
    34 => Stop REST,
    35 => KeepSending REST,
    36 => OnAir REST,
    37 => Nfc REST,
    38 => Rfid REST,
    39 => ContactKey REST,
    40 => OneWire REST,
    41 => Wired REST,
    42 => Bluetooth REST,
    43 => Computer REST,
}

impl What {
    /// For whoever does only what is for the hardware, where the rest is all that there is.
    pub fn of(bytes: &[u8]) -> Result<(Self, Rest<'_>), Bad> {
        let mut from = Reader::new(bytes);
        let (what, _) = *Self::ALL.get(usize::from(from.take::<u8>()?)).ok_or(Bad)?;
        Ok((what, Rest::read(&mut from)?))
    }
}

impl<'a> Asked<'a> {
    /// All of these bytes are one request, or it is none.
    pub fn read(bytes: &'a [u8]) -> Result<Self, Bad> {
        let mut from = Reader::new(bytes);
        let (what, has) = *What::ALL.get(usize::from(from.take::<u8>()?)).ok_or(Bad)?;
        let has = |part| has & part != 0;
        let name = if has(NAME) { from.take()? } else { "" };
        let other = if has(OTHER) { from.take()? } else { "" };
        let at = if has(AT) { from.take()? } else { 0 };
        let most = if has(MOST) { from.take()? } else { 0 };
        let over = if has(OVER) { from.take()? } else { Over::Nothing };
        let bytes: &[u8] = if has(BYTES) { from.take()? } else { &[] };
        let rest = if has(REST) { Rest::read(&mut from)? } else { Rest::FOLLOWS };
        from.finish()?;
        Ok(Self { what, name, other, at, most, over, bytes, rest })
    }
}
