// SPDX-License-Identifier: GPL-3.0-only

//! Recordings, which are longer than the memory in both directions: a pulse becomes text at once, and text a pulse.

use core::fmt::{self, Write};
use core::ops::Deref;

use oxiflipper_files::{Error, Fault, Place};
use oxiflipper_signal::{Level, Pulse, Source};

/// Writes the pulses of a recording, after [`Radio::recording_lines`](crate::Radio::recording_lines).
#[derive(Clone, Copy, Debug)]
pub struct Recorder {
    held: Option<Pulse>,
    /// The level of the last pulse that was written. A recording starts with a high one.
    written: Level,
    count: u32,
}

/// Up to the text of one pulse.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Text {
    bytes: [u8; Text::LONGEST],
    length: u8,
}

/// Reads pulses out of the text of a recording. It only remembers where it is in a word.
#[derive(Clone, Debug)]
pub struct RawReader {
    line: u32,
    step: Step,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    /// So many letters of the key came.
    Key(usize),
    /// The rest of a line that has nothing to play.
    Other,
    Between,
    Word {
        is_low: bool,
        /// None before the first digit.
        number: Option<u32>,
    },
}

/// A file with a recording, open where it starts.
pub trait Recording {
    /// Why there may be no next piece, such as a card that was pulled out.
    type Error: From<Error>;

    /// Writes the text that comes next at the start of `out`, and says how much. The file is over when it is none.
    fn read(&mut self, out: &mut [u8]) -> impl Future<Output = Result<usize, Self::Error>>;
}

/// Sends a recording while it is read.
#[derive(Debug)]
pub struct Player<R> {
    recording: R,
    reader: RawReader,
    text: [u8; 128],
    from: usize,
    to: usize,
}

const KEY: &[u8] = b"RAW_Data:";

impl Default for Recorder {
    fn default() -> Self {
        Self { held: None, written: Level::Low, count: 0 }
    }
}

impl Recorder {
    /// The longest pulse that goes into a file, in microseconds. The other firmware plays a longer one as a very short one.
    pub const LONGEST: u32 = 1_000_000;
    /// Whatever is not longer than this many microseconds is noise, and belongs to the pulse before it.
    const NOISE: u32 = 50;
    /// In one line. Upstream reads a whole line into memory.
    const IN_LINE: u32 = 512;

    /// The text to add to the file, which may be none. It is the pulse before this one.
    pub fn feed(&mut self, pulse: Pulse) -> Text {
        match self.held {
            Some(held) if pulse.length() <= Self::NOISE || pulse.level() == held.level() => {
                self.held = Some(Pulse::new(held.level(), held.length().saturating_add(pulse.length())));
                Text::default()
            }
            None if pulse.length() <= Self::NOISE || pulse.level() == self.written => Text::default(),
            _ => self.held.replace(pulse).map_or(Text::default(), |held| self.write(held)),
        }
    }

    /// The last pulse before a pause. The recording may go on after it, with the other level.
    pub fn pause(&mut self) -> Text {
        self.held.take().map_or(Text::default(), |held| self.write(held))
    }

    /// The last text of the file.
    pub fn finish(mut self) -> Text {
        let mut text = self.pause();
        if self.count > 0 {
            let _ = text.write_char('\n');
        }
        text
    }

    /// How many pulses are in the file.
    pub const fn count(&self) -> u32 {
        self.count
    }

    fn write(&mut self, pulse: Pulse) -> Text {
        let mut text = Text::default();
        let before = match self.count {
            0 => "RAW_Data: ",
            count if count % Self::IN_LINE == 0 => "\nRAW_Data: ",
            _ => " ",
        };
        let sign = if pulse.level() == Level::High { "" } else { "-" };
        let _ = write!(text, "{before}{sign}{}", pulse.length().min(Self::LONGEST));
        self.written = pulse.level();
        self.count += 1;
        text
    }
}

impl Text {
    /// The end of a line, the key, the longest pulse, and the end of the file.
    pub const LONGEST: usize = "\nRAW_Data: -1000000\n".len();
}

impl Deref for Text {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..self.length.into()]
    }
}

impl Write for Text {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let from = usize::from(self.length);
        self.bytes.get_mut(from..from + text.len()).ok_or(fmt::Error)?.copy_from_slice(text.as_bytes());
        self.length += text.len() as u8;
        Ok(())
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        str::from_utf8(self).unwrap_or_default().fmt(f)
    }
}

impl RawReader {
    /// Reads from this place on, which [`Signal::Raw`](crate::Signal::Raw) has.
    pub const fn at(place: Place) -> Self {
        Self { line: place.line, step: Step::Key(0) }
    }

    /// The next pulse, with what it needs taken from the start of `text`. When there is none, it took everything and
    /// waits for more.
    pub fn next(&mut self, text: &mut &[u8]) -> Option<Result<Pulse, Error>> {
        while let Some((byte, rest)) = text.split_first() {
            *text = rest;
            if let Some(read) = self.read(*byte) {
                return Some(read);
            }
        }
        None
    }

    /// The last pulse, when the file does not end with a line.
    pub fn finish(&mut self) -> Option<Result<Pulse, Error>> {
        self.read(b'\n')
    }

    fn read(&mut self, byte: u8) -> Option<Result<Pulse, Error>> {
        let error = |fault| Some(Err(Error { line: self.line, fault }));
        let read = match (self.step, byte) {
            (Step::Key(count), _) => {
                self.step = match KEY.get(count) {
                    Some(letter) if *letter != byte => Step::Other,
                    _ if count + 1 == KEY.len() => Step::Between,
                    _ => Step::Key(count + 1),
                };
                None
            }
            (Step::Other, _) => None,
            (Step::Between, b'0'..=b'9' | b'-' | b'+') => {
                let number = byte.is_ascii_digit().then(|| u32::from(byte - b'0'));
                self.step = Step::Word { is_low: byte == b'-', number };
                None
            }
            (Step::Between, b',' | b' ' | b'\t' | b'\r' | b'\n') => None,
            (Step::Word { is_low, number }, b'0'..=b'9') => {
                let digit = u32::from(byte - b'0');
                let number = Some(number.unwrap_or(0).saturating_mul(10).saturating_add(digit));
                self.step = Step::Word { is_low, number };
                None
            }
            (Step::Word { is_low, number: Some(number) }, b',' | b' ' | b'\t' | b'\r' | b'\n') => {
                self.step = Step::Between;
                let level = if is_low { Level::Low } else { Level::High };
                // Nothing lasts no time.
                (number > 0).then(|| Ok(Pulse::new(level, number.min(Recorder::LONGEST))))
            }
            (Step::Between | Step::Word { .. }, _) => {
                self.step = Step::Other;
                error(Fault::NotNumber)
            }
        };
        if byte == b'\n' {
            self.line += 1;
            self.step = Step::Key(0);
        }
        read
    }
}

impl<R> Player<R> {
    /// The recording has to be open at this place of its file.
    pub const fn new(recording: R, place: Place) -> Self {
        Self { recording, reader: RawReader::at(place), text: [0; 128], from: 0, to: 0 }
    }

    /// What it reads from, for whoever needs that between two pieces.
    pub const fn recording_mut(&mut self) -> &mut R {
        &mut self.recording
    }

    /// Goes back to where it began, or to any other place of it. The file has to be moved there, too.
    pub fn go_to(&mut self, place: Place) -> &mut R {
        (self.reader, self.from, self.to) = (RawReader::at(place), 0, 0);
        &mut self.recording
    }

    /// The file, such as to know how far it was read.
    pub const fn recording(&self) -> &R {
        &self.recording
    }
}

impl<R: Recording> Source for Player<R> {
    type Error = R::Error;

    async fn fill(&mut self, pulses: &mut [Pulse]) -> Result<usize, R::Error> {
        for (at, place) in pulses.iter_mut().enumerate() {
            *place = loop {
                let mut text = &self.text[self.from..self.to];
                let pulse = self.reader.next(&mut text);
                self.from = self.to - text.len();
                if let Some(pulse) = pulse {
                    break pulse?;
                }
                (self.from, self.to) = (0, self.recording.read(&mut self.text).await?);
                if self.to == 0 {
                    let Some(pulse) = self.reader.finish() else { return Ok(at) };
                    break pulse?;
                }
            };
        }
        Ok(pulses.len())
    }
}
