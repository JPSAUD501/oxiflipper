// SPDX-License-Identifier: GPL-3.0-only

//! `totp.conf`, which holds the settings and the accounts. Momentum's app opens what this one wrote, and this one opens
//! what any version of Momentum's wrote.
//!
//! An account can come from any place in the file, so only the one that is on the screen is in memory.

use oxiflipper_design::Line as Name;
use oxiflipper_files::{Data, Decimal, Error, Fault as Wrong, Field, Header, Kind, Line, Part, Place, Reader};
use oxiflipper_kit::{Device, Fault, Files, KeyMark, NoKey, Trouble};
use zeroize::Zeroizing;

use crate::codes::{Algorithm, Digits, Encoding, LONGEST_SECRET, Plain};
use crate::keys::{BLOCK, Slot};
use crate::lock::{Lock, Scheme};
use crate::typing::{Ends, Layout};

pub const FILE: &str = "totp.conf";

pub const FILETYPE: &str = "Flipper TOTP plugin config file";
pub const VERSION: u32 = 14;
const KINDS: &[Kind<()>] = &[Kind { name: FILETYPE, versions: 1..=VERSION, kind: () }];

/// A line that is longer comes in parts.
const ROOM: usize = 512;
/// The first line of each account.
const ACCOUNT: &str = "TokenName";
const SECRET: &str = "TokenSecret";
const SECRET_LENGTH: &str = "TokenSecretLength";
/// What the salt was called at first.
const OLD_SALT: &str = "BaseIV";

/// All that is not about one account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Settings {
    pub scheme: Scheme,
    pub slot: Slot,
    /// Of the key in [`Slot::OWN`], when the secrets are locked with that.
    pub own: Option<KeyMark>,
    pub salt: Option<[u8; BLOCK]>,
    /// None is that the file was never used, so its secrets are still written in plain letters, or there are none.
    pub mark: Option<[u8; BLOCK]>,
    pub has_pin: bool,
    pub zone: Zone,
    pub sound: bool,
    pub vibration: bool,
    pub usb: bool,
    pub bluetooth: bool,
    pub layout: Layout,
    pub profile: u8,
    /// Before the first key, in milliseconds.
    pub delay: u16,
    pub face: u8,
    pub groups: Groups,
}

/// How far the clock of the person is ahead of UTC, in hours.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Zone(pub Decimal);

/// In how many parts a code is shown.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Groups {
    #[default]
    One = 0,
    Two = 2,
    Three = 3,
}

/// What an account counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Counts {
    /// TOTP: a new code every so many seconds.
    Time,
    /// HOTP: a new code each time that the person asks for one.
    Uses,
}

#[derive(Clone)]
pub struct Account {
    pub name: Name,
    pub counts: Counts,
    pub algorithm: Algorithm,
    pub digits: Digits,
    /// How long a code lasts.
    pub seconds: u8,
    pub counter: u64,
    pub ends: Ends,
    pub secret: Secret,
}

/// The secret as the file has it.
#[derive(Clone)]
pub struct Secret {
    bytes: Zeroizing<[u8; LONGEST_SECRET]>,
    /// Of `bytes`. When it is locked it is a number of whole blocks.
    count: usize,
    /// How much of it is the secret. The rest only fills it up.
    length: usize,
    state: State,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Locked,
    /// Somebody wrote it into the file. It is locked before anything else happens.
    Written,
    /// There is none, or it cannot be read. The line stays as it is, so that who wrote it can put it right.
    Wrong,
    /// It is longer than any place gives.
    Long,
}

/// What is in the file, without the accounts.
#[derive(Clone)]
pub struct Book {
    pub settings: Settings,
    pub count: usize,
    /// Where the first account begins.
    first: u32,
    end: u32,
    pub version: u32,
    /// The settings are over the accounts, each is there once, and no secret is written in plain letters.
    pub is_tidy: bool,
}

/// Why the file could not be changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    File(Fault),
    Key(NoKey),
    /// One of the secrets is too long to be locked again.
    LongSecret,
}

impl From<Fault> for Problem {
    fn from(fault: Fault) -> Self {
        Self::File(fault)
    }
}

impl From<Trouble> for Problem {
    fn from(trouble: Trouble) -> Self {
        Self::File(trouble.into())
    }
}

impl From<NoKey> for Problem {
    fn from(none: NoKey) -> Self {
        Self::Key(none)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scheme: Scheme::Third,
            slot: Slot::USUAL,
            own: None,
            salt: None,
            mark: None,
            has_pin: false,
            zone: Zone::default(),
            sound: true,
            vibration: true,
            usb: true,
            bluetooth: false,
            layout: Layout::Qwerty,
            profile: 0,
            delay: 500,
            face: 0,
            groups: Groups::One,
        }
    }
}

impl Zone {
    pub fn from_minutes(minutes: i32) -> Self {
        Self(Decimal(i64::from(minutes) * 1_000_000 / 60))
    }

    pub fn seconds(self) -> i64 {
        self.0.0 * 3600 / 1_000_000
    }

    /// How many codes there were since 1970, at a time by the clock of the person.
    pub fn counter(self, time: u32, seconds: u8) -> u64 {
        (i64::from(time) - self.seconds()).max(0) as u64 / u64::from(seconds.max(1))
    }

    pub fn minutes(self) -> i32 {
        (self.seconds() / 60) as i32
    }
}

impl Groups {
    pub const ALL: [Self; 3] = [Self::One, Self::Two, Self::Three];

    fn new(number: u32) -> Self {
        Self::ALL.into_iter().find(|groups| *groups as u32 == number).unwrap_or_default()
    }
}

/// What the settings are called, in the order in which they are written.
const KEYS: [&str; 14] = [
    "CryptoVersion",
    "CryptoKeySlot",
    "Timezone",
    "NotificationMethod",
    "AutomationMethod",
    "AutomationKbLayout",
    "BadBTProfile",
    "AutomationInitialDelay",
    "Font",
    "UITokenDigitGrouping",
    "Salt",
    "Crypto",
    "PinIsSet",
    // Only in a file that Momentum's app does not open.
    "OwnKey",
];

const NOTE: Line<'_> = Line::Comment("Config file format specification can be found here: https://t.ly/zwQjE");

fn key_at(key: &str) -> Option<usize> {
    KEYS.iter().position(|known| *known == key)
}

impl Settings {
    /// What a file has that does not say it, before version 14.
    fn old() -> Self {
        Self { scheme: Scheme::First, slot: Slot::new(2).unwrap_or(Slot::USUAL), has_pin: true, ..Self::default() }
    }

    /// Without what the secrets need, a value that makes no sense is the usual one, as upstream has it.
    fn read(&mut self, at: usize, field: Field<'_>) -> Result<(), Error> {
        let value = field.value;
        let number = || value.numbers::<u32>().one();
        let small = || number().ok().and_then(|number| u8::try_from(number).ok());
        let usual = Self::default();
        match KEYS[at] {
            "CryptoVersion" => self.scheme = Scheme::new(number()?).ok_or(value.error(Wrong::OutOfRange))?,
            "CryptoKeySlot" => self.slot = Slot::new(number()?).ok_or(value.error(Wrong::OutOfRange))?,
            "Salt" => self.salt = Some(value.bytes().all()?),
            "Crypto" => self.mark = Some(value.bytes().all()?),
            "OwnKey" => self.own = Some(KeyMark(value.bytes().all()?)),
            "PinIsSet" => self.has_pin = value.switches().one().unwrap_or(true),
            "Timezone" => self.zone = Zone(value.decimals().one().ok().flatten().unwrap_or_default()),
            "NotificationMethod" => {
                let method = number().unwrap_or(3);
                (self.sound, self.vibration) = (method & 1 != 0, method & 2 != 0);
            }
            "AutomationMethod" => {
                let method = number().unwrap_or(1);
                (self.usb, self.bluetooth) = (method & 1 != 0, method & 2 != 0);
            }
            "AutomationKbLayout" => self.layout = number().ok().and_then(Layout::new).unwrap_or(usual.layout),
            "BadBTProfile" => self.profile = small().unwrap_or(usual.profile),
            "AutomationInitialDelay" => {
                self.delay = number().ok().and_then(|delay| delay.try_into().ok()).unwrap_or(usual.delay);
            }
            "Font" => self.face = small().unwrap_or(usual.face),
            _ => self.groups = number().map_or(usual.groups, Groups::new),
        }
        Ok(())
    }

    /// None is that there is nothing to say.
    fn line(&self, at: usize) -> Option<Line<'_>> {
        let flags = |low: bool, high: bool| Data::Number(u32::from(low) | u32::from(high) << 1);
        let data = match KEYS[at] {
            "CryptoVersion" => Data::Number(self.scheme as u32),
            "CryptoKeySlot" => Data::Number(self.slot.number().into()),
            "Timezone" => Data::Decimal(Some(self.zone.0)),
            "NotificationMethod" => flags(self.sound, self.vibration),
            "AutomationMethod" => flags(self.usb, self.bluetooth),
            "AutomationKbLayout" => Data::Number(self.layout as u32),
            "BadBTProfile" => Data::Number(self.profile.into()),
            "AutomationInitialDelay" => Data::Number(self.delay.into()),
            "Font" => Data::Number(self.face.into()),
            "UITokenDigitGrouping" => Data::Number(self.groups as u32),
            "Salt" => Data::Bytes(self.salt.as_ref()?),
            "Crypto" => Data::Bytes(self.mark.as_ref()?),
            "OwnKey" => Data::Bytes(&self.own.as_ref()?.0),
            _ => Data::Switch(self.mark.is_some().then_some(self.has_pin)?),
        };
        Some(Line::Field(KEYS[at], data))
    }
}

impl Default for Account {
    fn default() -> Self {
        Self {
            name: Name::default(),
            counts: Counts::Time,
            algorithm: Algorithm::Sha1,
            digits: Digits::Six,
            seconds: 30,
            counter: 0,
            ends: Ends::default(),
            secret: Secret::default(),
        }
    }
}

impl Default for Secret {
    fn default() -> Self {
        Self { bytes: Zeroizing::new([0; LONGEST_SECRET]), count: 0, length: 0, state: State::Wrong }
    }
}

impl Secret {
    pub fn new(plain: &Plain, lock: &Lock, device: &mut dyn Device) -> Result<Self, NoKey> {
        let plain = plain.as_slice();
        let mut new = Self {
            count: plain.len().next_multiple_of(BLOCK).min(LONGEST_SECRET),
            length: plain.len(),
            state: State::Locked,
            ..Self::default()
        };
        new.bytes[..plain.len()].copy_from_slice(plain);
        lock.close(device, &mut new.bytes[..new.count])?;
        Ok(new)
    }

    /// None is that there is none that can be used.
    pub fn open(&self, lock: &Lock, device: &mut dyn Device) -> Result<Option<Plain>, NoKey> {
        let mut bytes = self.bytes.clone();
        match self.state {
            State::Locked => lock.open(device, &mut bytes[..self.count])?,
            State::Written => {}
            State::Wrong | State::Long => return Ok(None),
        }
        Ok(Plain::new(&bytes[..self.length]))
    }

    /// Locks it anew. What fills it up stays, and how long it is too, as upstream does it.
    fn lock_again(&mut self, from: &Lock, to: &Lock, device: &mut dyn Device) -> Result<(), Problem> {
        match self.state {
            State::Locked => from.open(device, &mut self.bytes[..self.count])?,
            State::Written => self.count = self.length.next_multiple_of(BLOCK).min(LONGEST_SECRET),
            State::Wrong => return Ok(()),
            State::Long => return Err(Problem::LongSecret),
        }
        to.close(device, &mut self.bytes[..self.count])?;
        self.state = State::Locked;
        Ok(())
    }

    fn read(&mut self, part: &Part<'_>, field: Field<'_>) {
        let mut words = field.value.words();
        if part.is_first {
            *self = Self { state: State::Locked, ..Self::default() };
            if let (Some(Ok(word)), None) = (words.next(), words.next()) {
                let Some(plain) = Plain::read(word, Encoding::Base32) else { return self.state = State::Wrong };
                let plain = plain.as_slice();
                self.bytes[..plain.len()].copy_from_slice(plain);
                (self.count, self.length, self.state) = (plain.len(), plain.len(), State::Written);
                return;
            }
        }
        for byte in field.value.bytes() {
            match (byte, self.bytes.get_mut(self.count)) {
                (Ok(byte), Some(place)) => (*place, self.count) = (byte, self.count + 1),
                (Ok(_), None) => return self.state = State::Long,
                (Err(_), _) => return self.state = State::Wrong,
            }
        }
        if part.is_last && self.state == State::Locked && (self.count == 0 || !self.count.is_multiple_of(BLOCK)) {
            self.state = State::Wrong;
        }
    }

    /// The line of a secret that cannot be read is not written again. It is the one in the file that stays.
    fn is_kept(&self) -> bool {
        matches!(self.state, State::Wrong | State::Long)
    }
}

/// What the rest of an account is called, in the order in which upstream writes it.
const OF_ACCOUNT: [&str; 6] =
    ["TokenAlgo", "TokenDigits", "TokenDuration", "TokenAutomationFeatures", "TokenType", "TokenCounter"];

impl Account {
    fn read(&mut self, part: &Part<'_>, field: Field<'_>, length: &mut usize) {
        let value = field.value;
        let number = || value.numbers::<u32>().one();
        match field.key {
            SECRET => self.secret.read(part, field),
            _ if !part.is_first => {}
            ACCOUNT => self.name = Name::from_format(format_args!("{}", value.beginning())),
            SECRET_LENGTH => *length = number().unwrap_or(0) as usize,
            // Up to version 4 it was a word.
            "TokenAlgo" => {
                let word = value.words().one().ok();
                let by_number = number().ok().and_then(|number| Algorithm::ALL.get(number as usize).copied());
                self.algorithm = by_number.or(word.and_then(Algorithm::named)).unwrap_or(Algorithm::Sha1);
            }
            "TokenDigits" => self.digits = number().ok().and_then(Digits::new).unwrap_or(Digits::Six),
            "TokenDuration" => {
                let seconds = number().ok().filter(|seconds| *seconds >= 15);
                self.seconds = seconds.and_then(|seconds| seconds.try_into().ok()).unwrap_or(30);
            }
            "TokenAutomationFeatures" => self.ends = Ends::from_number(number().unwrap_or(0)),
            "TokenType" => self.counts = if number() == Ok(1) { Counts::Uses } else { Counts::Time },
            "TokenCounter" => self.counter = value.bytes().all().map_or(0, u64::from_le_bytes),
            _ => {}
        }
    }

    /// What the file has for it, in the order of upstream. None is that there is nothing to say.
    fn line(&self, at: usize) -> Option<Line<'_>> {
        let (is_said, secret) = (!self.secret.is_kept(), &self.secret);
        Some(match at {
            0 => Line::Field(ACCOUNT, Data::Text(self.name.as_str())),
            1 => is_said.then(|| Line::Field(SECRET, Data::Bytes(&secret.bytes[..secret.count])))?,
            2 => is_said.then_some(Line::Field(SECRET_LENGTH, Data::Number(secret.length as u32)))?,
            _ => {
                let key = *OF_ACCOUNT.get(at - 3)?;
                let data = match key {
                    "TokenAlgo" => Data::Number(self.algorithm as u32),
                    "TokenDigits" => Data::Number(self.digits as u32),
                    "TokenDuration" => Data::Number(self.seconds.into()),
                    "TokenAutomationFeatures" => Data::Number(self.ends.number()),
                    "TokenType" => Data::Number(self.counts as u32),
                    _ => Data::EightBytes(self.counter.to_le_bytes()),
                };
                Line::Field(key, data)
            }
        })
    }

    /// What there is to write.
    fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        (0..3 + OF_ACCOUNT.len()).filter_map(|at| self.line(at))
    }

    /// Whether a line of the file is one of those that [`Account::lines`] has.
    fn has(&self, key: &str) -> bool {
        match key {
            SECRET | SECRET_LENGTH => !self.secret.is_kept(),
            _ => key == ACCOUNT || OF_ACCOUNT.contains(&key),
        }
    }
}

/// Goes through the lines from this place on, until `each` says that it is enough. The files are given to it, because
/// it may write while this reads.
fn walk<E: From<Fault>>(
    files: &mut dyn Files,
    from: u32,
    each: &mut dyn FnMut(&mut dyn Files, Part<'_>) -> Result<bool, E>,
) -> Result<(), E> {
    let mut reader = Reader::<ROOM>::at(Place { offset: from, line: 1 });
    let mut at = from;
    loop {
        let mut piece = [0; 256];
        let count = files.read(FILE, at, &mut piece).map_err(Fault::from)?;
        if count == 0 {
            break;
        }
        at += count as u32;
        let mut text = &piece[..count];
        while let Some(part) = reader.next(&mut text) {
            if !each(files, part)? {
                return Ok(());
            }
        }
    }
    reader.finish().map_or(Ok(()), |part| each(files, part).map(|_| ()))
}

impl Book {
    /// None is that there is no file yet.
    pub fn open(files: &mut dyn Files) -> Result<Option<Self>, Fault> {
        let mut header = Header::new(KINDS);
        let mut book = Self { settings: Settings::old(), count: 0, first: 0, end: 0, version: VERSION, is_tidy: true };
        let mut seen = [false; KEYS.len()];
        let mut has_locked = false;
        let mut line = 1;
        let read = walk(files, 0, &mut |_, part| {
            (book.end, line) = (part.end(), part.place.line);
            if header.missing().is_some() {
                if let Some((_, version)) = header.read(&part)? {
                    book.version = version;
                }
                return Ok(true);
            }
            let Some(field) = part.field.filter(|_| part.is_first) else { return Ok(true) };
            match (field.key, key_at(field.key)) {
                (ACCOUNT, _) => {
                    if book.count == 0 {
                        book.first = part.place.offset;
                    }
                    book.count += 1;
                }
                // Upstream looks for each setting from the top, so the first one is the one that counts.
                (_, Some(at)) => {
                    book.is_tidy &= book.count == 0 && !seen[at];
                    if !seen[at] {
                        seen[at] = true;
                        book.settings.read(at, field)?;
                    }
                }
                (OLD_SALT, None) if book.settings.salt.is_none() => {
                    book.is_tidy = false;
                    book.settings.salt = Some(field.value.bytes().all()?);
                }
                (SECRET, None) => match (part.is_last, field.value.words().one()) {
                    (true, Ok(word)) => book.is_tidy &= Plain::read(word, Encoding::Base32).is_none(),
                    _ => has_locked |= field.value.words().next().is_some(),
                },
                _ => {}
            }
            Ok(true)
        });
        match read {
            Err(Fault::Card(Trouble::Gone)) => return Ok(None),
            Err(fault) => return Err(fault),
            Ok(()) => {}
        }
        if let Some(fault) = header.missing() {
            return Err(Error { line, fault }.into());
        }
        if let (VERSION, Some(at)) = (book.version, seen[..2].iter().position(|is_there| !is_there)) {
            return Err(Error { line, fault: Wrong::Missing(KEYS[at]) }.into());
        }
        // Without it the file looks as if it never had a lock, and a new one would spoil every secret.
        if has_locked && book.settings.mark.is_none() {
            return Err(Error { line, fault: Wrong::Missing("Crypto") }.into());
        }
        if book.count == 0 {
            book.first = book.end;
        }
        Ok(Some(book))
    }

    /// Whether the file has to be written anew before it is used: it is from an older version, or somebody wrote in it.
    pub fn is_current(&self) -> bool {
        self.version == VERSION && self.is_tidy && self.settings.scheme == Scheme::Third
    }

    pub fn account(&self, files: &mut dyn Files, index: usize) -> Result<Account, Fault> {
        let from = self.start_of(files, index)?;
        read_account(files, from).map(|(account, _)| account)
    }

    /// Where the first account is.
    pub const fn start(&self) -> u32 {
        self.first
    }

    /// The account here, and where the next one is. So who goes through all of them reads the file once.
    pub fn account_at(&self, files: &mut dyn Files, from: u32) -> Result<(Account, u32), Fault> {
        read_account(files, from)
    }

    /// The one after the last is where the file ends.
    fn start_of(&self, files: &mut dyn Files, index: usize) -> Result<u32, Fault> {
        if index == 0 {
            return Ok(self.first);
        }
        let (mut start, mut count) = (self.end, 0);
        walk(files, self.first, &mut |_, part| {
            if is_account(&part) {
                if count == index {
                    start = part.place.offset;
                    return Ok(false);
                }
                count += 1;
            }
            Ok::<_, Fault>(true)
        })?;
        Ok(start)
    }
}

fn is_account(part: &Part<'_>) -> bool {
    part.is_first && part.field.is_some_and(|field| field.key == ACCOUNT)
}

/// The account that begins here, and where the next one does.
fn read_account(files: &mut dyn Files, from: u32) -> Result<(Account, u32), Fault> {
    let mut account = Account::default();
    let (mut end, mut length) = (from, 0);
    walk(files, from, &mut |_, part| {
        if is_account(&part) && part.place.offset != from {
            return Ok::<_, Fault>(false);
        }
        end = part.end();
        if let Some(field) = part.field {
            account.read(&part, field, &mut length);
        }
        Ok(true)
    })?;
    if account.secret.state == State::Locked {
        account.secret.length = if (1..account.secret.count).contains(&length) { length } else { account.secret.count };
    }
    Ok((account, end))
}

/// One change of the file. It writes another file beside it, a piece in each [`Job::step`], and that one takes its place
/// at the end. So the one from before is whole until the new one is.
pub struct Job {
    plan: [Piece; 4],
    at: usize,
    settings: Settings,
    account: Account,
    /// The lock that the secrets have, and the one that they get.
    locks: Option<(Lock, Lock)>,
    out: Out,
    total: u32,
    done: u32,
}

#[derive(Clone, Copy)]
enum Piece {
    Nothing,
    /// A copy of the file from before, under this name.
    Backup(Backup, u32),
    /// The settings of a new file.
    Fresh,
    /// What is over the accounts, with other settings.
    Head(u32),
    /// As it is.
    Raw(u32, u32),
    New,
    /// What an account has that the new one in its place does not say.
    Rest(u32, u32),
    /// All accounts from here on, each with its secret locked anew.
    Every(u32, u32),
}

/// The name of a copy, by the day and a number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Backup {
    date: [u16; 3],
    number: u16,
}

const PART: &str = ".oxiflip-totp.part";
const _: () = assert!(oxiflipper_kit::is_draft(PART));

impl Backup {
    /// The first name of that day that is free.
    pub fn new(files: &mut dyn Files, date: [u16; 3]) -> Result<Self, Trouble> {
        for number in 1..=9999 {
            let backup = Self { date, number };
            match files.size(backup.name().as_str()) {
                Ok(_) => {}
                Err(Trouble::Gone) => return Ok(backup),
                Err(trouble) => return Err(trouble),
            }
        }
        Err(Trouble::Taken)
    }

    pub fn name(self) -> Name {
        let [year, month, day] = self.date.map(u32::from);
        let number = u32::from(self.number);
        Name::from_format(format_args!("backups/{FILE}.{year:4}{month:02}{day:02}-{number}"))
    }
}

/// What waits to be written.
struct Out {
    bytes: [u8; ROOM],
    length: usize,
    /// The last line has no end yet.
    is_open: bool,
}

impl Out {
    fn put(&mut self, files: &mut dyn Files, mut bytes: &[u8]) -> Result<(), Trouble> {
        if let Some(last) = bytes.last() {
            self.is_open = *last != b'\n';
        }
        while !bytes.is_empty() {
            if self.length == ROOM {
                self.flush(files)?;
            }
            let (now, later) = bytes.split_at(bytes.len().min(ROOM - self.length));
            self.bytes[self.length..][..now.len()].copy_from_slice(now);
            self.length += now.len();
            bytes = later;
        }
        Ok(())
    }

    fn lines(&mut self, files: &mut dyn Files, lines: &mut dyn Iterator<Item = Line<'_>>) -> Result<(), Trouble> {
        self.end_line(files)?;
        let mut writer = oxiflipper_files::Writer::new(lines);
        loop {
            let mut piece = [0; 64];
            match writer.fill(&mut piece) {
                0 => return Ok(()),
                count => self.put(files, &piece[..count])?,
            }
        }
    }

    fn end_line(&mut self, files: &mut dyn Files) -> Result<(), Trouble> {
        if self.is_open { self.put(files, b"\n") } else { Ok(()) }
    }

    fn flush(&mut self, files: &mut dyn Files) -> Result<(), Trouble> {
        if self.length > 0 {
            files.add(PART, &self.bytes[..self.length])?;
            self.length = 0;
        }
        Ok(())
    }
}

/// What a [`Job`] writes, one piece after the other.
pub struct Plan([Piece; 4]);

/// What is new in the file.
pub enum New<'a> {
    Nothing,
    Account(&'a Account),
    Settings(&'a Settings),
    /// Every secret, and the lock that it had and the one that it gets.
    Locks(&'a Settings, &'a Lock, &'a Lock),
}

impl Plan {
    /// The first file of a person.
    pub const FIRST: Self = Self([Piece::Fresh, Piece::Nothing, Piece::Nothing, Piece::Nothing]);

    pub fn set(book: &Book) -> Self {
        Self([Piece::Head(book.first), Piece::Raw(book.first, book.end), Piece::Nothing, Piece::Nothing])
    }

    /// Locks every secret anew, and makes the file one of this version.
    pub fn lock(book: &Book, backup: Option<Backup>) -> Self {
        let backup = backup.map_or(Piece::Nothing, |backup| Piece::Backup(backup, book.end));
        Self([backup, Piece::Head(book.first), Piece::Every(book.first, book.end), Piece::Nothing])
    }

    pub fn add(book: &Book) -> Self {
        Self([Piece::Raw(0, book.end), Piece::New, Piece::Nothing, Piece::Nothing])
    }

    pub fn replace(files: &mut dyn Files, book: &Book, index: usize) -> Result<Self, Fault> {
        let [from, to] = [book.start_of(files, index)?, book.start_of(files, index + 1)?];
        Ok(Self([Piece::Raw(0, from), Piece::New, Piece::Rest(from, to), Piece::Raw(to, book.end)]))
    }

    pub fn delete(files: &mut dyn Files, book: &Book, index: usize) -> Result<Self, Fault> {
        let [from, to] = [book.start_of(files, index)?, book.start_of(files, index + 1)?];
        Ok(Self([Piece::Raw(0, from), Piece::Raw(to, book.end), Piece::Nothing, Piece::Nothing]))
    }

    pub fn shift(files: &mut dyn Files, book: &Book, from: usize, to: usize) -> Result<Self, Fault> {
        let [start, end] = [book.start_of(files, from)?, book.start_of(files, from + 1)?];
        // What it goes past, on one side or the other.
        Ok(Self(if to < from {
            let place = book.start_of(files, to)?;
            [Piece::Raw(0, place), Piece::Raw(start, end), Piece::Raw(place, start), Piece::Raw(end, book.end)]
        } else {
            let place = book.start_of(files, to + 1)?;
            [Piece::Raw(0, start), Piece::Raw(end, place), Piece::Raw(start, end), Piece::Raw(place, book.end)]
        }))
    }
}

impl Job {
    /// `settings` are those of the file from before.
    pub fn new(Plan(plan): Plan, new: &New<'_>, settings: &Settings) -> Self {
        let total = plan.iter().map(|piece| piece.size()).sum();
        let settings = if let New::Settings(new) | New::Locks(new, ..) = new { new } else { settings };
        Self {
            plan,
            at: 0,
            settings: settings.clone(),
            account: if let New::Account(new) = new { (*new).clone() } else { Account::default() },
            locks: if let New::Locks(_, from, to) = new { Some(((*from).clone(), (*to).clone())) } else { None },
            out: Out { bytes: [0; ROOM], length: 0, is_open: false },
            total,
            done: 0,
        }
    }

    /// The copy that was made, once it is whole.
    pub fn backup(&self) -> Option<Backup> {
        match self.plan[0] {
            Piece::Backup(backup, _) if self.at > 0 => Some(backup),
            _ => None,
        }
    }

    /// From 0 to 100.
    pub fn percent(&self) -> u8 {
        (self.done.saturating_mul(100) / self.total.max(1)).min(100) as u8
    }

    /// Does the next piece, and says whether that was the last. From then on the file is the new one.
    pub fn step(&mut self, files: &mut dyn Files, device: &mut dyn Device) -> Result<bool, Problem> {
        if self.done == 0 && self.at == 0 && !matches!(self.plan[0], Piece::Backup(..)) {
            forget(files, PART)?;
        }
        let Some(piece) = self.plan.get(self.at).copied() else {
            self.out.flush(files)?;
            files.replace(PART, FILE)?;
            return Ok(true);
        };
        let left = match piece {
            Piece::Nothing => None,
            Piece::Backup(backup, end) => {
                let copy = copy(files, self.done, end, &mut |files, bytes| files.add(backup.name().as_str(), bytes));
                let count = copy?;
                self.done += count;
                if count == 0 {
                    forget(files, PART)?;
                }
                (count > 0).then_some(piece)
            }
            Piece::Fresh => {
                self.fresh(files)?;
                None
            }
            Piece::Head(end) => {
                self.head(files, end)?;
                self.done += end;
                None
            }
            Piece::Raw(from, to) if from < to => {
                let out = &mut self.out;
                let count = copy(files, from, to, &mut |files, bytes| out.put(files, bytes))?;
                self.done += count;
                (count > 0).then_some(Piece::Raw(from + count, to))
            }
            Piece::Raw(..) => {
                self.out.end_line(files)?;
                None
            }
            Piece::New => {
                self.out.lines(files, &mut self.account.lines())?;
                None
            }
            Piece::Rest(from, to) => {
                self.rest(files, from, to)?;
                self.done += to - from;
                None
            }
            Piece::Every(from, to) if from < to => {
                let end;
                (self.account, end) = read_account(files, from)?;
                if let Some((old, new)) = &self.locks {
                    self.account.secret.lock_again(old, new, device)?;
                }
                self.out.lines(files, &mut self.account.lines())?;
                self.rest(files, from, end)?;
                self.done += end - from;
                Some(Piece::Every(end, to))
            }
            Piece::Every(..) => None,
        };
        match left {
            Some(piece) => self.plan[self.at] = piece,
            None => self.at += 1,
        }
        Ok(false)
    }

    /// Leaves the file as it was.
    pub fn cancel(&self, files: &mut dyn Files) {
        // Nothing is lost when these stay behind: the next change begins with a new one.
        let _ = files.delete(PART);
        if let (Piece::Backup(backup, _), 0) = (self.plan[0], self.at) {
            let _ = files.delete(backup.name().as_str());
        }
    }

    fn fresh(&mut self, files: &mut dyn Files) -> Result<(), Trouble> {
        self.out.lines(files, &mut oxiflipper_files::header(FILETYPE, VERSION).into_iter())?;
        // The note is where upstream has it.
        self.out.lines(files, &mut (0..2).filter_map(|at| self.settings.line(at)))?;
        self.out.lines(files, &mut [NOTE].into_iter())?;
        self.out.lines(files, &mut (2..KEYS.len()).filter_map(|at| self.settings.line(at)))
    }

    fn head(&mut self, files: &mut dyn Files, end: u32) -> Result<(), Problem> {
        let mut written = [false; KEYS.len()];
        let (out, settings) = (&mut self.out, &self.settings);
        if end > 0 {
            walk(files, 0, &mut |files, part| {
                if part.place.offset >= end {
                    return Ok::<_, Problem>(false);
                }
                match part.field.map(|field| (field.key, key_at(field.key))) {
                    Some((_, Some(at))) => {
                        if !written[at] {
                            written[at] = true;
                            out.lines(files, &mut settings.line(at).into_iter())?;
                        }
                    }
                    Some((OLD_SALT, _)) => {}
                    Some(("Version", _)) => {
                        let version = Line::Field("Version", Data::Number(VERSION));
                        out.lines(files, &mut [version].into_iter())?;
                    }
                    _ => out.put(files, part.raw)?,
                }
                Ok(true)
            })?;
        }
        let mut missing = (0..KEYS.len()).filter(|at| !written[*at]).filter_map(|at| settings.line(at));
        Ok(out.lines(files, &mut missing)?)
    }

    fn rest(&mut self, files: &mut dyn Files, from: u32, to: u32) -> Result<(), Problem> {
        let (out, account) = (&mut self.out, &self.account);
        walk(files, from, &mut |files, part| {
            if part.place.offset >= to {
                return Ok::<_, Problem>(false);
            }
            let is_said = |key| account.has(key) || key_at(key).is_some() || key == OLD_SALT;
            if !part.field.is_some_and(|field| is_said(field.key)) {
                out.put(files, part.raw)?;
            }
            Ok(true)
        })?;
        Ok(out.end_line(files)?)
    }
}

impl Piece {
    fn size(self) -> u32 {
        match self {
            Self::Nothing | Self::Fresh | Self::New => 0,
            Self::Backup(_, end) | Self::Head(end) => end,
            Self::Raw(from, to) | Self::Rest(from, to) | Self::Every(from, to) => to - from,
        }
    }
}

/// Where a piece of the file goes.
type Into<'a> = dyn FnMut(&mut dyn Files, &[u8]) -> Result<(), Trouble> + 'a;

/// Gives as much of the file as goes at once, and says how much that was.
fn copy(files: &mut dyn Files, from: u32, to: u32, into: &mut Into<'_>) -> Result<u32, Trouble> {
    let mut piece = [0; ROOM];
    let wanted = piece.len().min(to.saturating_sub(from) as usize);
    if wanted == 0 {
        return Ok(0);
    }
    let count = files.read(FILE, from, &mut piece[..wanted])?;
    into(files, &piece[..count])?;
    Ok(count as u32)
}

fn forget(files: &mut dyn Files, name: &str) -> Result<(), Trouble> {
    match files.delete(name) {
        Ok(()) | Err(Trouble::Gone) => Ok(()),
        Err(trouble) => Err(trouble),
    }
}
