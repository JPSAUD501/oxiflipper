// SPDX-License-Identifier: GPL-3.0-only

//! The files that are not text: a value as it was in memory, behind a header of eight bytes. Upstream keeps in them the
//! settings of the device and the pairings of Bluetooth.

/// The kind of the file, its version, the sum of the bytes of the value, and five that are zero.
pub const SAVED_HEADER: usize = 8;

/// What a file held. Its sum is right, and what the bytes mean depends on the version.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Saved<'a> {
    pub version: u8,
    pub data: &'a [u8],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SavedFault {
    /// There is not even a header.
    TooShort,
    OtherKind,
    /// The sum is of other bytes, so the file was cut or written over.
    Damaged,
}

impl<'a> Saved<'a> {
    /// Reads a whole file. Each kind has a number of its own, which upstream calls magic.
    pub fn read(kind: u8, file: &'a [u8]) -> Result<Self, SavedFault> {
        let (header, data) = file.split_first_chunk::<SAVED_HEADER>().ok_or(SavedFault::TooShort)?;
        let [found, version, sum, ..] = *header;
        if found != kind {
            return Err(SavedFault::OtherKind);
        }
        if sum != sum_of(data) {
            return Err(SavedFault::Damaged);
        }
        Ok(Self { version, data })
    }
}

/// What goes before the value in the file. The parts of the value follow it, one after the other.
pub fn saved_header(kind: u8, version: u8, parts: &[&[u8]]) -> [u8; SAVED_HEADER] {
    let sum = parts.iter().fold(0, |sum: u8, part| sum.wrapping_add(sum_of(part)));
    [kind, version, sum, 0, 0, 0, 0, 0]
}

fn sum_of(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, byte| sum.wrapping_add(*byte))
}
