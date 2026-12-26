// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    BEATS, Battery, BatteryDetails, Deed, Fact, Glow, Kind, Modules, Pin, Rgb, STROKES, SerialPort, Stroke,
    hid::{Key, Media, Modifiers},
};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

/// How long the device vibrates and rests, one after the other, as a [`Request`](crate::Request) has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Beats {
    all: [u16; BEATS],
    count: usize,
}

impl Beats {
    /// The first [`BEATS`] of them. Nobody takes more at once.
    pub fn new(beats: &[u16]) -> Self {
        let mut all = [0; BEATS];
        let count = all.iter_mut().zip(beats).map(|(place, beat)| *place = *beat).count();
        Self { all, count }
    }

    pub fn as_slice(&self) -> &[u16] {
        &self.all[..self.count]
    }
}

impl Crosses<'_> for Beats {
    fn write(&self, to: &mut Writer<'_>) {
        to.many(self.as_slice(), BEATS);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let mut all = [0; BEATS];
        let count = from.many(&mut all)?.len();
        Ok(Self { all, count })
    }
}

crosses_whole!(Battery { percent, is_charging });

crosses_whole!(Glow { color, holds_charge });

crosses_whole!(Rgb { red, green, blue });

crosses_as!(Deed {
    0 => Looked(kind),
    1 => Read(kind),
    2 => Saved(kind),
    3 => SavedTyped(kind),
    4 => Used(kind),
    5 => UsedTyped(kind),
    6 => Wrote(kind),
    7 => AddedKey(kind),
    8 => HeardReader(kind),
    9 => Recorded(kind),
    10 => FoundFrequency,
    11 => Bridged,
    12 => LoggedIn,
    13 => Typed,
    14 => Ran,
    15 => Played,
    16 => Won,
});

crosses_as!(Fact { 0 => Firmware, 1 => Version, 2 => Chip });

crosses_whole!(BatteryDetails { millivolts, milliamperes, temperature, left, fits, health });

crosses_whole!(Modules { wifi, gps, nrf24 });

crosses_as!(SerialPort { 0 => Main, 1 => Second });

crosses_as!(Pin {
    0 => A7,
    1 => A6,
    2 => A4,
    3 => B3,
    4 => B2,
    5 => C3,
    6 => Swc,
    7 => Sio,
    8 => Tx,
    9 => Rx,
    10 => C1,
    11 => C0,
    12 => W1,
});

crosses_as!(Kind { 0 => SubGhz, 1 => Rfid, 2 => Nfc, 3 => Infrared, 4 => ContactKey });

crosses_as!(Stroke { 0 => Letter(letter), 1 => Key(others, key), 2 => Media(media), 3 => Rest(time) });

impl Crosses<'_> for char {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(u32::from(*self));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::from_u32(from.take()?).ok_or(Bad)
    }
}

impl Crosses<'_> for Key {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.usage());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::new(from.take()?).ok_or(Bad)
    }
}

impl Crosses<'_> for Modifiers {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.bits());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.take().map(Self::new)
    }
}

impl Crosses<'_> for Media {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.usage());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::new(from.take()?).ok_or(Bad)
    }
}

/// How many bytes the answer to [`Event::Strokes`](crate::Event::Strokes) has at most.
pub const LONGEST_STROKES: usize = 1 + STROKES * (1 + 4);

/// Takes the strokes out of an answer.
pub fn read_strokes<'s>(bytes: &[u8], into: &'s mut [Stroke]) -> Result<&'s [Stroke], Bad> {
    let mut from = Reader::new(bytes);
    let strokes = from.many(into)?;
    from.finish().map(|()| strokes)
}
