// SPDX-License-Identifier: GPL-3.0-only

//! The list of sensors that a person has, one on each line: a name, a kind, a correction, and where it is.
//!
//! ```text
//! Kitchen DHT22 -5 13
//! Attic Dallas 0 17 28FF641E8216034C
//! Out?side BME280 0 EC
//! ```
//!
//! A space in a name is a question mark. The correction is in tenths of a degree. Then comes the number of the pin, on
//! 1-Wire also the address, and on I2C only the address, in hex and shifted one bit to the left.

use core::fmt;
use core::str;

use crate::{Address, Bus, Kind, Pin, Place, Wiring};

/// Where Unitemp keeps the list, on the card. An older version had the folder at `/ext/unitemp`.
pub const SENSORS_FILE: &str = "/ext/apps_data/unitemp/sensors.cfg";
/// How many bytes a line has at most, without its end.
pub const LONGEST_LINE: usize = Name::LONGEST + 1 + 10 + 1 + 4 + 1 + 2 + 1 + 16;

/// What a person calls a sensor. It has a letter at least, and at most [`Name::LONGEST`] bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name {
    bytes: [u8; Self::LONGEST],
    length: u8,
}

impl Name {
    pub const LONGEST: usize = 10;

    /// None when it is empty or too long, or has something that the file cannot keep: any white space but a space
    /// between words, or a question mark, which would come back as a space.
    pub fn new(text: &str) -> Option<Self> {
        let is_kept = |letter: char| letter == ' ' || !(letter.is_whitespace() || letter.is_control() || letter == '?');
        let is_possible = !text.is_empty() && text.len() <= Self::LONGEST && text.chars().all(is_kept);
        is_possible.then(|| Self::cut(text))
    }

    /// The name that a new sensor gets, when there are already so many of its kind.
    pub fn of_new(kind: Kind, others: u8) -> Self {
        let mut name = Self::cut(kind.key());
        if others > 0 {
            let digits = if others < 10 {
                1
            } else if others < 100 {
                2
            } else {
                3
            };
            // The last letters of a long kind make room, so that no two names are the same.
            let start = usize::from(name.length).min(Self::LONGEST - 1 - digits);
            name.bytes[start] = b'_';
            let mut rest = others;
            for at in (0..digits).rev() {
                name.bytes[start + 1 + at] = b'0' + rest % 10;
                rest /= 10;
            }
            name.length = (start + 1 + digits) as u8;
        }
        name
    }

    /// As much of the text as there is room for.
    fn cut(text: &str) -> Self {
        let length = text.floor_char_boundary(Self::LONGEST);
        let mut bytes = [0; Self::LONGEST];
        bytes[..length].copy_from_slice(&text.as_bytes()[..length]);
        Self { bytes, length: length as u8 }
    }

    pub fn as_str(&self) -> &str {
        // It is always whole letters, because it was cut from a text between two of them.
        str::from_utf8(&self.bytes[..usize::from(self.length)]).unwrap_or_default()
    }

    /// With each of one byte as another.
    fn swapped(mut self, from: u8, to: u8) -> Self {
        for byte in self.bytes.iter_mut().filter(|byte| **byte == from) {
            *byte = to;
        }
        self
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

/// How much a person corrects the temperature of a sensor, in tenths of a degree. It is added to what is shown, so it is
/// in the unit that is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offset {
    pub tenths: i8,
}

impl Offset {
    /// As far as Unitemp lets a person go, to both sides. A file can have more, and it counts.
    pub const MOST: i8 = 20;

    pub fn correct(self, shown: f32) -> f32 {
        shown + f32::from(self.tenths) / 10.0
    }
}

/// A sensor of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: Name,
    pub offset: Offset,
    pub wiring: Wiring,
}

/// Why a line is no sensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// It ends too early, or is no text.
    Cut,
    /// Nobody knows this kind.
    Kind,
    /// The correction is no number, or a very large one.
    Offset,
    /// There is no such pin, or it cannot have this.
    Pin,
    /// The address on the 1-Wire bus cannot be.
    Address,
}

/// A line that was not understood. Whoever saves the list writes it again as it is, so that nothing of the person is
/// lost. Unitemp drops it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unread<'a> {
    pub line: &'a [u8],
    pub fault: Fault,
}

/// The sensors of a file, in order. Empty lines are not there.
pub fn entries(text: &[u8]) -> impl Iterator<Item = Result<Entry, Unread<'_>>> {
    text.split(|&byte| byte == b'\n').map(<[u8]>::trim_ascii).filter(|line| !line.is_empty()).map(|line| {
        let text = str::from_utf8(line).map_err(|_| Fault::Cut);
        text.and_then(Entry::read).map_err(|fault| Unread { line, fault })
    })
}

impl Entry {
    /// One line, without its end. As in Unitemp, a name that is too long is cut, and an address on I2C that the kind
    /// cannot have, or none, is its lowest one.
    pub fn read(line: &str) -> Result<Self, Fault> {
        let mut words = line.split_ascii_whitespace();
        let mut word = || words.next().ok_or(Fault::Cut);
        let name = Name::cut(word()?).swapped(b'?', b' ');
        let kind = Kind::from_key(word()?).ok_or(Fault::Kind)?;
        let offset = Offset { tenths: word()?.parse().map_err(|_| Fault::Offset)? };

        if let Some(addresses) = kind.addresses() {
            let lowest = *addresses.start();
            let address = word().ok().and_then(|address| u8::from_str_radix(address, 16).ok()).map(|byte| byte >> 1);
            let address = address.filter(|address| addresses.contains(address)).unwrap_or(lowest);
            let wiring = Wiring::new(kind, Place::I2c { address }).ok_or(Fault::Address)?;
            return Ok(Self { name, offset, wiring });
        }
        let pin = word()?.parse().ok().and_then(Pin::from_number).ok_or(Fault::Pin)?;
        let place = match kind.bus() {
            Bus::OneWire => Place::OneWire { pin, address: Address::from_hex(word()?).ok_or(Fault::Address)? },
            Bus::Spi => Place::Spi { select: pin },
            Bus::SingleWire | Bus::I2c => Place::SingleWire { pin },
        };
        Ok(Self { name, offset, wiring: Wiring::new(kind, place).ok_or(Fault::Pin)? })
    }
}

/// Its line, without the end.
impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.name.swapped(b' ', b'?');
        write!(f, "{} {} {} ", name.as_str(), self.wiring.kind().key(), self.offset.tenths)?;
        match self.wiring.place() {
            Place::SingleWire { pin } | Place::Spi { select: pin } => write!(f, "{}", pin.number()),
            Place::OneWire { pin, address } => write!(f, "{} {address}", pin.number()),
            Place::I2c { address } => write!(f, "{:X}", address << 1),
        }
    }
}
