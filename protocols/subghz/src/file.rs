// SPDX-License-Identifier: GPL-3.0-only

//! The `.sub` file, which keeps the code of a remote, the bits of an unknown one, or a recording.

use oxiflipper_files::{
    Change, Data, Decimal, Error, Fault, Field, Header, Kind, Line, List, Part, Place, Update, Value, header,
};

use crate::protocols::princeton::{GUARD, checked_guard};
use crate::{BinRaw, Code, Extra, Maker, Name, Pace, Preset, Protocol, Registers, preset};

/// How the radio was set when the signal was heard, and so how it has to be sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Radio {
    /// In hertz.
    pub frequency: u32,
    pub preset: Preset,
    /// Where it was heard, when a GPS module said it.
    pub position: Option<Position>,
}

/// In degrees.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
#[derive(Debug)]
pub struct SubReader<'b> {
    header: Header<()>,
    has_header: bool,
    line: u32,
    frequency: Option<u32>,
    preset: Option<Result<Preset, Error>>,
    registers: Option<([u8; Registers::LONGEST], usize)>,
    latitude: Option<Decimal>,
    longitude: Option<Decimal>,
    named: Option<Named>,
    recording: Option<Place>,
    /// With its line, for when the protocol has no such codes.
    bits: Option<(u16, u32)>,
    key: ([u8; LONGEST_KEY], usize),
    pulse: Option<u32>,
    guard: Option<u32>,
    seed: Option<u32>,
    allows_zero: bool,
    maker: Option<Name>,
    checksum: Option<u8>,
    data: Option<Either>,
    first_half: Option<u64>,
    held: Option<u32>,
    mode: u32,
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

impl<'b> SubReader<'b> {
    /// Blocks of bits go to `bin_raw`, because few files have them and they need much room.
    pub fn new(bin_raw: &'b mut BinRaw) -> Self {
        *bin_raw = BinRaw::EMPTY;
        Self {
            header: Header::new(KINDS),
            has_header: false,
            line: 1,
            frequency: None,
            preset: None,
            registers: None,
            latitude: None,
            longitude: None,
            named: None,
            recording: None,
            bits: None,
            key: ([0; LONGEST_KEY], 0),
            pulse: None,
            guard: None,
            seed: None,
            allows_zero: false,
            maker: None,
            checksum: None,
            data: None,
            first_half: None,
            held: None,
            mode: 0,
            repeats: None,
            bin_raw,
            filled: 0,
        }
    }

    /// Whether that was all it needs, which it is where a recording starts. An error is about the whole file, which
    /// is then not opened.
    pub fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        self.line = part.place.line;
        if !self.has_header {
            self.has_header = self.header.read(part)?.is_some();
            return Ok(false);
        }
        let Some(Field { key, value }) = part.field else { return Ok(false) };
        match key {
            "Frequency" => self.frequency = Some(value.numbers().one()?),
            "Preset" => {
                let name = value.text()?;
                self.preset = Some(Preset::named(name).ok_or(value.error(Fault::Unknown)));
                // Its registers may come before it or after it.
                if name == preset::CUSTOM {
                    self.preset = Some(Err(value.error(Fault::Missing("Custom_preset_data"))));
                }
            }
            "Custom_preset_data" => {
                let (bytes, count) = self.registers.get_or_insert(([0; Registers::LONGEST], 0));
                collect(value.bytes(), bytes, count, value.error(Fault::TooMany))?;
            }
            // The other two are how upstream wrote them once.
            "Lat" | "Latitute" => self.latitude = value.decimals().one()?,
            "Lon" | "Longitude" => self.longitude = value.decimals().one()?,
            "Protocol" => {
                self.named = Some(match value.text()? {
                    "RAW" => Named::Raw,
                    "BinRAW" => Named::BinRaw,
                    name => Named::Protocol(Protocol::named(name).ok_or(value.error(Fault::Unknown))?),
                });
            }
            "RAW_Data" => {
                self.recording.get_or_insert(part.place);
                return Ok(self.named == Some(Named::Raw));
            }
            "Bit" => self.bits = Some((value.numbers().one()?, part.place.line)),
            "Key" => {
                let (bytes, count) = &mut self.key;
                collect(value.bytes(), bytes, count, value.error(Fault::TooMany))?;
            }
            "TE" => {
                let pulse = value.numbers().one()?;
                self.pulse = Some(pulse);
                self.bin_raw.pulse = pulse;
            }
            "Guard_time" => self.guard = Some(value.numbers().one()?),
            "Seed" => self.seed = Some(u32::from_be_bytes(value.bytes().all()?)),
            "AllowZeroSeed" => self.allows_zero = value.switches().one()?,
            "Manufacture" => {
                self.maker = match value.text()? {
                    "" => None,
                    name => Some(Name::new(name).ok_or(value.error(Fault::TooLong))?),
                }
            }
            "CRC" => self.checksum = Some(value.numbers().one()?),
            "Data" => {
                self.data = Some(if value.words().count() > 1 {
                    Either::Bytes(eight(value)?)
                } else {
                    Either::Number(value.numbers().one()?)
                });
            }
            "Secplus_packet_1" => self.first_half = Some(eight(value)?),
            "Duration_Counter" => self.held = Some(value.numbers().one()?),
            "CounterMode" => self.mode = value.numbers().one()?,
            "Repeat" => self.repeats = Some(value.numbers().one()?),
            "Bit_RAW" => {
                self.check_block()?;
                let bits = value.numbers().one()?;
                self.bin_raw.start_block(bits).map_err(|fault| value.error(fault))?;
                self.filled = 0;
            }
            "Data_RAW" => {
                collect(value.bytes(), self.bin_raw.last_block(), &mut self.filled, value.error(Fault::TooMany))?;
            }
            _ => {}
        }
        Ok(false)
    }

    /// What was in the file, once all of it was read.
    pub fn finish(mut self) -> Result<Saved, Error> {
        let line = self.line;
        let missing = |key| Error { line, fault: Fault::Missing(key) };
        if let Some(fault) = self.header.missing() {
            return Err(Error { line: self.line, fault });
        }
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
        let signal = match self.named.ok_or(missing("Protocol"))? {
            Named::Raw => Signal::Raw(self.recording.ok_or(missing("RAW_Data"))?),
            Named::BinRaw if self.pulse.is_none() => return Err(missing("TE")),
            Named::BinRaw if self.bin_raw.bits() == 0 => return Err(missing("Bit_RAW")),
            Named::BinRaw => {
                self.check_block()?;
                Signal::BinRaw
            }
            Named::Protocol(protocol) => Signal::Code(self.code(protocol)?),
        };
        Ok(Saved { radio: Radio { frequency, preset, position }, signal, mode: self.mode, repeats: self.repeats })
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
                let guard = self.guard.and_then(checked_guard).or(Some(GUARD));
                Extra::Pace(Pace { pulse: self.pulse.ok_or(missing("TE"))?, guard })
            }
            Protocol::Smc5326 | Protocol::HoltekHt12x | Protocol::Legrand => {
                Extra::Pace(Pace { pulse: self.pulse.ok_or(missing("TE"))?, guard: None })
            }
            Protocol::KeeLoq => Extra::Maker(Maker { name: self.maker, seed: self.seed }),
            Protocol::StarLine => Extra::Maker(Maker { name: self.maker, seed: None }),
            Protocol::FaacSlh => {
                let seed = self.seed.ok_or(missing("Seed"))?;
                Extra::Seed(Some(seed).filter(|seed| *seed != 0 || self.allows_zero))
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

/// Adds the bytes of one part of a line to those that came before.
pub(crate) fn collect(new: List<'_, u8>, bytes: &mut [u8], count: &mut usize, too_many: Error) -> Result<(), Error> {
    for byte in new {
        *bytes.get_mut(*count).ok_or(too_many)? = byte?;
        *count += 1;
    }
    Ok(())
}

impl Radio {
    /// The start of a file with this code, to which [`Code::lines`] or [`BinRaw::lines`] add the rest.
    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        self.settings(KEY_FILE).chain(self.position_lines())
    }

    /// All of a recording that comes before its first length.
    pub fn recording_lines(&self) -> impl Iterator<Item = Line<'_>> {
        self.settings(RAW_FILE).chain([Line::Field("Protocol", Data::Text("RAW"))])
    }

    fn settings(&self, kind: &'static str) -> impl Iterator<Item = Line<'_>> {
        let custom = match &self.preset {
            Preset::Custom(registers) => [
                Some(Line::Field("Custom_preset_module", Data::Text("CC1101"))),
                Some(Line::Field("Custom_preset_data", Data::Bytes(registers.bytes()))),
            ],
            _ => [None, None],
        };
        let first = [
            Line::Field("Frequency", Data::Number(self.frequency)),
            Line::Field("Preset", Data::Text(self.preset.name())),
        ];
        header(kind, 1).into_iter().chain(first).chain(custom.into_iter().flatten())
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
            // They were in the file already, and sending does not change them.
            Extra::Pace(_) | Extra::Maker(_) | Extra::Seed(_) => None,
            extra => extra.fields()[0],
        };
        // No line has an empty key, so there is nothing to remove when only the key changes.
        Update::new([key, extra.map_or(("", Change::Remove), |(name, data)| (name, Change::Set(data)))])
    }
}
