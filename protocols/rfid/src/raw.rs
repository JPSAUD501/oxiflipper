// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{
    Carrier, Pulse,
    varint::{self, TooLarge},
};
use oxiflipper_stays::Stays;

use crate::Demodulation;

/// What a recording starts with.
///
/// The files are `.ask.raw` and `.psk.raw`. They have numbers of four bytes, the lowest first, and then chunks of waves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RawHeader {
    /// The field that the card was in.
    pub field: Carrier,
    /// No chunk is longer.
    pub chunk: u32,
}

/// A time at the high level and then one at the low level, in microseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Wave {
    pub high: u32,
    /// Both together.
    pub period: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RawError {
    /// It is no recording of a 125 kHz card.
    OtherKind,
    OtherVersion(u32),
    /// A chunk is longer than the start of the file allows.
    TooLong,
    /// It ends in the middle of something, or a chunk does.
    Cut,
    /// A length is more than a number of four bytes.
    OutOfRange,
}

const MAGIC: u32 = 0x4C46_4952;
const VERSION: u32 = 1;
const HEADER: usize = 20;

impl RawHeader {
    pub const fn new(demodulation: Demodulation) -> Self {
        Self { field: demodulation.field(), chunk: MOST as u32 }
    }

    pub fn bytes(&self) -> [u8; HEADER] {
        let frequency = self.field.frequency as f32;
        let duty = self.field.duty as f32 / 1e6;
        let numbers = [MAGIC, VERSION, frequency.to_bits(), duty.to_bits(), self.chunk];
        let mut bytes = [0; HEADER];
        for (place, number) in bytes.as_chunks_mut().0.iter_mut().zip(numbers) {
            *place = number.to_le_bytes();
        }
        bytes
    }

    fn read(bytes: &[u8; HEADER]) -> Result<Self, RawError> {
        let mut numbers = [0; HEADER / 4];
        for (number, bytes) in numbers.iter_mut().zip(bytes.as_chunks().0) {
            *number = u32::from_le_bytes(*bytes);
        }
        let [magic, version, frequency, duty, chunk] = numbers;
        if magic != MAGIC {
            return Err(RawError::OtherKind);
        }
        if version != VERSION {
            return Err(RawError::OtherVersion(version));
        }
        let field = Carrier { frequency: f32::from_bits(frequency) as u32, duty: (f32::from_bits(duty) * 1e6) as u32 };
        Ok(Self { field, chunk })
    }
}

impl Wave {
    /// Upstream records whatever its timer said, so a file can have waves with nothing in one of their parts.
    pub const fn is_sound(&self) -> bool {
        self.high > 0 && self.high < self.period
    }

    pub const fn pulses(&self) -> [Pulse; 2] {
        [Pulse::high(self.high), Pulse::low(self.period.saturating_sub(self.high))]
    }
}

/// Reads a recording byte by byte. So it needs no memory for the chunks, whatever the file says of their length.
#[derive(Clone, Debug)]
pub struct RawReader {
    header: Option<RawHeader>,
    /// The start of the file, and later the length of each chunk.
    start: [u8; HEADER],
    /// How many bytes there are of that.
    count: u8,
    /// How many bytes the chunk still has.
    left: u32,
    length: varint::Reader,
    high: Option<u32>,
}

impl Default for RawReader {
    fn default() -> Self {
        Self::new()
    }
}

impl RawReader {
    pub const fn new() -> Self {
        Self { header: None, start: [0; HEADER], count: 0, left: 0, length: varint::Reader::new(), high: None }
    }

    /// Known after the first 20 bytes. To play a recording again and again, go on with the byte after them.
    pub const fn header(&self) -> Option<&RawHeader> {
        self.header.as_ref()
    }

    pub fn feed(&mut self, byte: u8) -> Result<Option<Wave>, RawError> {
        let Some(header) = self.header else {
            self.start[usize::from(self.count)] = byte;
            self.count += 1;
            if usize::from(self.count) == HEADER {
                self.count = 0;
                self.header = Some(RawHeader::read(&self.start)?);
            }
            return Ok(None);
        };
        if self.left == 0 {
            self.start[usize::from(self.count)] = byte;
            self.count += 1;
            if self.count == 4 {
                self.count = 0;
                self.left = u32::from_le_bytes(self.start.as_chunks().0[0]);
                if self.left > header.chunk {
                    return Err(RawError::TooLong);
                }
            }
            return Ok(None);
        }
        self.left -= 1;
        let mut wave = None;
        if let Some(length) = self.length.feed(byte).map_err(|TooLarge| RawError::OutOfRange)? {
            match self.high.take() {
                Some(high) => wave = Some(Wave { high, period: length }),
                None => self.high = Some(length),
            }
        }
        if self.left == 0 && (self.length.is_inside() || self.high.is_some()) {
            return Err(RawError::Cut);
        }
        Ok(wave)
    }

    /// Whether the file may end here.
    pub const fn finish(&self) -> Result<(), RawError> {
        if self.header.is_some() && self.left == 0 && self.count == 0 { Ok(()) } else { Err(RawError::Cut) }
    }
}

/// Collects waves until there are enough to write to the SD card, in memory of its own or in [somebody
/// else's](Self::over).
#[derive(Clone, Debug)]
pub struct Chunk<B = [u8; START + MOST]> {
    bytes: B,
    /// Without the first four bytes, which say it to whoever reads the file.
    length: usize,
}

impl Default for Chunk {
    fn default() -> Self {
        Self::new()
    }
}

/// The same as upstream, which takes as much memory as the start of the file says to play it.
const MOST: usize = 2048;
const START: usize = 4;
/// The most bytes that a wave takes.
const WAVE: usize = 10;

impl Chunk {
    pub const fn new() -> Self {
        Self { bytes: [0; START + MOST], length: 0 }
    }
}

impl<const ROOM: usize> Chunk<[u8; ROOM]> {
    /// Gives no more than so many bytes at once, and four of them are its start.
    pub const fn of() -> Self {
        Self { bytes: [0; ROOM], length: 0 }
    }
}

impl<'b> Chunk<&'b mut [u8]> {
    /// What it gives is never longer than these. Four of them are its start.
    pub fn over(bytes: &'b mut [u8]) -> Self {
        let count = bytes.len().min(START + MOST);
        Self { bytes: &mut bytes[..count], length: 0 }
    }
}

impl<B: AsRef<[u8]> + AsMut<[u8]>> Chunk<B> {
    /// False when there is no place for it: [`take`](Self::take) what there is and give it again.
    pub fn push(&mut self, wave: Wave) -> bool {
        if START + self.length + WAVE > self.bytes.as_ref().len() {
            return false;
        }
        for byte in [wave.high, wave.period].into_iter().flat_map(varint::bytes) {
            self.bytes.as_mut()[START + self.length] = byte;
            self.length += 1;
        }
        true
    }

    /// The bytes to add to the file, and nothing is left. They are none when there are no waves.
    pub fn take(&mut self) -> &[u8] {
        let length = core::mem::take(&mut self.length);
        if length == 0 {
            return &[];
        }
        let bytes = &mut self.bytes.as_mut()[..START + length];
        bytes[..START].copy_from_slice(&(length as u32).to_le_bytes());
        bytes
    }
}
