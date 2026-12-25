// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Decimal, Error, Fault, Field, Kind, List, Part, Value};
use oxiflipper_signal::Carrier;

use crate::{Message, Protocol, Raw, Signal};

/// What an `.ir` file is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum File {
    /// The buttons of one remote, each with a name of its own.
    Remote,
    /// The same button of many devices, to try one after the other. A name is there many times.
    Library,
}

pub const KINDS: &[Kind<File>] = &[
    Kind { name: "IR signals file", versions: 1..=1, kind: File::Remote },
    Kind { name: "IR library file", versions: 1..=1, kind: File::Library },
];

/// Reads the signals of a file, one after the other. It starts anywhere, such as at the place of a signal that was seen
/// before.
///
/// One that is wrong does not hide those that come after it.
#[derive(Debug)]
pub struct SignalReader<'b> {
    lengths: &'b mut [u32],
    draft: Option<Draft>,
}

/// What is known of a signal so far.
#[derive(Clone, Copy, Default, Debug)]
struct Draft {
    line: u32,
    is_raw: Option<bool>,
    protocol: Option<Protocol>,
    address: Option<u32>,
    command: Option<u32>,
    frequency: Option<u32>,
    duty: Option<u32>,
    length_count: usize,
    has_lengths: bool,
}

/// The name of the signal that starts here, or as much of it as fits.
pub fn name<'a>(part: &Part<'a>) -> Option<&'a str> {
    match part.field {
        Some(Field { key: "name", value }) if part.is_first => Some(value.beginning()),
        _ => None,
    }
}

/// Which device the signals after this line are of, when it is a comment that says so: "# Model: LG 32LD320".
pub fn model(line: &[u8]) -> Option<&str> {
    let words = str::from_utf8(line).ok()?.strip_prefix('#')?.trim_start_matches('#').trim();
    let model = words.strip_prefix("Model")?.trim_start_matches(':').trim_start();
    (!model.is_empty()).then_some(model)
}

impl<'b> SignalReader<'b> {
    /// The lengths of a recording go to `lengths`. One that has more than fit is an error.
    pub fn new(lengths: &'b mut [u32]) -> Self {
        let most = lengths.len().min(Raw::MOST);
        Self { lengths: &mut lengths[..most], draft: None }
    }

    /// Gives a signal as soon as all of it was read, or says what is wrong with it. Both are about the last [`name`] that
    /// came before this part, also when this part has the next one.
    pub fn read(&mut self, part: &Part<'_>) -> Result<Option<Signal<'_>>, Error> {
        if name(part).is_some() {
            let line = part.place.line;
            return match self.draft.replace(Draft { line, ..Draft::default() }) {
                Some(draft) => Err(draft.missing()),
                None => Ok(None),
            };
        }
        let (Some(draft), Some(Field { key, value })) = (&mut self.draft, part.field) else { return Ok(None) };
        let signal = draft.read(key, value, self.lengths).and_then(|()| {
            draft.line = part.place.line;
            if part.is_last { draft.signal(value) } else { Ok(None) }
        });
        match signal {
            Ok(None) => return Ok(None),
            Ok(Some(_)) | Err(_) => self.draft = None,
        }
        signal.map(|done| match done? {
            Done::Known(message) => Some(Signal::Known(message)),
            Done::Raw(carrier, count) => Raw::new(carrier, &self.lengths[..count]).map(Signal::Raw),
        })
    }

    /// What is wrong with the last signal, when the file ends in the middle of it.
    pub fn finish(&mut self) -> Option<Error> {
        self.draft.take().map(|draft| draft.missing())
    }
}

enum Done {
    Known(Message),
    Raw(Carrier, usize),
}

impl Draft {
    fn read(&mut self, key: &str, value: Value<'_>, lengths: &mut [u32]) -> Result<(), Error> {
        match key {
            "type" => {
                self.is_raw = Some(match value.text()? {
                    "raw" => true,
                    "parsed" => false,
                    _ => return Err(value.error(Fault::Unknown)),
                });
            }
            "protocol" => {
                let protocol = Protocol::named(value.text()?);
                self.protocol = Some(protocol.ok_or(value.error(Fault::Unknown))?);
            }
            "address" => self.address = Some(u32::from_le_bytes(value.bytes().all()?)),
            "command" => self.command = Some(u32::from_le_bytes(value.bytes().all()?)),
            "frequency" => self.frequency = Some(value.numbers().one()?),
            "duty_cycle" => {
                // One that is negative, too large or `nan` is not a duty, and `Raw` knows what to do with that.
                let duty = value.decimals().one()?.and_then(|Decimal(duty)| u32::try_from(duty).ok());
                self.duty = Some(duty.unwrap_or(0));
            }
            "data" => {
                self.has_lengths = true;
                self.read_lengths(value.numbers(), lengths, value.error(Fault::TooMany))?;
            }
            _ => {}
        }
        Ok(())
    }

    fn read_lengths(&mut self, new: List<'_, u32>, lengths: &mut [u32], too_many: Error) -> Result<(), Error> {
        for length in new {
            let place = lengths.get_mut(self.length_count).ok_or(too_many)?;
            *place = length?;
            self.length_count += 1;
        }
        Ok(())
    }

    /// The signal, if this field was the last that it needed.
    fn signal(&self, value: Value<'_>) -> Result<Option<Done>, Error> {
        match *self {
            Self {
                is_raw: Some(false),
                protocol: Some(protocol),
                address: Some(address),
                command: Some(command),
                ..
            } => {
                let message = Message::new(protocol, address, command);
                message.map(|message| Some(Done::Known(message))).ok_or(value.error(Fault::OutOfRange))
            }
            Self {
                is_raw: Some(true),
                frequency: Some(frequency),
                duty: Some(duty),
                has_lengths: true,
                length_count: count,
                ..
            } => match count {
                0 => Err(value.error(Fault::TooFew)),
                _ => Ok(Some(Done::Raw(Carrier { frequency, duty }, count))),
            },
            _ => Ok(None),
        }
    }

    fn missing(&self) -> Error {
        let key = match self {
            Self { is_raw: None, .. } => "type",
            Self { is_raw: Some(false), protocol: None, .. } => "protocol",
            Self { is_raw: Some(false), address: None, .. } => "address",
            Self { is_raw: Some(false), .. } => "command",
            Self { frequency: None, .. } => "frequency",
            Self { duty: None, .. } => "duty_cycle",
            Self { .. } => "data",
        };
        Error { line: self.line, fault: Fault::Missing(key) }
    }
}
