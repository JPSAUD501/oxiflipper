// SPDX-License-Identifier: GPL-3.0-only

//! What a WAV file says of itself, and its samples as the speaker takes them: one channel of 16 bits.

use oxiflipper_kit::{Files, RATES, Trouble};
use oxiflipper_player::Ahead;

/// Bytes of the file that wait to be heard, besides the samples that wait in the speaker.
pub type Buffer = Ahead<4096>;

/// Chunks that may come before the samples. A file with more is not one that a person made.
const CHUNKS: usize = 64;
const MOST_CHANNELS: u16 = 16;
/// How many samples of the file may become one, so that no file asks the card for more than it can give.
const MOST_JOINED: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    Card(Trouble),
    /// It is not a WAV file, whatever its name is.
    NotWave,
    /// Its samples are packed, as in an MP3, and would have to be converted.
    Packed,
    /// Its rate is one that the speaker cannot play.
    Rate,
    /// It has no samples.
    Empty,
}

impl From<Trouble> for Wrong {
    fn from(trouble: Trouble) -> Self {
        Self::Card(trouble)
    }
}

/// How a sample is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// The only one without a sign.
    Bits8,
    Bits16,
    Bits24,
    Bits32,
    Float,
}

/// Where the samples of a file are, and what they are like.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wave {
    start: u32,
    kind: Kind,
    channels: u16,
    /// How many samples of the file are one that is heard, for a rate that is more than the speaker takes.
    joined: u32,
    /// Samples that are heard in a second.
    pub rate: u32,
    /// Samples that are heard in all.
    pub length: u32,
}

impl Kind {
    const fn bytes(self) -> u32 {
        match self {
            Self::Bits8 => 1,
            Self::Bits16 => 2,
            Self::Bits24 => 3,
            Self::Bits32 | Self::Float => 4,
        }
    }

    fn sample(self, bytes: &[u8]) -> i32 {
        match *bytes {
            [byte] => (i32::from(byte) - 128) << 8,
            [low, high] => i32::from(i16::from_le_bytes([low, high])),
            // What the speaker cannot tell apart stays out.
            [_, low, high] => i32::from(i16::from_le_bytes([low, high])),
            [a, b, low, high] if self == Self::Float => {
                // A number that is not one becomes silence.
                (f32::from_le_bytes([a, b, low, high]).clamp(-1.0, 1.0) * 32_767.0) as i32
            }
            [_, _, low, high] => i32::from(i16::from_le_bytes([low, high])),
            _ => 0,
        }
    }
}

impl Wave {
    /// Bytes of one sample that is heard.
    const fn step(&self) -> u32 {
        self.kind.bytes() * self.channels as u32 * self.joined
    }

    /// Where in the file this sample is.
    pub const fn place(&self, sample: u32) -> u32 {
        self.start + sample * self.step()
    }

    pub const fn end(&self) -> u32 {
        self.place(self.length)
    }

    /// Reads the next samples, and says how many there were. Fewer than there is room for is the end.
    pub fn take(
        &self,
        ahead: &mut Buffer,
        files: &mut dyn Files,
        name: &str,
        into: &mut [i16],
    ) -> Result<usize, Trouble> {
        const ROOM: usize = MOST_CHANNELS as usize * 4 * MOST_JOINED as usize;
        let step = self.step() as usize;
        let mut written = 0;
        while written < into.len() {
            let mut bytes = [0; ROOM];
            let wanted = (ROOM / step).min(into.len() - written) * step;
            let count = ahead.take(files, name, &mut bytes[..wanted])?;
            for (bytes, into) in bytes[..count].chunks_exact(step).zip(&mut into[written..]) {
                let samples = bytes.chunks_exact(self.kind.bytes() as usize).map(|bytes| self.kind.sample(bytes));
                let mean = samples.sum::<i32>() / i32::from(self.channels) / self.joined.cast_signed();
                *into = i16::try_from(mean).unwrap_or(0);
            }
            written += count / step;
            if count < wanted {
                break;
            }
        }
        Ok(written)
    }
}

/// Finds the samples of a file. It goes past what players do not need, such as the name of the song and its cover.
pub fn open(files: &mut dyn Files, name: &str) -> Result<Wave, Wrong> {
    let size = files.size(name)?;
    let mut head = [0; 12];
    if files.read(name, 0, &mut head)? < head.len() || head[..4] != *b"RIFF" || head[8..] != *b"WAVE" {
        return Err(Wrong::NotWave);
    }
    let mut format = None;
    let mut at = 12;
    for _ in 0..CHUNKS {
        let mut head = [0; 8];
        if files.read(name, at, &mut head)? < head.len() {
            break;
        }
        let [a, b, c, d, length @ ..] = head;
        let length = u32::from_le_bytes(length);
        let start = at + 8;
        match &[a, b, c, d] {
            b"fmt " => format = Some(read_format(files, name, start, length)?),
            b"data" => {
                let wave = format.ok_or(Wrong::NotWave)?;
                // A file that was cut short, or never finished, says more than it has.
                let bytes = length.min(size.saturating_sub(start));
                let wave = Wave { start, length: bytes / wave.step(), ..wave };
                return if wave.length > 0 { Ok(wave) } else { Err(Wrong::Empty) };
            }
            _ => {}
        }
        // A chunk always begins at an even byte.
        let Some(next) = length.checked_add(length % 2).and_then(|length| start.checked_add(length)) else { break };
        if next >= size {
            break;
        }
        at = next;
    }
    Err(if format.is_some() { Wrong::Empty } else { Wrong::NotWave })
}

fn read_format(files: &mut dyn Files, name: &str, at: u32, length: u32) -> Result<Wave, Wrong> {
    let mut format = [0; 26];
    let count = files.read(name, at, &mut format[..length.min(26) as usize])?;
    if count < 16 {
        return Err(Wrong::NotWave);
    }
    let two = |at: usize| u16::from_le_bytes([format[at], format[at + 1]]);
    // The long form of the header says elsewhere what the samples are.
    let tag = if two(0) == 0xFFFE { two(24) } else { two(0) };
    let channels = two(2);
    let rate = u32::from_le_bytes([format[4], format[5], format[6], format[7]]);
    let kind = match (tag, two(14)) {
        (1, 8) => Kind::Bits8,
        (1, 16) => Kind::Bits16,
        (1, 24) => Kind::Bits24,
        (1, 32) => Kind::Bits32,
        (3, 32) => Kind::Float,
        _ => return Err(Wrong::Packed),
    };
    if !(1..=MOST_CHANNELS).contains(&channels) || u32::from(two(12)) != kind.bytes() * u32::from(channels) {
        return Err(Wrong::Packed);
    }
    let joined = rate.div_ceil(*RATES.end()).max(1);
    if rate / joined < *RATES.start() || joined > MOST_JOINED {
        return Err(Wrong::Rate);
    }
    Ok(Wave { start: 0, kind, channels, joined, rate: rate / joined, length: 0 })
}
