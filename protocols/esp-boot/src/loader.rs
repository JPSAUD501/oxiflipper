// SPDX-License-Identifier: GPL-3.0-only

use crate::Chip;
use crate::chip::{DATE, MAGIC, SECTOR};
use crate::command::{Command, Length, PIECE, Packet, Refusal};
use crate::md5::Md5;
use crate::slip::{End, Reader};

/// How much of a file goes in one command.
pub const BLOCK: usize = 1024;

/// How long the ROM has to answer, in milliseconds.
const ANSWER: u32 = 1000;
const SHORT: u32 = 100;
/// How long it has for what takes longer with more of the flash, at the least and for a million bytes.
const LEAST: u32 = 3000;
const ERASING: u32 = 10_000;
const DIGESTING: u32 = 8000;

/// How often a board is called before it is not there, and how long after each call.
const CALLS: u8 = 10;
const PAUSE: u32 = 100;
/// How often a block is sent before it is given up.
const ATTEMPTS: u8 = 10;
/// How often the flash is looked at before it is not there.
const LOOKS: u8 = 10;

/// What a flash that does not say its size is taken for.
const ASSUMED: u32 = 2 << 20;

const fn long(length: u32, million: u32) -> u32 {
    let time = length as u64 * million as u64 / 1_000_000;
    if time > LEAST as u64 { time as u32 } else { LEAST }
}

/// What the loader can be asked for. Addresses and lengths are in bytes of the flash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    /// Finds the board and which chip it has. It comes first, after each start of the board.
    Connect,
    /// Goes on at another speed.
    Speed(u32),
    /// Erases the place of a file and writes it, and then lets the chip check it if the person wants.
    Write {
        address: u32,
        length: u32,
        is_checked: bool,
    },
    /// Both have to be whole sectors of 4096 bytes.
    Erase {
        address: u32,
        length: u32,
    },
    EraseAll,
    Read {
        address: u32,
        length: u32,
    },
    /// The address that the chip has on a network.
    Address,
    /// What was locked in it.
    Security,
    /// Ends the writing, and starts the board again or not. The line for a reset does the same.
    End {
        is_starting: bool,
    },
}

/// What the loader wants next.
#[derive(Clone, Debug)]
pub enum Step<'a> {
    /// There is no job.
    Idle,
    /// Send these bytes.
    Send(Packet<'a>),
    /// Give to [`Loader::hear`] what comes on the line, and ask again after that or at this time.
    Listen {
        until: u64,
    },
    /// Ask again at this time.
    Wait {
        until: u64,
    },
    /// Give this part of the file to [`Loader::load`], at once or in pieces.
    Load {
        at: u32,
        length: usize,
    },
    /// Go on at this speed, which the ROM has already done.
    Speed(u32),
    /// A part of the flash that was asked for, and where it is in all of it.
    Read {
        at: u32,
        bytes: &'a [u8],
    },
    Done(Found),
    Failed(Fault),
}

/// What a job found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    Nothing,
    Chip(Chip),
    /// The file is in the flash. It was not checked if nobody asked or if the ROM cannot.
    Written {
        is_checked: bool,
    },
    Address([u8; 6]),
    Security(Security),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// Nothing came in time.
    Silent,
    /// Something came that cannot be right.
    Garbled,
    Refused(Refusal),
    /// It answers, and is no chip of [`Chip::ALL`].
    UnknownChip,
    /// There was no [`Job::Connect`] that went well.
    NotConnected,
    /// The ROM of this chip cannot.
    Unable,
    /// The address or the length are not where the flash can start or end.
    Uneven,
    /// It does not fit in the flash, which has so many bytes.
    TooLong(u32),
    /// The flash does not say how big it is, so all of it cannot be erased.
    UnknownFlash,
    /// What is in the flash is not what was sent.
    Different,
}

/// What a chip says about its locks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Security {
    /// None for one that is not known.
    pub chip: Option<Chip>,
    /// The version of the chip, where it says one.
    pub revision: u32,
    pub is_flash_encrypted: bool,
    flags: u32,
}

/// The value is the bit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protection {
    /// It only starts firmware that was signed.
    SecureBoot = 0,
    AggressiveRevoke = 1,
    /// The ROM only takes the commands that write the flash.
    SecureDownload = 2,
    RevokedKey0 = 3,
    RevokedKey1 = 4,
    RevokedKey2 = 5,
    JtagOffBySoftware = 6,
    JtagOffForGood = 7,
    UsbOff = 8,
    DataCacheOff = 9,
    InstructionCacheOff = 10,
}

impl Security {
    pub const fn has(&self, protection: Protection) -> bool {
        self.flags & 1 << protection as u32 != 0
    }

    /// Flags of 32 bits, how the encryption is, what its seven keys are for, its number and its version. The ESP32-S2 ends
    /// before the number.
    fn of(bytes: &[u8]) -> Option<Self> {
        let word = |at: usize| bytes.get(at..at + 4)?.try_into().ok().map(u32::from_le_bytes);
        let chip = word(12).map_or(Some(Chip::Esp32S2), Chip::of_id);
        Some(Self {
            chip,
            revision: word(16).unwrap_or(0),
            // Each time that it is turned on or off burns one more of these fuses.
            is_flash_encrypted: bytes.get(4)?.count_ones() % 2 == 1,
            flags: word(0)?,
        })
    }
}

/// Does the jobs. It keeps what it found out about the board from one to the next.
#[derive(Clone, Debug)]
pub struct Loader {
    chip: Option<Chip>,
    size: Option<Size>,
    stage: Stage,
    line: Line,
    reader: Reader,
    block: [u8; BLOCK],
    loaded: usize,
    digest: Md5,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Size {
    Known(u32),
    Assumed,
}

impl Size {
    const fn bytes(self) -> u32 {
        match self {
            Self::Known(bytes) => bytes,
            Self::Assumed => ASSUMED,
        }
    }
}

/// What the line is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Line {
    Free,
    Listening { code: u8, length: Length, answers: u8, until: u64 },
    Heard(Result<(), Fault>),
    Resting { until: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Idle,
    /// A command is on its way, or is the next to go.
    Ask(Ask),
    /// Nobody answered the call.
    Rest {
        calls: u8,
    },
    Load(File),
    Show(Area),
    Speed(u32),
    Done(Found),
    Failed(Fault),
}

/// What is asked of the ROM, and what for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ask {
    Sync { calls: u8 },
    Identify,
    Magic,
    Date,
    Fuse(Chip, [u32; 2]),
    OtherFuse(Chip, [u32; 2], u32),
    Attach(Chip, u32),
    Size(Chip, Work, Look),
    Parameters(Chip, Work, u32),
    Begin(Chip, File),
    Data { file: File, attempts: u8 },
    Digest(File),
    Erase(Chip, Area),
    Read(Area),
    Speed(u32),
    Address(Chip),
    OtherAddress(Chip, u32),
    Security,
    End { is_starting: bool },
}

/// What can only start once the size of the flash is known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Work {
    Write(File),
    Erase(Area),
    EraseAll,
    Read(Area),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct File {
    address: u32,
    length: u32,
    is_checked: bool,
    /// How much of it is written.
    at: u32,
}

impl File {
    /// The flash takes whole words.
    const fn padded(&self) -> u32 {
        self.length.next_multiple_of(4)
    }

    const fn part(&self) -> usize {
        let left = (self.length - self.at) as usize;
        if left < BLOCK { left } else { BLOCK }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Area {
    address: u32,
    length: u32,
    /// How much of it was read.
    at: u32,
}

impl Area {
    /// Where the piece is that has the next byte, and where in it that byte is.
    const fn piece(&self) -> (u32, u32) {
        let address = self.address + self.at;
        (address - address % PIECE, address % PIECE)
    }

    const fn part(&self) -> u32 {
        let (_, from) = self.piece();
        let (left, room) = (self.length - self.at, PIECE - from);
        if left < room { left } else { room }
    }
}

/// The steps of asking the flash for its number: the registers are kept, set for the question, and put back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Look {
    User,
    User2 { user: u32 },
    SetLength(Kept),
    SetUser(Kept),
    SetUser2(Kept),
    Clear(Kept),
    Go(Kept),
    Wait { kept: Kept, looks: u8 },
    Number(Kept),
    PutUser { kept: Kept, size: Option<u32> },
    PutUser2 { kept: Kept, size: Option<u32> },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Kept {
    user: u32,
    user_2: u32,
}

/// The bit of the command register that starts what the others describe, and that goes off when it is done.
const GO: u32 = 1 << 18;

impl Look {
    const fn command(self, chip: Chip) -> Command<'static> {
        /// A command goes out, and an answer comes in.
        const USER: u32 = 1 << 31 | 1 << 28;
        /// It has eight bits, and asks who made the flash and how big it is (JEDEC's read identification).
        const IDENTIFY: u32 = 7 << 28 | 0x9F;
        let registers = chip.registers();
        let (address, value) = match self {
            Self::User => return Command::ReadRegister(registers.user),
            Self::User2 { .. } => return Command::ReadRegister(registers.user_2),
            Self::Wait { .. } => return Command::ReadRegister(registers.command),
            Self::Number(_) => return Command::ReadRegister(registers.data),
            Self::SetLength(_) => registers.length,
            Self::SetUser(_) => (registers.user, USER),
            Self::SetUser2(_) => (registers.user_2, IDENTIFY),
            Self::Clear(_) => (registers.data, 0),
            Self::Go(_) => (registers.command, GO),
            Self::PutUser { kept, .. } => (registers.user, kept.user),
            Self::PutUser2 { kept, .. } => (registers.user_2, kept.user_2),
        };
        Command::WriteRegister { address, value }
    }

    /// What comes after the answer, or how big the flash is.
    fn after(self, value: u32) -> Result<Self, Option<u32>> {
        Ok(match self {
            Self::User => Self::User2 { user: value },
            Self::User2 { user } => Self::SetLength(Kept { user, user_2: value }),
            Self::SetLength(kept) => Self::SetUser(kept),
            Self::SetUser(kept) => Self::SetUser2(kept),
            Self::SetUser2(kept) => Self::Clear(kept),
            Self::Clear(kept) => Self::Go(kept),
            Self::Go(kept) => Self::Wait { kept, looks: 1 },
            Self::Wait { kept, .. } if value & GO == 0 => Self::Number(kept),
            Self::Wait { kept, looks } if looks < LOOKS => Self::Wait { kept, looks: looks + 1 },
            Self::Wait { kept, .. } => Self::PutUser { kept, size: None },
            Self::Number(kept) => Self::PutUser { kept, size: capacity((value >> 16) as u8) },
            Self::PutUser { kept, size } => Self::PutUser2 { kept, size },
            Self::PutUser2 { size, .. } => return Err(size),
        })
    }
}

/// There is no rule for what a flash says here. These are the ones that Espressif's esptool knows.
const fn capacity(code: u8) -> Option<u32> {
    match code {
        0x12..=0x1C => Some(1 << code),
        0x20..=0x22 => Some(1 << (code - 0x20 + 26)),
        0x32..=0x3A => Some(1 << (code - 0x20)),
        _ => None,
    }
}

impl Default for Loader {
    fn default() -> Self {
        Self::new()
    }
}

impl Loader {
    pub const fn new() -> Self {
        Self {
            chip: None,
            size: None,
            stage: Stage::Idle,
            line: Line::Free,
            reader: Reader::new(),
            block: [0; BLOCK],
            loaded: 0,
            digest: Md5::new(),
        }
    }

    /// The one that [`Job::Connect`] found.
    pub const fn chip(&self) -> Option<Chip> {
        self.chip
    }

    /// Starts a job, instead of any that is not done.
    pub fn begin(&mut self, job: Job) {
        self.line = Line::Free;
        self.stage = match (job, self.chip) {
            (Job::Connect, _) => {
                self.chip = None;
                self.size = None;
                Stage::Ask(Ask::Sync { calls: 1 })
            }
            (_, None) => Stage::Failed(Fault::NotConnected),
            (Job::Speed(_) | Job::Address, Some(chip)) if !chip.is_able() => Stage::Failed(Fault::Unable),
            (Job::Speed(speed), _) => Stage::Ask(Ask::Speed(speed)),
            (Job::Address, Some(chip)) => Stage::Ask(Ask::Address(chip)),
            (Job::Security, _) => Stage::Ask(Ask::Security),
            (Job::End { is_starting }, _) => Stage::Ask(Ask::End { is_starting }),
            (Job::Write { address, .. }, _) if address % 4 != 0 => Stage::Failed(Fault::Uneven),
            (Job::Write { address, length, is_checked }, Some(chip)) => {
                self.prepare(chip, Work::Write(File { address, length, is_checked, at: 0 }))
            }
            (Job::Erase { address, length }, _) if address % SECTOR != 0 || length % SECTOR != 0 => {
                Stage::Failed(Fault::Uneven)
            }
            (Job::Erase { address, length }, Some(chip)) => {
                self.prepare(chip, Work::Erase(Area { address, length, at: 0 }))
            }
            (Job::EraseAll, Some(chip)) => self.prepare(chip, Work::EraseAll),
            (Job::Read { address, length }, Some(chip)) => {
                self.prepare(chip, Work::Read(Area { address, length, at: 0 }))
            }
        };
    }

    fn prepare(&self, chip: Chip, work: Work) -> Stage {
        Stage::Ask(match self.size {
            Some(size) => Ask::Parameters(chip, work, size.bytes()),
            None => Ask::Size(chip, work, Look::User),
        })
    }

    /// What to do now. `now` is in milliseconds, from any start.
    pub fn next(&mut self, now: u64) -> Step<'_> {
        match self.line {
            Line::Listening { until, .. } if now < until => return Step::Listen { until },
            Line::Resting { until } if now < until => return Step::Wait { until },
            Line::Listening { .. } => self.answered(Err(Fault::Silent)),
            Line::Heard(result) => self.answered(result),
            Line::Resting { .. } | Line::Free => {}
        }
        self.line = Line::Free;
        match self.stage {
            Stage::Idle => Step::Idle,
            Stage::Ask(ask) => {
                let (command, time) = ask.command(&self.block);
                self.line = Line::Listening {
                    code: command.code(),
                    length: command.answer(),
                    answers: command.answers(),
                    until: now + u64::from(time),
                };
                Step::Send(command.packet())
            }
            Stage::Rest { calls } => {
                let until = now + u64::from(PAUSE);
                self.line = Line::Resting { until };
                self.stage = Stage::Ask(Ask::Sync { calls: calls + 1 });
                Step::Wait { until }
            }
            Stage::Load(file) => Step::Load { at: file.at + self.loaded as u32, length: file.part() - self.loaded },
            Stage::Show(area) => {
                let (from, length) = (area.piece().1 as usize, area.part());
                let next = Area { at: area.at + length, ..area };
                self.stage = Self::read(next);
                let bytes = &self.reader.packet()[8..][from..][..length as usize];
                Step::Read { at: area.at, bytes }
            }
            Stage::Speed(speed) => {
                self.stage = Stage::Done(Found::Nothing);
                Step::Speed(speed)
            }
            Stage::Done(found) => {
                self.stage = Stage::Idle;
                Step::Done(found)
            }
            Stage::Failed(fault) => {
                self.stage = Stage::Idle;
                Step::Failed(fault)
            }
        }
    }

    /// Takes the next bytes of the file, and gives how many it took. It takes none when it did not ask for any.
    pub fn load(&mut self, bytes: &[u8]) -> usize {
        let Stage::Load(file) = self.stage else { return 0 };
        let part = file.part();
        let length = bytes.len().min(part - self.loaded);
        self.block[self.loaded..][..length].copy_from_slice(&bytes[..length]);
        self.loaded += length;
        if self.loaded == part {
            // What is left of the last block stays as it was erased.
            self.block[part..].fill(0xFF);
            self.digest.add(&self.block[..part.next_multiple_of(4)]);
            self.stage = Stage::Ask(Ask::Data { file, attempts: 1 });
        }
        length
    }

    /// Takes what came on the line.
    pub fn hear(&mut self, bytes: &[u8]) {
        for byte in bytes {
            let Line::Listening { code, length, answers, until } = self.line else { return };
            let result = match self.reader.feed(*byte) {
                None => continue,
                Some(End::Broken) => Err(Fault::Garbled),
                Some(End::Packet) => match answer(self.reader.packet(), code, length) {
                    None => continue,
                    Some(result) => result.map(|_| ()).map_err(Fault::Refused),
                },
            };
            self.line = match result {
                Ok(()) if answers > 1 => Line::Listening { code, length, answers: answers - 1, until },
                result => Line::Heard(result),
            };
        }
    }

    fn answered(&mut self, result: Result<(), Fault>) {
        let Stage::Ask(ask) = self.stage else { return };
        self.stage = match result {
            Ok(()) => self.succeeded(ask),
            Err(fault) => self.failed(ask, fault),
        };
    }

    fn failed(&mut self, ask: Ask, fault: Fault) -> Stage {
        match ask {
            Ask::Sync { calls } if fault == Fault::Silent && calls < CALLS => Stage::Rest { calls },
            // An older chip does not know the question.
            Ask::Identify => Stage::Ask(Ask::Magic),
            Ask::Size(chip, work, _) => self.sized(chip, work, None),
            // The number of the block stays, as it is still the same one.
            Ask::Data { file, attempts } if attempts < ATTEMPTS => {
                Stage::Ask(Ask::Data { file, attempts: attempts + 1 })
            }
            _ => Stage::Failed(fault),
        }
    }

    fn succeeded(&mut self, ask: Ask) -> Stage {
        let packet = self.reader.packet();
        let value = packet.get(4..8).and_then(|word| word.try_into().ok()).map_or(0, u32::from_le_bytes);
        let data = packet.get(8..).unwrap_or(&[]);
        match ask {
            Ask::Sync { .. } => Stage::Ask(Ask::Identify),
            Ask::Identify => match security(data).and_then(|security| security.chip) {
                Some(chip) => Self::found(chip),
                None => Stage::Ask(Ask::Magic),
            },
            Ask::Magic => Chip::of_magic(value).map_or(Stage::Ask(Ask::Date), Self::found),
            Ask::Date => Chip::of_date(value).map_or(Stage::Failed(Fault::UnknownChip), Self::found),
            Ask::Fuse(chip, fuses) => Stage::Ask(Ask::OtherFuse(chip, fuses, value)),
            Ask::OtherFuse(chip, _, first) => Stage::Ask(Ask::Attach(chip, chip.pins([first, value]))),
            Ask::Attach(chip, _) => {
                self.chip = Some(chip);
                Stage::Done(Found::Chip(chip))
            }
            Ask::Size(chip, work, look) => match look.after(value) {
                Ok(look) => Stage::Ask(Ask::Size(chip, work, look)),
                Err(size) => self.sized(chip, work, size),
            },
            Ask::Parameters(chip, work, size) => Self::start(chip, work, size),
            Ask::Begin(_, file) => {
                self.digest = Md5::new();
                self.write(file)
            }
            Ask::Data { file, .. } => self.write(File { at: file.at + file.part() as u32, ..file }),
            Ask::Digest(_) => {
                if data.get(..32) == Some(&digits(self.digest.clone().finish())) {
                    Stage::Done(Found::Written { is_checked: true })
                } else {
                    Stage::Failed(Fault::Different)
                }
            }
            Ask::Read(area) => Stage::Show(area),
            Ask::Speed(speed) => Stage::Speed(speed),
            Ask::Address(chip) => Stage::Ask(Ask::OtherAddress(chip, value)),
            Ask::OtherAddress(_, low) => {
                let ([a, b, c, d], [_, _, first, second]) = (low.to_be_bytes(), value.to_be_bytes());
                Stage::Done(Found::Address([first, second, a, b, c, d]))
            }
            Ask::Security => {
                security(data).map_or(Stage::Failed(Fault::Garbled), |security| Stage::Done(Found::Security(security)))
            }
            Ask::Erase(..) | Ask::End { .. } => Stage::Done(Found::Nothing),
        }
    }

    fn found(chip: Chip) -> Stage {
        Stage::Ask(chip.fuses().map_or(Ask::Attach(chip, 0), |fuses| Ask::Fuse(chip, fuses)))
    }

    fn sized(&mut self, chip: Chip, work: Work, size: Option<u32>) -> Stage {
        let size = size.map_or(Size::Assumed, Size::Known);
        self.size = Some(size);
        if work == Work::EraseAll && size == Size::Assumed {
            // So that the next job asks again.
            self.size = None;
            return Stage::Failed(Fault::UnknownFlash);
        }
        Stage::Ask(Ask::Parameters(chip, work, size.bytes()))
    }

    fn start(chip: Chip, work: Work, size: u32) -> Stage {
        let does_fit = |address: u32, length: u32| address.checked_add(length).is_some_and(|end| end <= size);
        match work {
            Work::Write(file) if file.length <= size && does_fit(file.address, file.padded()) => {
                Stage::Ask(Ask::Begin(chip, file))
            }
            Work::Erase(area) if does_fit(area.address, area.length) => Stage::Ask(Ask::Erase(chip, area)),
            Work::EraseAll => Stage::Ask(Ask::Erase(chip, Area { address: 0, length: size, at: 0 })),
            Work::Read(area) if does_fit(area.address, area.length) => Self::read(area),
            Work::Write(_) | Work::Erase(_) | Work::Read(_) => Stage::Failed(Fault::TooLong(size)),
        }
    }

    /// Goes on with what is left of a file.
    fn write(&mut self, file: File) -> Stage {
        self.loaded = 0;
        let can_check = self.chip.is_some_and(Chip::is_able);
        match file.part() {
            0 if file.is_checked && can_check => Stage::Ask(Ask::Digest(file)),
            0 => Stage::Done(Found::Written { is_checked: false }),
            _ => Stage::Load(file),
        }
    }

    const fn read(area: Area) -> Stage {
        if area.at < area.length { Stage::Ask(Ask::Read(area)) } else { Stage::Done(Found::Nothing) }
    }
}

impl Ask {
    /// What to send, and how long to wait for the answer.
    fn command(self, block: &[u8; BLOCK]) -> (Command<'_>, u32) {
        let begin = |chip: Chip, address: u32, length: u32| {
            let erased = chip.erased(address, length);
            let command = Command::Begin {
                address,
                erased,
                blocks: length.div_ceil(BLOCK as u32),
                block: BLOCK as u32,
                has_encryption: chip.has_encryption(),
            };
            (command, long(erased, ERASING))
        };
        let command = match self {
            Self::Sync { .. } => return (Command::Sync, SHORT),
            Self::Identify | Self::Security => return (Command::Security, SHORT),
            Self::Begin(chip, file) => return begin(chip, file.address, file.padded()),
            Self::Erase(chip, area) => return begin(chip, area.address, area.length),
            Self::Digest(file) => {
                let length = file.padded();
                return (Command::Digest { address: file.address, length }, long(length, DIGESTING));
            }
            Self::Magic => Command::ReadRegister(MAGIC),
            Self::Date => Command::ReadRegister(DATE),
            Self::Fuse(_, [first, _]) => Command::ReadRegister(first),
            Self::OtherFuse(_, [_, second], _) => Command::ReadRegister(second),
            // This one has no command for it, and does it by itself when a write starts.
            Self::Attach(Chip::Esp8266, _) => {
                Command::Begin { address: 0, erased: 0, blocks: 0, block: 0, has_encryption: false }
            }
            Self::Attach(_, pins) => Command::Attach(pins),
            Self::Size(chip, _, look) => look.command(chip),
            Self::Parameters(_, _, size) => Command::Parameters(size),
            Self::Data { file, .. } => Command::Data { number: file.at / BLOCK as u32, bytes: block },
            Self::Read(area) => Command::ReadFlash(area.piece().0),
            Self::Speed(speed) => Command::Speed(speed),
            Self::Address(chip) => Command::ReadRegister(chip.address()[0]),
            Self::OtherAddress(chip, _) => Command::ReadRegister(chip.address()[1]),
            Self::End { is_starting } => Command::End { is_staying: !is_starting },
        };
        (command, ANSWER)
    }
}

/// Whether a packet is the answer to a command, and what became of it.
fn answer(packet: &[u8], code: u8, length: Length) -> Option<Result<(), Refusal>> {
    const HEAD: usize = 8;
    if packet.first() != Some(&1) || packet.get(1) != Some(&code) {
        return None;
    }
    let status = |length: usize| packet.get(HEAD + length..)?.first_chunk::<2>().copied();
    let whole = match length {
        Length::Exactly(length) => status(length),
        Length::Either(longer, shorter) => status(longer).or_else(|| status(shorter)),
    };
    match (whole, status(0)) {
        (Some([0, _]), _) => Some(Ok(())),
        (Some([_, code]), _) => Some(Err(Refusal::of(code))),
        // What was asked for is not there when it failed.
        (None, Some([failed, code])) if failed != 0 => Some(Err(Refusal::of(code))),
        (None, _) => None,
    }
}

/// It is followed by the status, so it is told apart by how long it is.
fn security(data: &[u8]) -> Option<Security> {
    let length = if data.len() >= 22 { 20 } else { 12 };
    Security::of(data.get(..length)?)
}

fn digits(digest: [u8; 16]) -> [u8; 32] {
    core::array::from_fn(|at| {
        let byte = digest[at / 2];
        let digit = if at % 2 == 0 { byte >> 4 } else { byte & 0xF };
        if digit < 10 { b'0' + digit } else { b'a' + digit - 10 }
    })
}
