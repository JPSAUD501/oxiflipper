// SPDX-License-Identifier: GPL-3.0-only

//! How a theme lies in the flash. All numbers have the lower byte first, and all places are counted from the first byte.
//!
//! | From | What |
//! | --- | --- |
//! | 0 | [`MARK`], and the sum of all that comes after these 8 bytes |
//! | 8 | how long all of it is |
//! | 12 | the digest of the files that it was made from |
//! | 16 | which icons it has |
//! | 24 | where each alphabet starts and ends, with two zeros for one that is not there |
//! | 44 | [`drawn_by`] |
//! | 48 | the name of the theme, with its length before it |
//! | [`HEAD`] | the icons, and then the alphabets |

use core::{array, ops::Range};

use oxiflipper_design::{
    Icon, Text,
    theme::{Alphabet, Face, Theme},
};
use oxiflipper_kept::{NotWritten, PAGE, Pages, Piece};
use oxiflipper_rescue::Crc;

use crate::{ThemeName, Writer};

/// The last number is the version of what the table says.
const MARK: [u8; 4] = *b"OXW\x01";
/// How long the head is, in whole pieces.
pub const HEAD: usize = 120;
const PIECE: usize = size_of::<Piece>();

pub type Part = Range<usize>;

const _: () = assert!(HEAD.is_multiple_of(PIECE) && 48 + 1 + oxiflipper_packs::LONGEST_PACK_NAME <= HEAD);

/// The columns of an alphabet are most of it, and they start with a whole piece. No piece has something of two parts,
/// because each is written only once.
pub const fn start_of_alphabet(after: usize) -> usize {
    let columns = (after.next_multiple_of(PIECE) + Alphabet::HEAD).next_multiple_of(PIECE);
    columns - Alphabet::HEAD
}

pub const fn whole_piece_before(place: usize) -> usize {
    place - place % PIECE
}

/// Of our icons, in their order. A theme only has a bit for each, so one that was written by a firmware with others would
/// show the wrong ones.
fn drawn_by() -> u32 {
    let mut sum = Crc::new();
    Icon::ALL.iter().for_each(|icon| sum.add(icon.drawing().bits()));
    sum.sum()
}

/// Writes bytes one after the other, piece by piece.
pub struct Pour {
    at: usize,
    piece: Piece,
}

impl Pour {
    /// The place is the start of a piece.
    pub const fn at(at: usize) -> Self {
        Self { at, piece: [0; PIECE] }
    }

    pub async fn add(&mut self, pages: &mut impl Writer, bytes: &[u8]) -> Result<(), NotWritten> {
        for byte in bytes {
            self.piece[self.at % PIECE] = *byte;
            self.at += 1;
            if self.at.is_multiple_of(PIECE) {
                pages.write(self.at / PIECE - 1, &self.piece).await?;
                self.piece = [0; PIECE];
            }
        }
        Ok(())
    }

    /// Fills the last piece.
    pub async fn end(mut self, pages: &mut impl Writer) -> Result<(), NotWritten> {
        let left = self.at.next_multiple_of(PIECE) - self.at;
        self.add(pages, &[0; PIECE][..left]).await
    }
}

/// The theme that lies in the flash, when every byte of it is as it was written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Worn {
    name: ThemeName,
    digest: u32,
    has: u64,
    alphabets: [Option<Part>; Face::ALL.len()],
}

impl Worn {
    /// Goes through all of it. This is the only place where something can be that cannot be read, after a loss of power.
    pub fn find(pages: &impl Pages) -> Option<Self> {
        let mut head = [0; HEAD];
        pages.read(0, &mut head).ok()?;
        let (start, rest) = head.split_at(PIECE);
        let word = |at: usize| rest.get(at - PIECE..)?.first_chunk().map(|word| u32::from_le_bytes(*word));
        let length = word(8)? as usize;
        if start[..MARK.len()] != MARK || start[MARK.len()..] != sum(pages, length)?.to_le_bytes() {
            return None;
        }
        if word(44)? != drawn_by() {
            return None;
        }
        let half = |at: usize| Some(u16::from_le_bytes(*head.get(at..)?.first_chunk()?).into());
        let alphabets = array::from_fn(|at| {
            let part = half(24 + 4 * at)?..half(26 + 4 * at)?;
            (!part.is_empty()).then_some(part)
        });
        let name = head.get(49..49 + usize::from(head[48]))?;
        Some(Self {
            name: Text::whole(str::from_utf8(name).ok()?)?,
            digest: word(12)?,
            has: u64::from(word(16)?) | u64::from(word(20)?) << 32,
            alphabets,
        })
    }

    pub const fn name(&self) -> &ThemeName {
        &self.name
    }

    pub const fn digest(&self) -> u32 {
        self.digest
    }

    /// As it is drawn, from the bytes of the pages that it was found in.
    pub fn theme<'b>(&self, bytes: &'b [u8]) -> Theme<'b> {
        let theme = Theme::new(self.has, bytes.get(HEAD..).unwrap_or_default());
        Face::ALL.into_iter().zip(&self.alphabets).fold(theme, |theme, (face, part)| {
            let bytes = part.clone().and_then(|part| bytes.get(part));
            bytes.and_then(Alphabet::of).map_or(theme, |alphabet| theme.with(face, alphabet))
        })
    }

    /// Writes the head of what is there already, and the first piece of that when all of it could be read again.
    pub(crate) async fn seal(
        pages: &mut impl Writer,
        name: &ThemeName,
        digest: u32,
        has: u64,
        alphabets: [Option<Part>; Face::ALL.len()],
        end: usize,
    ) -> Result<(), NotWritten> {
        let length = end.next_multiple_of(PIECE);
        let mut pour = Pour::at(PIECE);
        pour.add(pages, &(length as u32).to_le_bytes()).await?;
        pour.add(pages, &digest.to_le_bytes()).await?;
        pour.add(pages, &has.to_le_bytes()).await?;
        for part in alphabets {
            let part = part.unwrap_or_default();
            pour.add(pages, &(part.start as u16).to_le_bytes()).await?;
            pour.add(pages, &(part.end as u16).to_le_bytes()).await?;
        }
        pour.add(pages, &drawn_by().to_le_bytes()).await?;
        pour.add(pages, &[name.as_str().len() as u8]).await?;
        pour.add(pages, name.as_str().as_bytes()).await?;
        let left = HEAD - (49 + name.as_str().len());
        pour.add(pages, &[0; HEAD][..left]).await?;

        let sum = sum(pages.pages(), length).ok_or(NotWritten)?;
        let mut pour = Pour::at(0);
        pour.add(pages, &MARK).await?;
        pour.add(pages, &sum.to_le_bytes()).await
    }
}

/// Of all but the first piece. None when a part of it cannot be read, or when it cannot be so long.
fn sum<P: Pages>(pages: &P, length: usize) -> Option<u32> {
    if !(HEAD..=P::COUNT * PAGE).contains(&length) {
        return None;
    }
    let mut sum = Crc::new();
    let mut bytes = [0; 64];
    for from in (PIECE..length).step_by(bytes.len()) {
        let bytes = &mut bytes[..(length - from).min(64)];
        pages.read(from, bytes).ok()?;
        sum.add(bytes);
    }
    Some(sum.sum())
}
