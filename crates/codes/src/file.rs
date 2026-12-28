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
    radio: RadioReader,
    named: Option<Named>,
    recording: Option<Place>,
    /// With its line, for when the protocol has no such codes.
    bits: Option<(u16, u32)>,
    key: ([u8; LONGEST_KEY], usize),
    /// And in which line.
    pulse: Option<(u32, u32)>,
    guard: Option<u32>,
    seed: Option<u32>,
    allows_zero: Option<bool>,
    maker: Option<Name>,
    checksum: Option<u8>,
    data: Option<Either>,
    first_half: Option<u64>,
    held: Option<u32>,
    mode: Option<u32>,
    repeats: Option<u32>,
    bin_raw: &'b mut BinRaw,
    /// How many bytes of the last block came.
    filled: usize,
}

/// Two protocols have a field with the same key, one with a number and one with eight bytes.
#[derive(Clone, Copy, Debug)]
enum Either {
    Number(u32),
    Bytes(u64),
}

/// Reads the [`Radio`] of any file that has one, among fields that belong to someone else.
#[derive(Clone, Copy, Default, Debug)]
pub struct RadioReader {
    frequency: Option<u32>,
    preset: Option<Result<Preset, Error>>,
    registers: Option<([u8; Registers::LONGEST], usize)>,
    latitude: Option<Decimal>,
    longitude: Option<Decimal>,
}

impl RadioReader {
    /// Whether the field was one about the radio.
    pub fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        let Some(Field { key, value }) = part.field else { return Ok(false) };
        match key {
            "Frequency" => first(&mut self.frequency, value.numbers().one()?),
            "Preset" => {
                let preset = match value.text()? {
                    // Its registers may come before it or after it.
                    preset::CUSTOM => Err(value.error(Fault::Missing("Custom_preset_data"))),
                    name => Ok(Preset::named(name).ok_or(value.error(Fault::Unknown))?),
                };
                first(&mut self.preset, preset);
            }
            "Custom_preset_data" => {
                let (bytes, count) = self.registers.get_or_insert(([0; Registers::LONGEST], 0));
                collect(part, value, bytes, count)?;
                // Before the preset, nobody knows whether they are wanted.
                if part.is_last && matches!(self.preset, Some(Err(_))) {
                    Registers::new(&bytes[..*count]).map_err(|fault| value.error(fault))?;
                }
            }
            // The other two are how upstream wrote them once.
            "Lat" | "Latitute" => self.latitude = self.latitude.or(value.decimals().one()?),
            "Lon" | "Longitude" => self.longitude = self.longitude.or(value.decimals().one()?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// What it was, once all of the file was read. A field that is missing is an error of its last line.
    pub fn finish(&self, line: u32) -> Result<Radio, Error> {
        let missing = |key| Error { line, fault: Fault::Missing(key) };
        let frequency = self.frequency.ok_or(missing("Frequency"))?;
        let preset = match (self.preset.ok_or(missing("Preset"))?, self.registers) {
            (Err(Error { fault: Fault::Missing(_), line }), Some((bytes, count))) => {
                Preset::Custom(Registers::new(&bytes[..count]).map_err(|fault| Error { line, fault })?)
            }
            (preset, _) => preset?,
        };
        // A place in the sea south of Ghana is where a file goes that did not know better.
        let is_known =
            self.latitude.unwrap_or_default() != Decimal(0) || self.longitude.unwrap_or_default() != Decimal(0);
        let position = match (self.latitude, self.longitude) {
            (Some(latitude), Some(longitude)) if is_known => Some(Position { latitude, longitude }),
            _ => None,
        };
        Ok(Radio { frequency, preset, position })
    }
}

impl<'b> SubReader<'b> {
    /// Blocks of bits go to `bin_raw`, because few files have them and they need much room.
    pub fn new(bin_raw: &'b mut BinRaw) -> Self {
        *bin_raw = BinRaw::EMPTY;
        Self {
            error: None,
            header: Header::new(KINDS),
            has_header: false,
            line: 1,
            radio: RadioReader::default(),
            named: None,
            recording: None,
            bits: None,
            key: ([0; LONGEST_KEY], 0),
            pulse: None,
            guard: None,
            seed: None,
            allows_zero: None,
            maker: None,
            checksum: None,
            data: None,
            first_half: None,
            held: None,
            mode: None,
            repeats: None,
            bin_raw,
            filled: 0,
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
        if self.radio.read(part)? {
            return Ok(false);
        }
        let Some(Field { key, value }) = part.field else { return Ok(false) };
        match key {
            "Protocol" => {
                let named = match value.text()? {
                    "RAW" => Named::Raw,
                    "BinRAW" => Named::BinRaw,
                    name => Named::Protocol(Protocol::named(name).ok_or(value.error(Fault::Unknown))?),
                };
                first(&mut self.named, named);
            }
            "RAW_Data" => {
                first(&mut self.recording, part.place);
                return Ok(self.named == Some(Named::Raw));
            }
            "Bit" => first(&mut self.bits, (value.numbers().one()?, part.place.line)),
            "Key" => collect(part, value, &mut self.key.0, &mut self.key.1)?,
            "TE" => {
                self.bin_raw.pulse = self.pulse.get_or_insert((value.numbers().one()?, part.place.line)).0;
            }
            "Guard_time" => first(&mut self.guard, value.numbers().one()?),
            "Seed" => first(&mut self.seed, u32::from_be_bytes(value.bytes().all()?)),
            "AllowZeroSeed" => first(&mut self.allows_zero, value.switches().one()?),
            "Manufacture" => {
                let name = value.text()?;
                if !name.is_empty() {
                    // No key has a longer name than we take, so none of them is the one of this remote.
                    first(&mut self.maker, Name::new(name).unwrap_or(Name::UNKNOWN));
                }
            }
            "CRC" => first(&mut self.checksum, value.numbers().one()?),
            "Data" => {
                let data = if value.words().count() > 1 {
                    Either::Bytes(eight(value)?)
                } else {
                    Either::Number(value.numbers().one()?)
                };
                first(&mut self.data, data);
            }
            "Secplus_packet_1" => first(&mut self.first_half, eight(value)?),
            "Duration_Counter" => first(&mut self.held, value.numbers().one()?),
            "CounterMode" => first(&mut self.mode, value.numbers().one()?),
            "Repeat" => first(&mut self.repeats, value.numbers().one()?),
            "Bit_RAW" => {
                self.check_block()?;
                let bits = value.numbers().one()?;
                self.bin_raw.start_block(bits).map_err(|fault| value.error(fault))?;
                self.filled = 0;
            }
            "Data_RAW" => collect(part, value, self.bin_raw.last_block(), &mut self.filled)?,
            _ => {}
        }
        Ok(false)
    }

    /// What was in the file, once all of it was read.
    pub fn finish(mut self) -> Result<Saved, Error> {
        let line = self.line;
        let missing = |key| Error { line, fault: Fault::Missing(key) };
        if let Some(error) = self.error.or(self.header.missing().map(|fault| Error { line, fault })) {
            return Err(error);
        }
        let radio = self.radio.finish(line)?;
        let signal = match self.named.ok_or(missing("Protocol"))? {
            Named::Raw => Signal::Raw(self.recording.ok_or(missing("RAW_Data"))?),
            Named::BinRaw if self.bin_raw.bits() == 0 => return Err(missing("Bit_RAW")),
            Named::BinRaw => {
                self.pulse()?;
                self.check_block()?;
                Signal::BinRaw
            }
            Named::Protocol(protocol) => Signal::Code(self.code(protocol)?),
        };
        Ok(Saved { radio, signal, mode: self.mode.unwrap_or(0), repeats: self.repeats })
    }

    /// While pulses that last no time go out, nothing waits, and no other task has its turn.
    fn pulse(&self) -> Result<u32, Error> {
        match self.pulse {
            None => Err(Error { line: self.line, fault: Fault::Missing("TE") }),
            Some((0, line)) => Err(Error { line, fault: Fault::OutOfRange }),
            Some((pulse, _)) => Ok(pulse),
        }
    }

    /// The bytes of the last block have to be there before anything else.
    fn check_block(&mut self) -> Result<(), Error> {
        let is_whole = self.bin_raw.last_block().len() == self.filled;
        is_whole.then_some(()).ok_or(Error { line: self.line, fault: Fault::Missing("Data_RAW") })
    }

    fn code(&self, protocol: Protocol) -> Result<Code, Error> {
        let missing = |key| Error { line: self.line, fault: Fault::Missing(key) };
        let (bits, line) = self.bits.ok_or(missing("Bit"))?;
        let (key, count) = &self.key;
        let expected = if protocol == Protocol::HormannBiSecur { LONGEST_KEY } else { 8 };
        if *count == 0 {
            return Err(missing("Key"));
        }
        if *count != expected {
            let fault = if *count < expected { Fault::TooFew } else { Fault::TooMany };
            return Err(Error { line: self.line, fault });
        }
        let first = u64::from_be_bytes(key.first_chunk().copied().unwrap_or_default());
        let code = Code::new(protocol, bits, first).ok_or(Error { line, fault: Fault::OutOfRange })?;
        let extra = match protocol {
            Protocol::Princeton => {
                let guard = self.guard.and_then(Pace::guard).or(Some(Pace::GUARD));
                Extra::Pace(Pace { pulse: self.pulse()?, guard })
            }
            Protocol::Smc5326 | Protocol::HoltekHt12x | Protocol::Legrand => {
                Extra::Pace(Pace { pulse: self.pulse()?, guard: None })
            }
            Protocol::KeeLoq => Extra::Maker(Maker { name: self.maker, seed: self.seed }),
            Protocol::StarLine => Extra::Maker(Maker { name: self.maker, seed: None }),
            Protocol::FaacSlh => {
                let seed = self.seed.ok_or(missing("Seed"))?;
                Extra::Seed(Some(seed).filter(|seed| *seed != 0 || self.allows_zero == Some(true)))
            }
            Protocol::NiceFlorS if bits == 72 => match self.data {
                Some(Either::Number(more)) => Extra::More(more),
                _ => return Err(missing("Data")),
            },
            Protocol::SecurityPlus2 => Extra::FirstHalf(self.first_half.ok_or(missing("Secplus_packet_1"))?),
            Protocol::AlutechAt4n => Extra::Checksum(self.checksum.ok_or(missing("CRC"))?),
            Protocol::KingGatesStylo4k => match self.data {
                Some(Either::Bytes(rest)) => Extra::Rest(rest),
                _ => return Err(missing("Data")),
            },
            Protocol::SomfyKeytis => Extra::Held(self.held.ok_or(missing("Duration_Counter"))?),
            Protocol::HormannBiSecur => Extra::Long(key.last_chunk().copied().unwrap_or_default()),
            _ => Extra::None,
        };
        Ok(code.with(extra))
    }
}

fn eight(value: Value<'_>) -> Result<u64, Error> {
    value.bytes().all().map(u64::from_be_bytes)
}

fn first<T>(place: &mut Option<T>, value: T) {
    place.get_or_insert(value);
}

/// Adds the bytes of one part of a line to those of its other parts. All of them come from one line.
pub(crate) fn collect(part: &Part<'_>, value: Value<'_>, bytes: &mut [u8], count: &mut usize) -> Result<(), Error> {
    if part.is_first && *count > 0 {
        return Err(value.error(Fault::TooMany));
    }
    for byte in value.bytes() {
        *bytes.get_mut(*count).ok_or(value.error(Fault::TooMany))? = byte?;
        *count += 1;
    }
    if part.is_last && *count == 0 {
        return Err(value.error(Fault::TooFew));
    }
    Ok(())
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
                Some(Line::Field("Custom_preset_data", Data::Bytes(registers.bytes()))),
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
