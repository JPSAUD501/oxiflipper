// SPDX-License-Identifier: GPL-3.0-only

//! The `.sub` file, which keeps the code of a remote, the bits of an unknown one, or a recording.

use core::array::IntoIter;
use core::iter::Flatten;

use oxiflipper_files::{
    Change, Data, Decimal, Error, Fault, Field, Header, Kind, Line, Part, Place, Update, Value, header,
};
use oxiflipper_stays::Stays;

use crate::{BinRaw, Code, Extra, Maker, Name, Pace, Preset, Protocol, Registers, preset};

/// How the radio was set when the signal was heard, and so how it has to be sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Radio {
    /// In hertz.
    pub frequency: u32,
    pub preset: Preset,
    /// Where it was heard, when a GPS module said it.
    pub position: Option<Position>,
}

/// In degrees.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Position {
    pub latitude: Decimal,
    pub longitude: Decimal,
}

/// All that a file says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Saved {
    pub radio: Radio,
    pub signal: Signal,
    /// How the counter of this remote moves. See [`Press::mode`](crate::Press::mode).
    pub mode: u32,
    /// How often one press sends the code at least, when the person changed that by hand.
    pub repeats: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    Code(Code),
    /// The bits are in the [`BinRaw`] that the reader was given.
    BinRaw,
    /// A recording, which is too long to be read with the rest. Its first line is here, and
    /// [`Player`](crate::Player) reads on from it.
    Raw(Place),
}

/// Both open the same things. Upstream names a recording in its own way, and reads either.
const KINDS: &[Kind<()>] =
    &[Kind { name: KEY_FILE, versions: 1..=1, kind: () }, Kind { name: RAW_FILE, versions: 1..=1, kind: () }];
const KEY_FILE: &str = "Flipper SubGhz Key File";
const RAW_FILE: &str = "Flipper SubGhz RAW File";
/// The key of Hormann BiSecur, which has the longest one.
const LONGEST_KEY: usize = 8 + 14;

/// What a file is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Named {
    Protocol(Protocol),
    BinRaw,
    Raw,
}

/// The fields that are one number. The first of each counts.
#[derive(Clone, Copy)]
enum Number {
    Bits,
    Pulse,
    Guard,
    Seed,
    AllowsZero,
    Checksum,
    More,
    Held,
    Mode,
    Repeats,
}

impl Number {
    const COUNT: usize = Self::Repeats as usize + 1;
}

/// What a line of a file says.
#[derive(Clone, Copy)]
enum Says {
    Protocol,
    Recording,
    Number(Number),
    /// Four bytes that are one.
    Seed,
    /// `true` is 1.
    Switch(Number),
    Key,
    Maker,
    /// Two protocols have a field with the same key, one with a number and one with eight bytes.
    Data,
    FirstHalf,
    BlockBits,
    BlockBytes,
    Frequency,
    Preset,
    Registers,
    Latitude,
    Longitude,
}

static FIELDS: [(&str, Says); 24] = [
    ("Protocol", Says::Protocol),
    ("RAW_Data", Says::Recording),
    ("Bit", Says::Number(Number::Bits)),
    ("Key", Says::Key),
    ("TE", Says::Number(Number::Pulse)),
    ("Guard_time", Says::Number(Number::Guard)),
    ("Seed", Says::Seed),
    ("AllowZeroSeed", Says::Switch(Number::AllowsZero)),
    ("Manufacture", Says::Maker),
    ("CRC", Says::Number(Number::Checksum)),
    ("Data", Says::Data),
    ("Secplus_packet_1", Says::FirstHalf),
    ("Duration_Counter", Says::Number(Number::Held)),
    ("CounterMode", Says::Number(Number::Mode)),
    ("Repeat", Says::Number(Number::Repeats)),
    ("Bit_RAW", Says::BlockBits),
    ("Data_RAW", Says::BlockBytes),
    ("Frequency", Says::Frequency),
    ("Preset", Says::Preset),
    (preset::REGISTERS, Says::Registers),
    ("Lat", Says::Latitude),
    ("Lon", Says::Longitude),
    // How upstream wrote these two once.
    ("Latitute", Says::Latitude),
    ("Longitude", Says::Longitude),
];

/// What a part of a file is about, if that is anything we know.
fn said<'a>(part: &Part<'a>) -> Option<(Says, Value<'a>)> {
    let Field { key, value } = part.field?;
    let (_, says) = FIELDS.iter().find(|(name, _)| *name == key)?;
    Some((*says, value))
}

/// Reads a `.sub` file. The fields may come in any order.
///
/// Of a line that is there twice the first counts, because that is the one that an [`Update`] changes. A second list of
/// bytes is an error.
#[derive(Debug)]
pub struct SubReader<'b> {
    /// The first one, which every later answer repeats.
    error: Option<Error>,
    header: Header<()>,
    has_header: bool,
    line: u32,
    /// How many bytes of the last block came.
    filled: usize,
    named: Option<Named>,
    recording: Option<Place>,
    /// With their lines, for when the protocol has no such codes. A line of 0 is that there is none.
    numbers: [(u32, u32); Number::COUNT],
    key: ([u8; LONGEST_KEY], usize),
    /// Of the field that may also be a number.
    rest: Option<u64>,
    first_half: Option<u64>,
    maker: Option<Name>,
    radio: RadioReader,
    bin_raw: Option<&'b mut BinRaw>,
}

/// Reads the [`Radio`] of any file that has one, among fields that belong to someone else.
#[derive(Clone, Copy, Debug)]
pub struct RadioReader {
    frequency: Option<u32>,
    /// With its line.
    preset: Option<(preset::Named, u32)>,
    latitude: Option<Decimal>,
    longitude: Option<Decimal>,
    /// As far as they came, which is before the preset or after it.
    registers: Registers,
}

impl Default for RadioReader {
    fn default() -> Self {
        Self { frequency: None, preset: None, latitude: None, longitude: None, registers: Registers::NONE }
    }
}

impl RadioReader {
    /// Whether the field was one about the radio.
    pub fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        let Some((says, value)) = said(part) else { return Ok(false) };
        self.take(says, value, part)
    }

    fn take(&mut self, says: Says, value: Value<'_>, part: &Part<'_>) -> Result<bool, Error> {
        match says {
            Says::Frequency => first(&mut self.frequency, number(value, u32::MAX)?),
            Says::Preset => {
                let named = preset::Named::of(value.text()?).ok_or(value.error(Fault::Unknown))?;
                first(&mut self.preset, (named, part.place.line));
            }
            Says::Registers => {
                self.registers.collect(part, value)?;
                // Before the preset, nobody knows whether they are wanted.
                if part.is_last && matches!(self.preset, Some((preset::Named::Custom, _))) {
                    self.registers.check().map_err(|fault| value.error(fault))?;
                }
            }
            Says::Latitude | Says::Longitude => {
                let degrees = value.decimals().one()?;
                let place = if let Says::Latitude = says { &mut self.latitude } else { &mut self.longitude };
                *place = place.or(degrees);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// What it was, once all of the file was read. A field that is missing is an error of its last line.
    pub fn finish(&self, line: u32) -> Result<Radio, Error> {
        let missing = |key| Error { line, fault: Fault::Missing(key) };
        let frequency = self.frequency.ok_or(missing("Frequency"))?;
        let (named, line) = self.preset.ok_or(missing("Preset"))?;
        if named == preset::Named::Custom {
            self.registers.check().map_err(|fault| Error { line, fault })?;
        }
        let position = self.latitude.zip(self.longitude).map(|(latitude, longitude)| Position { latitude, longitude });
        // A place in the sea south of Ghana is where a file goes that did not know better.
        let position = position.filter(|position| position.latitude.0 | position.longitude.0 != 0);
        Ok(Radio { frequency, preset: named.with(&self.registers), position })
    }
}

impl<'b> SubReader<'b> {
    /// Blocks of bits go to `bin_raw`, because few files have them and they need much room.
    /// Without it, for whoever only wants the codes, such a file is as one whose protocol nobody knows.
    pub fn new(mut bin_raw: Option<&'b mut BinRaw>) -> Self {
        if let Some(bin_raw) = &mut bin_raw {
            **bin_raw = BinRaw::EMPTY;
        }
        Self {
            error: None,
            header: Header::new(KINDS),
            has_header: false,
            line: 1,
            filled: 0,
            named: None,
            recording: None,
            numbers: [(0, 0); _],
            key: ([0; LONGEST_KEY], 0),
            rest: None,
            first_half: None,
            maker: None,
            radio: RadioReader::default(),
            bin_raw,
        }
    }

    /// Whether that was all it needs, which it is where a recording starts. An error is about the whole file, which
    /// is then not opened.
    pub fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        self.take(part).inspect_err(|error| self.error = Some(*error))
    }

    fn take(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        self.line = part.place.line;
        if !self.has_header {
            self.has_header = self.header.read(part)?.is_some();
            return Ok(false);
        }
        let Some((says, value)) = said(part) else { return Ok(false) };
        match says {
            Says::Protocol => {
                let named = match value.text()? {
                    "RAW" => Named::Raw,
                    "BinRAW" if self.bin_raw.is_some() => Named::BinRaw,
                    name => Named::Protocol(Protocol::named(name).ok_or(value.error(Fault::Unknown))?),
                };
                first(&mut self.named, named);
            }
            Says::Recording => {
                first(&mut self.recording, part.place);
                return Ok(self.named == Some(Named::Raw));
            }
            Says::Number(which) => {
                let most = match which {
                    Number::Bits => u16::MAX.into(),
                    Number::Checksum => u8::MAX.into(),
                    _ => u32::MAX,
                };
                self.say(which, number(value, most)?);
            }
            Says::Switch(which) => self.say(which, switch(value)?.into()),
            Says::Seed => self.say(Number::Seed, u32::from_be_bytes(value.bytes().all()?)),
            Says::Key => self.key.1 = collect(part, value, &mut self.key.0, self.key.1)?,
            Says::Maker => {
                let name = value.text()?;
                if !name.is_empty() {
                    // No key has a longer name than we take, so none of them is the one of this remote.
                    first(&mut self.maker, Name::new(name).unwrap_or(Name::UNKNOWN));
                }
            }
            Says::Data if value.words().count() > 1 => {
                let rest = eight(value)?;
                if self.number(Number::More).is_none() {
                    first(&mut self.rest, rest);
                }
            }
            Says::Data => {
                let more = number(value, u32::MAX)?;
                if self.rest.is_none() {
                    self.say(Number::More, more);
                }
            }
            Says::FirstHalf => first(&mut self.first_half, eight(value)?),
            Says::BlockBits => {
                self.check_block()?;
                let bits = number(value, u16::MAX.into())?;
                if let Some(bin_raw) = &mut self.bin_raw {
                    bin_raw.start_block(bits as u16).map_err(|fault| value.error(fault))?;
                    self.filled = 0;
                }
            }
            Says::BlockBytes => {
                if let Some(bin_raw) = &mut self.bin_raw {
                    self.filled = collect(part, value, bin_raw.last_block(), self.filled)?;
                }
            }
            Says::Frequency | Says::Preset | Says::Registers | Says::Latitude | Says::Longitude => {
                self.radio.take(says, value, part)?;
            }
        }
        Ok(false)
    }

    fn say(&mut self, which: Number, number: u32) {
        let place = &mut self.numbers[which as usize];
        if place.1 == 0 {
            *place = (number, self.line);
        }
    }

    fn number(&self, which: Number) -> Option<u32> {
        let (number, line) = self.numbers[which as usize];
        (line != 0).then_some(number)
    }

    /// What was in the file, once all of it was read.
    pub fn finish(&mut self) -> Result<Saved, Error> {
        if let Some(error) = self.error.or(self.header.missing().map(|fault| self.error(fault))) {
            return Err(error);
        }
        let radio = self.radio.finish(self.line)?;
        let signal = match self.named.ok_or(self.missing("Protocol"))? {
            Named::Raw => Signal::Raw(self.recording.ok_or(self.missing("RAW_Data"))?),
            Named::BinRaw => {
                let pulse = self.pulse();
                match &mut self.bin_raw {
                    Some(bin_raw) if bin_raw.bits() > 0 => bin_raw.pulse = pulse?,
                    _ => return Err(self.missing("Bit_RAW")),
                }
                self.check_block()?;
                Signal::BinRaw
            }
            Named::Protocol(protocol) => Signal::Code(self.code(protocol)?),
        };
        Ok(Saved { radio, signal, mode: self.number(Number::Mode).unwrap_or(0), repeats: self.number(Number::Repeats) })
    }

    const fn error(&self, fault: Fault) -> Error {
        Error { line: self.line, fault }
    }

    const fn missing(&self, key: &'static str) -> Error {
        self.error(Fault::Missing(key))
    }

    /// While pulses that last no time go out, nothing waits, and no other task has its turn.
    fn pulse(&self) -> Result<u32, Error> {
        match self.numbers[Number::Pulse as usize] {
            (_, 0) => Err(self.missing("TE")),
            (0, line) => Err(Error { line, fault: Fault::OutOfRange }),
            (pulse, _) => Ok(pulse),
        }
    }

    /// The bytes of the last block have to be there before anything else.
    fn check_block(&mut self) -> Result<(), Error> {
        let is_whole = self.bin_raw.as_mut().is_none_or(|bin_raw| bin_raw.last_block().len() == self.filled);
        if is_whole { Ok(()) } else { Err(self.missing("Data_RAW")) }
    }

    fn code(&self, protocol: Protocol) -> Result<Code, Error> {
        let (bits, line) = self.numbers[Number::Bits as usize];
        if line == 0 {
            return Err(self.missing("Bit"));
        }
        let (key, count) = &self.key;
        let expected = if protocol == Protocol::HormannBiSecur { LONGEST_KEY } else { 8 };
        match *count {
            0 => return Err(self.missing("Key")),
            count if count < expected => return Err(self.error(Fault::TooFew)),
            count if count > expected => return Err(self.error(Fault::TooMany)),
            _ => {}
        }
        let first = u64::from_be_bytes(key.first_chunk().copied().unwrap_or_default());
        let mut code = Code::new(protocol, bits as u16, first).ok_or(Error { line, fault: Fault::OutOfRange })?;
        let seed = self.number(Number::Seed);
        let need = |which, key| self.number(which).ok_or(self.missing(key));
        code.set_extra(match protocol {
            Protocol::Princeton | Protocol::Smc5326 | Protocol::HoltekHt12x | Protocol::Legrand => {
                let guard = || self.number(Number::Guard).and_then(Pace::guard).unwrap_or(Pace::GUARD);
                Extra::Pace(Pace { pulse: self.pulse()?, guard: (protocol == Protocol::Princeton).then(guard) })
            }
            Protocol::KeeLoq => Extra::Maker(Maker { name: self.maker, seed }),
            Protocol::StarLine => Extra::Maker(Maker { name: self.maker, seed: None }),
            Protocol::FaacSlh => {
                let seed = need(Number::Seed, "Seed")?;
                Extra::Seed(Some(seed).filter(|seed| *seed != 0 || self.number(Number::AllowsZero) == Some(1)))
            }
            Protocol::NiceFlorS if bits == 72 => Extra::More(need(Number::More, "Data")?),
            Protocol::SecurityPlus2 => Extra::FirstHalf(self.first_half.ok_or(self.missing("Secplus_packet_1"))?),
            Protocol::AlutechAt4n => Extra::Checksum(need(Number::Checksum, "CRC")? as u8),
            Protocol::KingGatesStylo4k => Extra::Rest(self.rest.ok_or(self.missing("Data"))?),
            Protocol::SomfyKeytis => Extra::Held(need(Number::Held, "Duration_Counter")?),
            Protocol::HormannBiSecur => Extra::Long(key.last_chunk().copied().unwrap_or_default()),
            _ => Extra::None,
        });
        Ok(code)
    }
}

/// One number that is not above this.
pub(crate) fn number(value: Value<'_>, most: u32) -> Result<u32, Error> {
    let number = value.numbers().one()?;
    if number <= most { Ok(number) } else { Err(value.error(Fault::OutOfRange)) }
}

pub(crate) fn switch(value: Value<'_>) -> Result<bool, Error> {
    value.switches().one()
}

fn eight(value: Value<'_>) -> Result<u64, Error> {
    value.bytes().all().map(u64::from_be_bytes)
}

fn first<T>(place: &mut Option<T>, value: T) {
    place.get_or_insert(value);
}

/// Adds the bytes of one part of a line to those of its other parts, and gives how many there are then. All of them come
/// from one line.
pub(crate) fn collect(part: &Part<'_>, value: Value<'_>, bytes: &mut [u8], mut count: usize) -> Result<usize, Error> {
    if part.is_first && count > 0 {
        return Err(value.error(Fault::TooMany));
    }
    for byte in value.bytes() {
        *bytes.get_mut(count).ok_or(value.error(Fault::TooMany))? = byte?;
        count += 1;
    }
    if part.is_last && count == 0 {
        return Err(value.error(Fault::TooFew));
    }
    Ok(count)
}

/// The lines of one piece of a file, of which some may not be there. All pieces have the same type, because whatever writes
/// a file is there again for each one.
pub type Lines<'a> = Flatten<IntoIter<Option<Line<'a>>, 8>>;

/// The first ones of these. No piece has more than eight.
pub fn lines<'a>(all: &[Option<Line<'a>>]) -> Lines<'a> {
    let mut lines = [None; 8];
    lines.iter_mut().zip(all).for_each(|(place, line)| *place = *line);
    lines.into_iter().flatten()
}

impl Radio {
    /// The start of a file with this code, to which [`Code::lines`] or [`BinRaw::lines`] add the rest.
    pub fn lines(&self) -> Lines<'_> {
        let [latitude, longitude] = self.position_lines();
        self.settings_and(KEY_FILE, [Some(latitude), Some(longitude)])
    }

    /// All of a recording that comes before its first length.
    pub fn recording_lines(&self) -> impl Iterator<Item = Line<'_>> {
        self.settings_and(RAW_FILE, [Some(Line::Field("Protocol", Data::Text("RAW"))), None])
    }

    /// The start of a file of any kind, in its first version. It has no place for the position.
    pub fn settings(&self, kind: &'static str) -> Lines<'_> {
        self.settings_and(kind, [None, None])
    }

    fn settings_and<'a>(&'a self, kind: &'static str, [one, other]: [Option<Line<'a>>; 2]) -> Lines<'a> {
        let [module, data] = match &self.preset {
            Preset::Custom(registers) => [
                Some(Line::Field("Custom_preset_module", Data::Text("CC1101"))),
                Some(Line::Field(preset::REGISTERS, Data::Bytes(registers.bytes()))),
            ],
            _ => [None, None],
        };
        let [kind, version] = header(kind, 1);
        let frequency = Line::Field("Frequency", Data::Number(self.frequency));
        let preset = Line::Field("Preset", Data::Text(self.preset.name()));
        lines(&[Some(kind), Some(version), Some(frequency), Some(preset), module, data, one, other])
    }

    fn position_lines(&self) -> [Line<'_>; 2] {
        [
            Line::Field("Lat", Data::Decimal(self.position.map(|position| position.latitude))),
            Line::Field("Lon", Data::Decimal(self.position.map(|position| position.longitude))),
        ]
    }
}

impl Code {
    /// What changes in the file of a remote after it was sent. Everything else in it stays as the person has it.
    pub fn update(&self) -> Update<'_, 2> {
        let key = ("Key", Change::Set(self.key_data()));
        let extra = match self.extra() {
            // They were in the file already, and nothing changes them.
            Extra::Pace(_) | Extra::Maker(_) => None,
            // A receiver has the one of its first remote, which another one gets when it is taught.
            Extra::Seed(None) => None,
            extra => extra.fields()[0],
        };
        // No line has an empty key, so there is nothing to remove when only the key changes.
        Update::new([key, extra.map_or(("", Change::Remove), |(name, data)| (name, Change::Set(data)))])
    }
}

/// What somebody changes in the file of a remote by hand. Without a code it is about the rest of the file.
#[derive(Clone, Copy, Default, Debug)]
pub struct Edit<'c> {
    /// The remote as it is now, with whose it is.
    pub code: Option<&'c Code>,
    pub mode: Option<u32>,
    pub frequency: Option<u32>,
}

impl<'c> Edit<'c> {
    pub fn update(&self) -> Update<'c, 5> {
        let set = |field: Option<(&'static str, Data<'c>)>| match field {
            Some((name, data)) => (name, Change::Set(data)),
            None => ("", Change::Remove),
        };
        let number = |name, number: Option<u32>| set(number.map(|number| (name, Data::Number(number))));
        let [first, second] = match self.code.map(|code| code.extra()) {
            None | Some(Extra::Pace(_)) => [None, None],
            Some(extra) => extra.fields(),
        };
        Update::new([
            set(self.code.map(|code| ("Key", code.key_data()))),
            set(first),
            set(second),
            number("CounterMode", self.mode),
            number("Frequency", self.frequency),
        ])
    }
}
