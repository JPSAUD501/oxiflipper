// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// The kind of an entry and how long it is, in front of its bytes.
const HEAD: usize = 3;
/// What the longest gap needs. It is only used to say that there was no more room, which has to be said.
const LAST_WORDS: usize = HEAD + 3;

/// Everything that is known of a card, in bytes that somebody else has.
///
/// Entries come one after the other and nothing in the middle changes, so what was read stays good when the card leaves.
/// Entries after an application are of that application, and those after a file are of that file.
pub struct Memory<'m> {
    bytes: &'m mut [u8],
    /// Where what is sure ends.
    used: usize,
    /// Where the bytes end that came with an answer that is not over yet.
    end: usize,
    /// Where the last entry starts.
    last: usize,
    is_full: bool,
    /// Whether the last words were said.
    is_closed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Kind {
    Version,
    FreeMemory,
    /// The two bytes of the card.
    KeySettings,
    /// One byte for each key, from 0 on.
    KeyVersions,
    /// Three bytes for each.
    ApplicationIds,
    /// Its three bytes. What comes next is of this application.
    Application,
    FileIds,
    /// The number of the file and its settings, as [`File`](crate::File) reads them.
    File,
    Data,
    /// The command that was not answered, the status, and the number of the file when it was about one.
    Gap,
}

impl Kind {
    const ALL: [Self; 10] = [
        Self::Version,
        Self::FreeMemory,
        Self::KeySettings,
        Self::KeyVersions,
        Self::ApplicationIds,
        Self::Application,
        Self::FileIds,
        Self::File,
        Self::Data,
        Self::Gap,
    ];
}

/// What a reader can ask, by the byte that asks it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Command {
    Version = 0x60,
    FreeMemory = 0x6E,
    KeySettings = 0x45,
    KeyVersion = 0x64,
    Applications = 0x6A,
    Open = 0x5A,
    Files = 0x6F,
    FileSettings = 0xF5,
    Data = 0xBD,
    Value = 0x6C,
    Records = 0xBB,
}

impl Command {
    const ALL: [Self; 11] = [
        Self::Version,
        Self::FreeMemory,
        Self::KeySettings,
        Self::KeyVersion,
        Self::Applications,
        Self::Open,
        Self::Files,
        Self::FileSettings,
        Self::Data,
        Self::Value,
        Self::Records,
    ];

    pub(crate) fn of(byte: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|command| *command as u8 == byte)
    }
}

/// The first byte of an answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Status(pub u8);

impl Status {
    pub const DONE: Self = Self(0x00);
    pub const MORE: Self = Self(0xAF);
    /// Only for whoever has shown a key.
    pub const NEEDS_KEY: Self = Self(0xAE);
    /// Not with these rights.
    pub const NOT_ALLOWED: Self = Self(0x9D);
    pub const NO_SUCH_COMMAND: Self = Self(0x1C);
}

/// Something that the card has and that is not here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gap {
    /// Of which application. None is of the card itself.
    pub application: Option<[u8; 3]>,
    pub file: Option<u8>,
    pub command: Command,
    pub reason: Reason,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    Refused(Status),
    /// The card left, or could not be understood.
    Lost,
    /// There was no more room for it here.
    NoRoom,
}

impl Reason {
    /// These two are no status that a card gives when it refuses.
    const LOST: u8 = 0x00;
    const NO_ROOM: u8 = 0xFF;

    pub(crate) fn byte(self) -> u8 {
        match self {
            Self::Refused(status) => status.0,
            Self::Lost => Self::LOST,
            Self::NoRoom => Self::NO_ROOM,
        }
    }

    pub(crate) fn of(byte: u8) -> Self {
        match byte {
            Self::LOST => Self::Lost,
            Self::NO_ROOM => Self::NoRoom,
            status => Self::Refused(Status(status)),
        }
    }

    pub(crate) fn is_locked(self) -> bool {
        matches!(self, Self::Refused(Status::NEEDS_KEY | Status::NOT_ALLOWED))
    }
}

impl<'m> Memory<'m> {
    /// Enough for every card of up to 8 KB: its files, and the settings of as many as fit there.
    pub const ROOM_8K: usize = 10 * 1024;

    pub fn new(bytes: &'m mut [u8]) -> Self {
        Self { bytes, used: 0, end: 0, last: 0, is_full: false, is_closed: false }
    }

    /// What was kept of another one: the same bytes, of which so many were [in use](Self::used).
    pub fn kept(bytes: &'m mut [u8], used: usize) -> Self {
        let used = used.min(bytes.len());
        Self { bytes, used, end: used, last: used, is_full: false, is_closed: false }
    }

    /// How many bytes are in use.
    pub fn used(&self) -> usize {
        self.used
    }

    pub(crate) fn clear(&mut self) {
        (self.used, self.end, self.last) = (0, 0, 0);
        (self.is_full, self.is_closed) = (false, false);
    }

    pub(crate) fn entries(&self) -> Entries<'_> {
        Entries(&self.bytes[..self.used])
    }

    /// What comes after the last application began, or all of it when none did.
    pub(crate) fn now(&self) -> Entries<'_> {
        let mut now = self.entries();
        let mut rest = now;
        while let Some((kind, _)) = rest.next() {
            if kind == Kind::Application {
                now = rest;
            }
        }
        now
    }

    /// Whether something did not fit. Nothing can be kept after that.
    pub(crate) fn is_full(&self) -> bool {
        self.is_full
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.is_closed
    }

    fn room(&self) -> usize {
        self.bytes.len().saturating_sub(LAST_WORDS)
    }

    /// Whether a new entry of this length fits.
    pub(crate) fn has_room_for(&self, count: usize) -> bool {
        !self.is_closed && count <= u16::MAX.into() && self.used + HEAD + count <= self.room()
    }

    /// Starts an entry, which is not there before [`keep`](Self::keep).
    pub(crate) fn begin(&mut self, kind: Kind) {
        self.last = self.used;
        self.end = self.used;
        self.add(&[kind as u8, 0, 0]);
    }

    pub(crate) fn add(&mut self, bytes: &[u8]) {
        if self.is_closed || self.end + bytes.len() > self.room() {
            self.is_full = true;
            return;
        }
        self.bytes[self.end..][..bytes.len()].copy_from_slice(bytes);
        self.end += bytes.len();
    }

    /// Writes over a part of the last entry.
    pub(crate) fn change(&mut self, at: usize, bytes: &[u8]) {
        let end = self.end;
        if let Some(place) =
            self.bytes[..end].get_mut(self.last + HEAD + at..).and_then(|rest| rest.get_mut(..bytes.len()))
        {
            place.copy_from_slice(bytes);
        }
    }

    /// What the last entry has, with what is not sure yet.
    pub(crate) fn open(&self) -> &[u8] {
        self.bytes.get(self.last + HEAD..self.end).unwrap_or_default()
    }

    /// How much came into an entry that was kept before, since then.
    pub(crate) fn news(&self) -> usize {
        self.end - self.used
    }

    /// Makes sure of the last entry as it is now. Nothing changes when a part of it had no room.
    pub(crate) fn keep(&mut self) {
        let length = self.end.saturating_sub(self.last + HEAD);
        match u16::try_from(length) {
            Ok(length) if !self.is_full => {
                self.bytes[self.last + 1..self.last + HEAD].copy_from_slice(&length.to_le_bytes());
                self.used = self.end;
            }
            _ => self.is_full = true,
        }
    }

    /// Forgets what came since the last time that something was kept.
    pub(crate) fn undo(&mut self) {
        self.end = self.used;
    }

    pub(crate) fn put(&mut self, kind: Kind, bytes: &[u8]) {
        self.begin(kind);
        self.add(bytes);
        self.keep();
    }

    /// Says that something is not here, and whether there is room to say anything else after that.
    pub(crate) fn put_gap(&mut self, command: Command, reason: Reason, file: Option<u8>) -> bool {
        let bytes = [command as u8, reason.byte(), file.unwrap_or_default()];
        if !self.has_room_for(bytes.len()) {
            self.close(command, reason, file);
            return false;
        }
        self.put(Kind::Gap, if file.is_some() { &bytes } else { &bytes[..2] });
        true
    }

    /// Says it as the last thing of all, where there is room even when nothing else has any.
    pub(crate) fn close(&mut self, command: Command, reason: Reason, file: Option<u8>) {
        let start = self.used;
        let length = if file.is_some() { 3 } else { 2 };
        let bytes = [Kind::Gap as u8, length, 0, command as u8, reason.byte(), file.unwrap_or_default()];
        let bytes = &bytes[..HEAD + usize::from(length)];
        if let Some(place) = self.bytes.get_mut(start..start + bytes.len()).filter(|_| !self.is_closed) {
            place.copy_from_slice(bytes);
            self.used += bytes.len();
            (self.last, self.end, self.is_full, self.is_closed) = (start, self.used, false, true);
        }
    }

    /// What the card has that is not here, one by one.
    ///
    /// Data that only a key opens is no gap, because the card never promised it: the [`File`](crate::File) says so.
    pub fn gaps(&self) -> impl Iterator<Item = Gap> {
        let mut application = None;
        self.entries().filter_map(move |(kind, bytes)| match (kind, bytes) {
            (Kind::Application, _) => {
                application = bytes.first_chunk().copied();
                None
            }
            (Kind::Gap, [command, reason, file @ ..]) => {
                let command = Command::of(*command)?;
                Some(Gap {
                    // The list is of the card, also when it ends early after one of them.
                    application: application.filter(|_| command != Command::Applications),
                    file: file.first().copied(),
                    command,
                    reason: Reason::of(*reason),
                })
            }
            _ => None,
        })
    }
}

/// Nothing of the card is in it.
impl fmt::Debug for Memory<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Memory").field("used", &self.used).finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Entries<'a>(pub &'a [u8]);

impl<'a> Entries<'a> {
    pub(crate) fn find_kind(mut self, wanted: Kind) -> Option<&'a [u8]> {
        self.find(|(kind, _)| *kind == wanted).map(|(_, bytes)| bytes)
    }

    /// Those that come before the next entry of this kind.
    pub(crate) fn until(self, kind: Kind) -> Self {
        let mut rest = self;
        loop {
            let length = self.0.len() - rest.0.len();
            match rest.next() {
                Some((found, _)) if found != kind => {}
                _ => return Self(&self.0[..length]),
            }
        }
    }
}

impl<'a> Iterator for Entries<'a> {
    type Item = (Kind, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let ([kind, low, high], rest) = self.0.split_first_chunk()?;
        let (bytes, rest) = rest.split_at_checked(u16::from_le_bytes([*low, *high]).into())?;
        self.0 = rest;
        Some((*Kind::ALL.get(usize::from(*kind))?, bytes))
    }
}
