// SPDX-License-Identifier: GPL-3.0-only

//! The file that has a firmware, in the format of ST that every tool for the Flipper uses (**Read** in UM0391).

use oxiflipper_rescue::{Crc, PAGE, Page};
use oxiflipper_storage::{Blocks, File, Storage};

use crate::{Reason, Workspace};

/// Where each page of a firmware is in its file. Only [`Image::read`] makes one, after it read all of the file, so every
/// page in it is one that may be written.
#[derive(Clone, Copy, Debug)]
pub struct Image {
    pieces: [Piece; PIECES],
}

/// Some bytes in a row that go to the flash, from the start of a page on.
#[derive(Clone, Copy, Debug)]
struct Piece {
    page: u8,
    /// In the file.
    at: u32,
    length: u32,
}

/// More than any tool makes. Those that we know make one.
const PIECES: usize = 16;

const PREFIX: usize = 11;
const TARGET: usize = 274;
const ELEMENT: usize = 8;
const SUFFIX: usize = 16;

fn long(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

impl Piece {
    const NONE: Self = Self { page: 0, at: 0, length: 0 };

    fn end(&self) -> u32 {
        u32::from(self.page) + self.length.div_ceil(PAGE as u32)
    }
}

impl Image {
    /// Reads the whole file, for a device where our part of the flash ends before this page.
    pub(crate) async fn read<B: Blocks>(
        files: &mut Storage<B>,
        file: &mut File,
        end: u8,
        work: &mut Workspace,
    ) -> Result<Self, Reason> {
        let size = u32::try_from(file.size()).map_err(|_| Reason::NotWhole)?;
        let last = size.checked_sub(SUFFIX as u32).filter(|last| *last >= PREFIX as u32).ok_or(Reason::NotWhole)?;
        let mut head = [0; TARGET];
        exactly(files, file, last, &mut head[..SUFFIX]).await?;
        // The version of the format, its mark, and how long this is.
        if head[6..12] != [0x1a, 0x01, b'U', b'F', b'D', SUFFIX as u8] {
            return Err(Reason::NotWhole);
        }
        // Any version of the device, the product 0xDF11, the vendor 0x0483.
        if head[..6] != [0xff, 0xff, 0x11, 0xdf, 0x83, 0x04] {
            return Err(Reason::OtherModel(0));
        }
        exactly(files, file, 0, &mut head[..PREFIX]).await?;
        if !head.starts_with(b"DfuSe\x01") || long(&head, 6) != last {
            return Err(Reason::NotWhole);
        }
        let mut image = Self { pieces: [Piece::NONE; PIECES] };
        let mut at = PREFIX as u32;
        for _ in 0..head[10] {
            at = within(at, TARGET as u32, last)?;
            exactly(files, file, at - TARGET as u32, &mut head).await?;
            if !head.starts_with(b"Target") {
                return Err(Reason::NotWhole);
            }
            for _ in 0..long(&head, 270) {
                let mut element = [0; ELEMENT];
                at = within(at, ELEMENT as u32, last)?;
                exactly(files, file, at - ELEMENT as u32, &mut element).await?;
                let (address, length) = (long(&element, 0), long(&element, 4));
                image.add(address, at, length, end)?;
                at = within(at, length, last)?;
            }
        }
        if at != last {
            return Err(Reason::NotWhole);
        }
        // The last four bytes are the sum of the others, and make that of the whole file this one.
        let mut sum = Crc::new();
        let mut at = 0;
        while at < size {
            let count = files.read(file, at.into(), &mut work.input).await.map_err(Reason::reading)?;
            if count == 0 {
                return Err(Reason::CardRead);
            }
            sum.add(&work.input[..count]);
            at += count as u32;
        }
        if sum.sum() == u32::MAX { Ok(image) } else { Err(Reason::Damaged) }
    }

    fn add(&mut self, address: u32, at: u32, length: u32, end: u8) -> Result<(), Reason> {
        if length == 0 {
            return Ok(());
        }
        if !address.is_multiple_of(PAGE as u32) {
            return Err(Reason::Damaged);
        }
        let page = Page::at(address).ok_or(Reason::Outside)?.number();
        let piece = Piece { page, at, length };
        // As numbers that cannot go around, because the length is whatever the file says.
        if u64::from(page) * PAGE as u64 + u64::from(length) > u64::from(end) * PAGE as u64 {
            return Err(Reason::Outside);
        }
        let is_apart = |other: &Piece| other.end() <= piece.page.into() || piece.end() <= other.page.into();
        if !self.pieces.iter().filter(|other| other.length > 0).all(is_apart) {
            return Err(Reason::Damaged);
        }
        *self.pieces.iter_mut().find(|place| place.length == 0).ok_or(Reason::Damaged)? = piece;
        Ok(())
    }

    /// The number after the last page of this.
    pub fn end(&self) -> u8 {
        self.pieces.iter().map(Piece::end).max().unwrap_or(0) as u8
    }

    /// What a page should have. The rest of the last page of a piece is as it is after an erase. False is for a page
    /// that this says nothing about.
    pub(crate) async fn page<B: Blocks>(
        &self,
        files: &mut Storage<B>,
        file: &mut File,
        page: Page,
        into: &mut [u8; PAGE],
    ) -> Result<bool, Reason> {
        let number = u32::from(page.number());
        let has_it = |piece: &&Piece| (u32::from(piece.page)..piece.end()).contains(&number);
        let Some(piece) = self.pieces.iter().find(has_it) else { return Ok(false) };
        let from = (number - u32::from(piece.page)) * PAGE as u32;
        let count = (piece.length - from).min(PAGE as u32) as usize;
        into.fill(0xff);
        exactly(files, file, piece.at + from, &mut into[..count]).await?;
        Ok(true)
    }
}

/// Where something ends, when that is before the end of what there is.
fn within(at: u32, length: u32, end: u32) -> Result<u32, Reason> {
    at.checked_add(length).filter(|after| *after <= end).ok_or(Reason::NotWhole)
}

async fn exactly<B: Blocks>(files: &mut Storage<B>, file: &mut File, at: u32, into: &mut [u8]) -> Result<(), Reason> {
    let count = files.read(file, at.into(), into).await.map_err(Reason::reading)?;
    if count == into.len() { Ok(()) } else { Err(Reason::CardRead) }
}
