// SPDX-License-Identifier: GPL-3.0-only

//! What the bytes of a card mean. Nothing here is kept: each of these looks into the [`Memory`].

use oxiflipper_nfc::Bytes;
use oxiflipper_stays::Stays;

use crate::memory::{Command, Entries, Kind, Memory, Reason};

/// What the card says about the chip in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Version<'a>(pub(crate) &'a [u8; Version::SIZE]);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Generation {
    /// The first of all, the MF3ICD40. It has no number.
    First,
    Ev1,
    Ev2,
    Ev2Xl,
    Ev3,
    Duox,
}

/// How much the card can hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Storage {
    pub bytes: u32,
    /// It is more than that, and less than twice as much.
    pub is_more: bool,
}

/// When the chip was made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Made {
    pub year: u16,
    pub week: u8,
}

/// What an application, or the card itself, says about its keys.
#[derive(Clone, Copy, Debug)]
pub struct Keys<'a>(Entries<'a>);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeySettings(pub(crate) [u8; 2]);

/// Which key changes the others.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Changes {
    Key(u8),
    /// Each key changes itself.
    Itself,
    /// They stay as they are.
    Nothing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cipher {
    /// DES, or 3DES with two keys.
    Des,
    TripleDes,
    Aes,
}

#[derive(Clone, Copy, Debug)]
pub struct Application<'a> {
    /// In the order in which the card sends it, which is how Momentum shows it. As a number, the last byte is the first.
    pub id: [u8; 3],
    entries: Option<Entries<'a>>,
}

/// A file with its settings.
#[derive(Clone, Copy, Debug)]
pub struct File<'a> {
    pub(crate) bytes: &'a [u8],
    after: Entries<'a>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Standard {
        size: u32,
    },
    /// Like the standard one, but what is written only counts once the whole transaction does.
    Backup {
        size: u32,
    },
    Value(Limits),
    /// Records until it is full.
    Linear(Records),
    /// Records where a new one takes the place of the oldest.
    Cyclic(Records),
    /// What the card signs a transaction with.
    TransactionMac {
        option: u8,
        version: u8,
        limit: u32,
    },
    Unknown(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    pub low: i32,
    pub high: i32,
    /// How much can be put back with fewer rights, where the card allows it.
    pub credit: i32,
    pub has_credit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Records {
    pub size: u32,
    pub most: u32,
    pub count: u32,
}

/// How the data of a file goes through the air to whoever has the key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sharing {
    Plain,
    Signed,
    Enciphered,
}

/// Who can do what with a file. There can be several of these, and one is enough.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rights {
    pub read: Who,
    pub write: Who,
    pub read_and_write: Who,
    pub change: Who,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Key(u8),
    Anyone,
    Nobody,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Contents<'a> {
    /// All of it. Records come with the oldest one first.
    All(&'a [u8]),
    /// The beginning, when the card left before the end.
    Beginning(&'a [u8]),
    NeedsKey,
    Missing(Reason),
}

impl<'a> Version<'a> {
    pub(crate) const SIZE: usize = 28;

    fn major(&self) -> u8 {
        self.0[3]
    }

    /// None is one that is not known here.
    pub fn generation(&self) -> Option<Generation> {
        // The numbers are those of NXP's AN10833.
        Some(match self.major() {
            0x00 => Generation::First,
            0x01 => Generation::Ev1,
            0x12 => Generation::Ev2,
            0x22 => Generation::Ev2Xl,
            0x33 => Generation::Ev3,
            0xA0 => Generation::Duox,
            _ => return None,
        })
    }

    /// The first generation can say nothing about it, and always has 4 KB.
    pub fn storage(&self) -> Option<Storage> {
        match self.0[5] {
            0xFF if self.major() == 0 => Some(Storage { bytes: 4096, is_more: false }),
            code @ 0x10..0x40 => Some(Storage { bytes: 1 << (code >> 1), is_more: code & 1 != 0 }),
            _ => None,
        }
    }

    /// The number of the card, even when it answers to a random one. Zeros are what it says in that case.
    pub fn uid(&self) -> &'a [u8] {
        &self.0[14..21]
    }

    /// The editions of the chip and of its program, each with the part after the point.
    pub fn editions(&self) -> [(u8, u8); 2] {
        [(self.0[3], self.0[4]), (self.0[10], self.0[11])]
    }

    pub fn batch(&self) -> &'a [u8] {
        &self.0[21..26]
    }

    pub fn made(&self) -> Option<Made> {
        let decimal = |byte: u8| (byte >> 4 < 10 && byte & 0x0F < 10).then_some((byte >> 4) * 10 + (byte & 0x0F));
        let week = decimal(self.0[26]).filter(|week| (1..=53).contains(week))?;
        Some(Made { year: 2000 + u16::from(decimal(self.0[27])?), week })
    }
}

impl<'a> Keys<'a> {
    /// None is when only a key opens them, or they were not read.
    pub fn settings(&self) -> Option<KeySettings> {
        self.0.find_kind(Kind::KeySettings).and_then(|bytes| bytes.try_into().ok()).map(KeySettings)
    }

    /// The version of each key, from number 0 on. Whoever made the card says what it means.
    pub fn versions(&self) -> &'a [u8] {
        self.0.find_kind(Kind::KeyVersions).unwrap_or_default()
    }
}

impl KeySettings {
    pub fn can_change_main_key(self) -> bool {
        self.0[0] & 0x01 != 0
    }

    /// Whether anyone can see what there is.
    pub fn is_list_open(self) -> bool {
        self.0[0] & 0x02 != 0
    }

    /// Whether anyone can make something new.
    pub fn is_making_open(self) -> bool {
        self.0[0] & 0x04 != 0
    }

    pub fn can_change_settings(self) -> bool {
        self.0[0] & 0x08 != 0
    }

    pub fn changes(self) -> Changes {
        match self.0[0] >> 4 {
            0x0E => Changes::Itself,
            0x0F => Changes::Nothing,
            key => Changes::Key(key),
        }
    }

    /// How many keys there can be.
    pub fn count(self) -> u8 {
        self.0[1] & 0x0F
    }

    pub fn cipher(self) -> Option<Cipher> {
        match self.0[1] >> 6 {
            0 => Some(Cipher::Des),
            1 => Some(Cipher::TripleDes),
            2 => Some(Cipher::Aes),
            _ => None,
        }
    }
}

impl Memory<'_> {
    pub fn version(&self) -> Option<Version<'_>> {
        self.entries().find_kind(Kind::Version)?.try_into().ok().map(Version)
    }

    /// In bytes. The first generation does not know it.
    pub fn free(&self) -> Option<u32> {
        self.entries().find_kind(Kind::FreeMemory).map(number)
    }

    /// Those of the card itself.
    pub fn keys(&self) -> Keys<'_> {
        Keys(self.entries().until(Kind::Application))
    }

    /// Whether only a key opens the list of applications. Without the list, there is no telling how many there are.
    pub fn is_list_locked(&self) -> bool {
        is_locked(self.entries().until(Kind::Application), Command::Applications)
    }

    /// Every application that the card has, also those of which nothing was read.
    pub fn applications(&self) -> impl Iterator<Item = Application<'_>> {
        let ids = self.entries().find_kind(Kind::ApplicationIds).unwrap_or_default();
        // They come in the order of the list, so those that were read are the first ones.
        let mut rest = self.entries();
        ids.as_chunks().0.iter().map(move |id| {
            let entries = rest.any(|(kind, _)| kind == Kind::Application).then(|| rest.until(Kind::Application));
            Application { id: *id, entries }
        })
    }

    pub fn application(&self, id: [u8; 3]) -> Option<Application<'_>> {
        self.applications().find(|application| application.id == id)
    }

    /// Whether everything is here that the card gives without a key.
    pub fn is_whole(&self) -> bool {
        let is_there = |file: File<'_>| matches!(file.contents(), Contents::All(_) | Contents::NeedsKey);
        self.first_missing().is_none()
            && self.gaps().all(|gap| gap.reason.is_locked())
            && self.applications().all(|application| application.files().all(is_there))
    }

    /// The first thing that a file always has, and that is neither here nor among the [gaps](Self::gaps). The data of a
    /// file is not one of them.
    pub(crate) fn first_missing(&self) -> Option<Command> {
        let card = self.entries().until(Kind::Application);
        if !has(card, Kind::Version, Command::Version) {
            return Some(Command::Version);
        }
        let missing = missing_keys(card, 1);
        let missing =
            missing.or((!has(card, Kind::ApplicationIds, Command::Applications)).then_some(Command::Applications));
        missing.or_else(|| self.applications().find_map(|application| application.first_missing()))
    }

    /// Those of what is being read now.
    pub(crate) fn now_keys(&self) -> Keys<'_> {
        Keys(self.now())
    }

    /// Those of the application that is being read now.
    pub(crate) fn files(&self) -> impl Iterator<Item = File<'_>> {
        files(self.now())
    }

    pub(crate) fn are_settings_locked(&self) -> bool {
        is_locked(self.now(), Command::KeySettings)
    }
}

/// What is not known of the keys, when nobody said that it is missing. A card that does not say how many there are has
/// `least`.
fn missing_keys(entries: Entries<'_>, least: u8) -> Option<Command> {
    if !has(entries, Kind::KeySettings, Command::KeySettings) {
        return Some(Command::KeySettings);
    }
    let keys = Keys(entries);
    let count = keys.settings().map_or(least, |settings| settings.count());
    let is_missing = keys.versions().len() < count.into() && gap(entries, Command::KeyVersion, None).is_none();
    is_missing.then_some(Command::KeyVersion)
}

fn gap(mut entries: Entries<'_>, command: Command, file: Option<u8>) -> Option<Reason> {
    entries.find_map(|(kind, bytes)| match bytes {
        [found, reason, of @ ..] if kind == Kind::Gap && *found == command as u8 && of.first().copied() == file => {
            Some(Reason::of(*reason))
        }
        _ => None,
    })
}

fn is_locked(entries: Entries<'_>, command: Command) -> bool {
    gap(entries, command, None).is_some_and(Reason::is_locked)
}

fn has(entries: Entries<'_>, kind: Kind, command: Command) -> bool {
    entries.find_kind(kind).is_some() || gap(entries, command, None).is_some()
}

impl<'a> Application<'a> {
    /// Whether the reading came this far.
    pub fn was_read(&self) -> bool {
        self.entries.is_some()
    }

    fn entries(&self) -> Entries<'a> {
        self.entries.unwrap_or(Entries(&[]))
    }

    pub fn keys(&self) -> Keys<'a> {
        Keys(self.entries())
    }

    /// Whether only a key tells which files there are.
    pub fn is_locked(&self) -> bool {
        [Command::Open, Command::KeySettings, Command::Files]
            .into_iter()
            .any(|command| is_locked(self.entries(), command))
    }

    /// The files whose settings the card gave.
    pub(crate) fn has_empty_list(&self) -> bool {
        self.entries().find_kind(Kind::FileIds).is_some_and(<[u8]>::is_empty)
    }

    pub fn files(&self) -> impl Iterator<Item = File<'a>> {
        files(self.entries())
    }

    pub fn file(&self, id: u8) -> Option<File<'a>> {
        self.files().find(|file| file.id() == id)
    }

    fn first_missing(&self) -> Option<Command> {
        let entries = self.entries();
        if gap(entries, Command::Open, None).is_some() {
            return None;
        }
        if let Some(missing) = missing_keys(entries, 0) {
            return Some(missing);
        }
        // Whoever cannot see the settings cannot see the rest, which is not asked for then.
        if gap(entries, Command::KeySettings, None).is_some() {
            return None;
        }
        if !has(entries, Kind::FileIds, Command::Files) {
            return Some(Command::Files);
        }
        let ids = entries.find_kind(Kind::FileIds).unwrap_or_default();
        let is_missing = |id: &u8| self.file(*id).is_none() && gap(entries, Command::FileSettings, Some(*id)).is_none();
        ids.iter().any(is_missing).then_some(Command::FileSettings)
    }
}

fn files<'a>(mut rest: Entries<'a>) -> impl Iterator<Item = File<'a>> {
    core::iter::from_fn(move || {
        let (_, bytes) = rest.find(|(kind, _)| *kind == Kind::File)?;
        Some(File::new(bytes, rest))
    })
}

impl<'a> File<'a> {
    pub(crate) fn new(bytes: &'a [u8], after: Entries<'a>) -> Self {
        Self { bytes, after }
    }

    pub(crate) fn last(entries: Entries<'a>) -> Option<Self> {
        files(entries).last()
    }

    /// How many bytes of data it has, or 0 when there is no telling. A card cannot have as many as do not fit a number.
    pub fn size(&self) -> u32 {
        match self.kind() {
            FileKind::Standard { size } | FileKind::Backup { size } => size,
            FileKind::Value(_) => 4,
            FileKind::Linear(records) | FileKind::Cyclic(records) => records.size.saturating_mul(records.count),
            // A counter of 4 bytes and a signature of 8.
            FileKind::TransactionMac { .. } => 12,
            FileKind::Unknown(_) => 0,
        }
    }

    pub fn id(&self) -> u8 {
        self.bytes[0]
    }

    pub fn kind(&self) -> FileKind {
        read_kind(self.bytes[1], self.after_rights())
    }

    /// None is a way that is not known here.
    pub fn sharing(&self) -> Option<Sharing> {
        match self.bytes[2] {
            0 | 2 => Some(Sharing::Plain),
            1 => Some(Sharing::Signed),
            3 => Some(Sharing::Enciphered),
            _ => None,
        }
    }

    pub(crate) fn right_bytes(&self) -> &'a [u8] {
        &self.bytes[4..][..usize::from(self.bytes[3])]
    }

    fn after_rights(&self) -> &'a [u8] {
        &self.bytes[4 + usize::from(self.bytes[3])..]
    }

    pub fn rights(&self) -> impl Iterator<Item = Rights> {
        self.right_bytes().as_chunks().0.iter().map(|[low, high]| Rights {
            read: Who::of(high >> 4),
            write: Who::of(high & 0x0F),
            read_and_write: Who::of(low >> 4),
            change: Who::of(low & 0x0F),
        })
    }

    /// Whether the card gives the data to whoever asks.
    pub fn can_anyone_read(&self) -> bool {
        let is_value_open = self.bytes[1] == VALUE && self.after_rights().last().is_some_and(|open| open & 0x02 != 0);
        is_value_open || self.rights().any(|rights| rights.read == Who::Anyone || rights.read_and_write == Who::Anyone)
    }

    /// What the reader asks to have the data.
    pub(crate) fn command(&self) -> Command {
        match self.kind() {
            FileKind::Value(_) => Command::Value,
            FileKind::Linear(_) | FileKind::Cyclic(_) => Command::Records,
            _ => Command::Data,
        }
    }

    fn own(&self) -> Entries<'a> {
        self.after.until(Kind::File)
    }

    pub(crate) fn data(&self) -> Option<&'a [u8]> {
        self.own().find_kind(Kind::Data)
    }

    fn gap(&self) -> Option<Reason> {
        gap(self.own(), self.command(), Some(self.id()))
    }

    pub fn contents(&self) -> Contents<'a> {
        // An empty one is where the reading only just began.
        let data = self.data().filter(|data| !data.is_empty());
        match (data, self.gap()) {
            (Some(data), None) if data.len() >= self.size() as usize => Contents::All(data),
            (Some(data), _) => Contents::Beginning(data),
            (None, Some(reason)) if !reason.is_locked() => Contents::Missing(reason),
            (None, Some(_)) => Contents::NeedsKey,
            (None, None) if !self.can_anyone_read() => Contents::NeedsKey,
            (None, None) if self.size() == 0 => Contents::All(&[]),
            (None, None) => Contents::Missing(Reason::Lost),
        }
    }

    pub(crate) fn is_cut(&self) -> bool {
        self.gap().is_some()
    }

    /// The records, the oldest one first. A file of another kind has none.
    pub fn records(&self) -> impl Iterator<Item = &'a [u8]> {
        let size = match self.kind() {
            FileKind::Linear(records) | FileKind::Cyclic(records) => records.size as usize,
            _ => 0,
        };
        let data = if size == 0 { &[] } else { self.data().unwrap_or_default() };
        data.chunks_exact(size.max(1))
    }

    /// What a value file has.
    pub fn value(&self) -> Option<i32> {
        match self.kind() {
            FileKind::Value(_) => self.data()?.try_into().ok().map(i32::from_le_bytes),
            _ => None,
        }
    }
}

impl Who {
    fn of(code: u8) -> Self {
        match code {
            0x0E => Self::Anyone,
            0x0F => Self::Nobody,
            key => Self::Key(key),
        }
    }
}

const VALUE: u8 = 2;

/// The most bytes of rights that a file can have, from a card or from a saved one: 16 sets. Momentum has room for 14.
pub(crate) const MOST_RIGHTS: usize = 32;

/// The settings of a file as they are kept: number, kind, sharing, how many bytes of rights and those, and then what each
/// kind has, with numbers of four bytes.
pub(crate) type Settings = Bytes<64>;

/// Turns the numbers of a card into those that are kept. None is an answer that says less than it has to,
/// or has more rights than there can be.
pub(crate) fn settings(id: u8, answer: &[u8]) -> Option<Settings> {
    let ([kind, sharing, rights @ ..], mut rest) = answer.split_first_chunk::<4>()?;
    let mut fields = Bytes::<16>::new();
    let mut take = |count: usize| {
        let (bytes, after) = rest.split_at_checked(count)?;
        rest = after;
        Some(bytes)
    };
    // How long the numbers of each kind are.
    let lengths: &[usize] = match kind {
        0 | 1 => &[3],
        2 => &[4, 4, 4],
        3 | 4 => &[3, 3, 3],
        _ => &[],
    };
    for length in lengths {
        fields.extend(take(*length)?);
        (*length..4).for_each(|_| fields.push(0));
    }
    match kind {
        2 => fields.extend(take(1)?),
        5 => {
            let key = take(2)?;
            fields.extend(key);
            // AES counts in four bytes, and LRP in two. Momentum takes the first byte as the highest one.
            let length = if key[0] & 0x02 != 0 { 4 } else { 2 };
            let limit = if sharing & 0x20 != 0 { take(length)? } else { &[] };
            limit.iter().rev().for_each(|byte| fields.push(*byte));
            (limit.len()..4).for_each(|_| fields.push(0));
        }
        _ => {}
    }
    let has_more = *kind <= 5 && sharing & 0x80 != 0;
    let count = if has_more { take(1)?[0] } else { 0 };
    let more = take(2 * usize::from(count))?;
    if rights.len() + more.len() > MOST_RIGHTS {
        return None;
    }
    let mut kept = Settings::new();
    kept.extend(&[id, *kind, sharing & 0x03, (2 + more.len()) as u8]);
    kept.extend(rights);
    kept.extend(more);
    kept.extend(&fields);
    (!kept.is_cut()).then_some(kept)
}

fn number(bytes: &[u8]) -> u32 {
    bytes.first_chunk().map_or(0, |bytes| u32::from_le_bytes(*bytes))
}

fn read_kind(kind: u8, fields: &[u8]) -> FileKind {
    let at = |index: usize| number(fields.get(4 * index..).unwrap_or_default());
    let records = Records { size: at(0), most: at(1), count: at(2) };
    match kind {
        0 => FileKind::Standard { size: at(0) },
        1 => FileKind::Backup { size: at(0) },
        VALUE => FileKind::Value(Limits {
            low: at(0) as i32,
            high: at(1) as i32,
            credit: at(2) as i32,
            has_credit: fields.last().is_some_and(|open| open & 0x01 != 0),
        }),
        3 => FileKind::Linear(records),
        4 => FileKind::Cyclic(records),
        5 => FileKind::TransactionMac { option: fields[0], version: fields[1], limit: number(&fields[2..]) },
        kind => FileKind::Unknown(kind),
    }
}
