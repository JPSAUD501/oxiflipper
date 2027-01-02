// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_files::{Error, Fault as Wrong, Field, Part, Place, Reader, Value};
use oxiflipper_kit::{Fault, Files};
use oxiflipper_subghz::{BinRaw, Code, Signal, SubReader};

use crate::numbers::Pace;

/// How every kind of file begins that this app is for.
const KIND: &str = "Flipper SubGhz";
/// A file with a code is far shorter, so one that is not over here is something else.
const LONGEST: u32 = 32 * 1024;
/// The key of Hormann BiSecur is the longest one.
const LONGEST_KEY: usize = 22;
/// What some protocols and some other apps write. All of them are numbers.
pub const FIELDS: [&str; 13] =
    ["Sn", "Btn", "Cnt", "Cmd", "Addr", "Data", "Id", "Ch", "Battery_low", "DIP", "Learning", "Seed", "Hop"];

/// All that a file says, also when it is not one that a remote can be made of.
pub struct Said {
    pub kind: Line,
    pub version: Option<u32>,
    pub size: u32,
    /// In hertz.
    pub frequency: Option<u32>,
    pub preset: Line,
    pub protocol: Line,
    pub pace: Pace,
    /// In what the protocol counts.
    pub guard: Option<u32>,
    pub fields: [Option<u32>; FIELDS.len()],
    key: [u8; LONGEST_KEY],
    key_size: usize,
    /// None when it is not known what the code means.
    pub code: Option<Code>,
    /// Why Sub-GHz does not open it.
    pub error: Option<Error>,
    /// Where its first line is.
    pub recording: Option<Place>,
}

impl Said {
    pub fn read(files: &mut dyn Files, name: &str) -> Result<Self, Fault> {
        let mut said = Self {
            kind: Line::default(),
            version: None,
            size: files.size(name)?,
            frequency: None,
            preset: Line::default(),
            protocol: Line::default(),
            pace: Pace::default(),
            guard: None,
            fields: [None; FIELDS.len()],
            key: [0; LONGEST_KEY],
            key_size: 0,
            code: None,
            error: None,
            recording: None,
        };
        let mut bin_raw = BinRaw::EMPTY;
        let mut remote = SubReader::new(Some(&mut bin_raw));
        let mut lines = Reader::<256>::new();
        let mut from = 0;
        while said.recording.is_none() && from < LONGEST {
            let mut piece = [0; 256];
            let count = files.read(name, from, &mut piece)?;
            from += count as u32;
            let mut text = &piece[..count];
            while said.recording.is_none()
                && let Some(part) = lines.next(&mut text)
            {
                said.take(&part)?;
                // It repeats its error at the end.
                let _ = remote.read(&part);
            }
            if count == 0 {
                if let Some(part) = lines.finish() {
                    said.take(&part)?;
                    let _ = remote.read(&part);
                }
                break;
            }
        }
        if said.kind.as_str().is_empty() {
            return Err(Error { line: 1, fault: Wrong::OtherKind }.into());
        }
        match remote.finish() {
            Ok(saved) => {
                said.code = if let Signal::Code(code) = saved.signal { Some(code) } else { None };
            }
            Err(error) => said.error = Some(error),
        }
        Ok(said)
    }

    /// The bytes that the code has. A file has eight, and the first of them are zeros when the code is shorter.
    pub fn key(&self) -> &[u8] {
        let key = self.whole_key();
        let zeros = key.iter().take_while(|byte| **byte == 0).count();
        let spare = self.needed().map_or(0, |needed| key.len().saturating_sub(needed));
        &key[zeros.min(spare)..]
    }

    /// As the file has it.
    pub fn whole_key(&self) -> &[u8] {
        &self.key[..self.key_size]
    }

    /// How many bytes the bits need.
    pub fn needed(&self) -> Option<usize> {
        self.pace.bits.map(|bits| bits.div_ceil(8) as usize)
    }

    fn take(&mut self, part: &Part<'_>) -> Result<(), Error> {
        let Some(Field { key, value }) = part.field else { return Ok(()) };
        if self.kind.as_str().is_empty() {
            if key == "Filetype" {
                let kind = value.text()?;
                if !kind.starts_with(KIND) {
                    return Err(value.error(Wrong::OtherKind));
                }
                self.kind = line(kind);
            }
            return Ok(());
        }
        // Of what is there twice the first counts, as everywhere. In these a zero says nothing.
        match key {
            "Version" => put(&mut self.version, value),
            "Frequency" => put_some(&mut self.frequency, value),
            "Preset" if self.preset.as_str().is_empty() => self.preset = line(value.beginning()),
            "Protocol" if self.protocol.as_str().is_empty() => self.protocol = line(value.beginning()),
            "Bit" => put_some(&mut self.pace.bits, value),
            // Momentum's app looks for "Te", and the files have the other one.
            "TE" | "Te" => put_some(&mut self.pace.pulse, value),
            "Baud" => put_some(&mut self.pace.baud, value),
            "Guard_time" => put_some(&mut self.guard, value),
            "Repeat" => put_some(&mut self.pace.repeats, value),
            "Delay" => put_some(&mut self.pace.delay, value),
            "Key" if self.key_size == 0 => {
                for (place, byte) in self.key.iter_mut().zip(value.bytes().map_while(Result::ok)) {
                    *place = byte;
                    self.key_size += 1;
                }
            }
            "RAW_Data" => self.recording = Some(part.place),
            _ => {
                if let Some(at) = FIELDS.iter().position(|field| *field == key) {
                    put(&mut self.fields[at], value);
                }
            }
        }
        Ok(())
    }
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

/// A field that has something else is one of another protocol, and says nothing here.
fn put(place: &mut Option<u32>, value: Value<'_>) {
    if place.is_none() {
        *place = value.numbers().one().ok();
    }
}

fn put_some(place: &mut Option<u32>, value: Value<'_>) {
    put(place, value);
    *place = place.filter(|number| *number > 0);
}
