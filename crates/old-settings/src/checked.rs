// SPDX-License-Identifier: GPL-3.0-only

//! The files that are a value of Momentum's memory with a sum over it.

use oxiflipper_files::{SAVED_HEADER, Saved, SavedFault, saved_header};

use crate::{Say, Unusable};

/// The largest of them, which is that of the display and the lights.
const LARGEST: usize = 24;
/// As much of a file as is looked at.
pub(crate) const ROOM: usize = SAVED_HEADER + LARGEST;

pub(crate) trait Checked: Sized {
    /// The first byte of the file.
    const KIND: u8;
    /// The one that is written.
    const VERSION: u8;

    /// How many bytes the value has. None is a version that cannot be read.
    fn size(version: u8) -> Option<usize>;
    fn read(version: u8, from: &mut Bytes<'_>, say: &mut Say<'_>) -> Self;
    fn write(&self, to: &mut Room);
}

/// Goes through the bytes of a value, the lowest of a number first.
pub(crate) struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    pub fn some<const COUNT: usize>(&mut self) -> [u8; COUNT] {
        // There are as many as the size of the version says.
        let Some((some, rest)) = self.0.split_first_chunk() else { return [0; COUNT] };
        self.0 = rest;
        *some
    }

    pub fn byte(&mut self) -> u8 {
        let [byte] = self.some();
        byte
    }

    pub fn switch(&mut self) -> bool {
        self.byte() != 0
    }

    pub fn word(&mut self) -> u32 {
        u32::from_le_bytes(self.some())
    }
}

/// Where a file is put together.
#[derive(Debug)]
pub(crate) struct Room {
    bytes: [u8; ROOM],
    length: usize,
}

impl Room {
    pub fn put(&mut self, bytes: &[u8]) {
        if let Some(room) = self.bytes.get_mut(self.length..self.length + bytes.len()) {
            room.copy_from_slice(bytes);
            self.length += bytes.len();
        }
    }

    pub fn file(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

pub(crate) fn read<C: Checked>(file: &[u8], say: &mut Say<'_>) -> Result<C, Unusable> {
    let [kind, version, ..] = *file else { return Err(Unusable::Cut) };
    if kind != C::KIND {
        return Err(Unusable::OtherKind);
    }
    let size = C::size(version).ok_or(Unusable::OtherVersion(version.into()))?;
    // The sum is only of what this version has. Momentum looks at nothing that comes after it.
    let file = file.get(..SAVED_HEADER + size).ok_or(Unusable::Cut)?;
    let saved = Saved::read(C::KIND, file).map_err(|fault| match fault {
        SavedFault::TooShort => Unusable::Cut,
        SavedFault::OtherKind => Unusable::OtherKind,
        SavedFault::Damaged => Unusable::Damaged,
    })?;
    Ok(C::read(version, &mut Bytes(saved.data), say))
}

pub(crate) fn write<C: Checked>(value: &C) -> Room {
    let mut room = Room { bytes: [0; ROOM], length: SAVED_HEADER };
    value.write(&mut room);
    let header = saved_header(C::KIND, C::VERSION, &[&room.bytes[SAVED_HEADER..room.length]]);
    room.bytes[..SAVED_HEADER].copy_from_slice(&header);
    room
}
