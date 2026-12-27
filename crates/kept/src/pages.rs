// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_rescue::{NotWritten, PAGE, Piece, Torn};

pub const PIECE: usize = size_of::<Piece>();
/// What an erase leaves.
const BLANK: Piece = [0xff; PIECE];

/// Pages that belong to one user, one right after the other.
pub trait Pages {
    /// For a [`Store`](crate::Store) at least two, and an even number.
    const COUNT: usize;

    /// From this byte on, counted from the start of the first page.
    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn>;
}

/// The right to change them. An error is for what the chip did not do, and a store takes another place then.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Writer {
    type Pages: Pages;

    fn pages(&self) -> &Self::Pages;

    /// Counted from the first page.
    async fn erase(&mut self, page: usize) -> Result<(), NotWritten>;

    /// Counted in pieces from the start of the first page. Each is written only once after its page was erased.
    async fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten>;
}

pub fn piece(pages: &impl Pages, at: usize) -> Result<Piece, Torn> {
    let mut piece = BLANK;
    pages.read(at, &mut piece)?;
    Ok(piece)
}

pub fn is_blank(pages: &impl Pages, at: usize) -> bool {
    piece(pages, at) == Ok(BLANK)
}

/// Writes a piece and looks whether it is there.
pub async fn set(pages: &mut impl Writer, at: usize, bytes: &Piece) -> Result<(), NotWritten> {
    if *bytes != BLANK {
        pages.write(at / PIECE, bytes).await?;
    }
    if piece(pages.pages(), at) == Ok(*bytes) { Ok(()) } else { Err(NotWritten) }
}

/// Erases a page, also one that seems to be erased: an erase that lost its power can look as if it was done.
pub async fn wipe(pages: &mut impl Writer, page: usize) -> Result<(), NotWritten> {
    pages.erase(page).await?;
    if is_erased(pages.pages(), page) { Ok(()) } else { Err(NotWritten) }
}

/// Nothing is left on it that could be read.
pub fn is_erased(pages: &impl Pages, page: usize) -> bool {
    (page * PAGE..(page + 1) * PAGE).step_by(PIECE).all(|at| is_blank(pages, at))
}
