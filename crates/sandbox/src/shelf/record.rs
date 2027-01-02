// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::Families;
use oxiflipper_design::Text;
use oxiflipper_ports::mods::{Dots, Key, Refusal};

/// What the list on the card has of each mod, as it is there. Whoever looks for one reads only what it looks at.
#[derive(Clone)]
pub(super) struct Record([u8; Self::LENGTH]);

/// A text in some bytes: its length, and then room for as much.
#[derive(Clone, Copy)]
pub(super) struct Field {
    at: usize,
    room: usize,
}

const REFUSALS: [Refusal; 12] = [
    Refusal::Gone,
    Refusal::Damaged,
    Refusal::Untold,
    Refusal::TooOld,
    Refusal::TooNew,
    Refusal::OtherFirmware,
    Refusal::Missing,
    Refusal::NoFiles,
    Refusal::OtherDevice,
    Refusal::Part,
    Refusal::TooBig,
    Refusal::Broke,
];

impl Record {
    /// In `apps`: `Games/tetris.oxi`.
    pub const PATH: Field = Field::new(0, 128);
    pub const NAME: Field = Self::PATH.next(40);
    /// Of a script it is empty.
    pub const ID: Field = Self::NAME.next(32);
    pub const PURPOSE: Field = Self::ID.next(96);
    /// In `apps_data`. Empty when it has none.
    pub const FOLDER: Field = Self::PURPOSE.next(48);
    /// The kinds of files that it opens, one in each line.
    pub const OPENS: Field = Self::FOLDER.next(96);
    const TEXTS: [Field; 6] = [Self::PATH, Self::NAME, Self::ID, Self::PURPOSE, Self::FOLDER, Self::OPENS];

    const EXPLAINS: usize = Self::OPENS.end();
    const ICON: usize = Self::EXPLAINS + 2;
    const SIZE: usize = Self::ICON + 1 + size_of::<Dots>();
    const REFUSED: usize = Self::SIZE + 4;
    const IS_FIRST: usize = Self::REFUSED + 1;
    pub const LENGTH: usize = Self::IS_FIRST + 1;

    pub const EMPTY: Self = Self([0; Self::LENGTH]);

    pub const fn bytes(&self) -> &[u8; Self::LENGTH] {
        &self.0
    }

    /// Where the bytes of the list go. Nobody knows what is in them until [`is_right`](Self::is_right).
    pub const fn room(&mut self) -> &mut [u8; Self::LENGTH] {
        &mut self.0
    }

    /// The list is a file, and anybody can change it.
    pub fn is_right(&self) -> bool {
        Self::TEXTS.iter().all(|field| field.of(&self.0).is_some())
            && Families::from_bits(self.families()).is_some()
            && usize::from(self.0[Self::REFUSED]) <= REFUSALS.len()
    }

    pub fn text(&self, field: Field) -> &str {
        field.of(&self.0).unwrap_or_default()
    }

    /// All of it, or nothing when there is no room.
    pub fn set(&mut self, field: Field, text: &str) -> bool {
        field.put(&mut self.0, text)
    }

    /// The folder of `apps` that it is in, or nothing.
    pub fn group(&self) -> &str {
        self.text(Self::PATH).split_once('/').map_or("", |(group, _)| group)
    }

    /// One whose key is too long has none, and is not in the list.
    pub fn key(&self) -> Option<Key> {
        match self.text(Self::ID) {
            "" => Text::whole(self.text(Self::PATH)).map(Key::Script),
            id => Text::whole(id).map(Key::Mod),
        }
    }

    pub fn is(&self, key: &Key) -> bool {
        let id = self.text(Self::ID);
        match key {
            Key::Mod(other) => !id.is_empty() && id == other.as_str(),
            Key::Script(path) => id.is_empty() && self.text(Self::PATH) == path.as_str(),
        }
    }

    fn families(&self) -> u16 {
        u16::from_le_bytes([self.0[Self::EXPLAINS], self.0[Self::EXPLAINS + 1]])
    }

    pub fn explains(&self) -> Families {
        Families::from_bits(self.families()).unwrap_or_default()
    }

    pub fn icon(&self) -> Option<Dots> {
        let (has_icon, dots) = self.0[Self::ICON..].split_first()?;
        dots.first_chunk().filter(|_| *has_icon != 0).copied()
    }

    /// Of its file.
    pub fn size(&self) -> u32 {
        self.0[Self::SIZE..].first_chunk().map_or(0, |bytes| u32::from_le_bytes(*bytes))
    }

    pub fn refused(&self) -> Option<Refusal> {
        REFUSALS.get(usize::from(self.0[Self::REFUSED]).checked_sub(1)?).copied()
    }

    /// No other one before it is in the same folder of `apps`.
    pub fn is_first(&self) -> bool {
        self.0[Self::IS_FIRST] != 0
    }

    pub fn set_explains(&mut self, families: Families) {
        self.0[Self::EXPLAINS..][..2].copy_from_slice(&families.bits().to_le_bytes());
    }

    pub fn set_icon(&mut self, icon: &Dots) {
        self.0[Self::ICON] = 1;
        self.0[Self::ICON + 1..][..icon.len()].copy_from_slice(icon);
    }

    pub fn set_size(&mut self, size: u32) {
        self.0[Self::SIZE..][..4].copy_from_slice(&size.to_le_bytes());
    }

    pub fn refuse(&mut self, refusal: Refusal) {
        let at = REFUSALS.iter().position(|other| *other == refusal);
        self.0[Self::REFUSED] = at.map_or(0, |at| at as u8 + 1);
    }

    pub const fn set_is_first(&mut self, is_first: bool) {
        self.0[Self::IS_FIRST] = is_first as u8;
    }
}

impl Field {
    pub const fn new(at: usize, room: usize) -> Self {
        Self { at, room }
    }

    /// Right behind it.
    pub const fn next(self, room: usize) -> Self {
        Self { at: self.end(), room }
    }

    pub const fn end(self) -> usize {
        self.at + 1 + self.room
    }

    /// None is that there is no text.
    pub fn of(self, bytes: &[u8]) -> Option<&str> {
        let (length, text) = bytes.get(self.at..)?.split_first()?;
        str::from_utf8(text.get(..self.room)?.get(..usize::from(*length))?).ok()
    }

    /// All of it, or nothing when there is no room.
    pub fn put(self, bytes: &mut [u8], text: &str) -> bool {
        let fits = text.len() <= self.room;
        let text = if fits { text } else { "" };
        let place = bytes.iter_mut().skip(self.at);
        place.zip([text.len() as u8].iter().chain(text.as_bytes())).for_each(|(to, byte)| *to = *byte);
        fits
    }
}
