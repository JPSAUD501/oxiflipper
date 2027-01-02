// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_rescue::{NotWritten, PAGE, Piece, Torn};

pub const PIECE: usize = size_of::<Piece>();
/// What an erase leaves.
pub const BLANK: Piece = [0xff; PIECE];

/// Pages that belong to one user, one right after the other.
pub trait Pages {
    /// For a [`Store`](crate::Store) at least three.
    const COUNT: usize;

    /// From this byte on, counted from the start of the first page.
    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn>;
}

/// The right to change them, for plain code: each call stands still until it is done, and the other tasks run meanwhile. An
/// error is for what the chip did not do. Once nobody wants the work any more, every call is one.
pub trait Writer {
    type Pages: Pages;

    fn pages(&self) -> &Self::Pages;

    /// Counted from the first page.
    fn erase(&mut self, page: usize) -> Result<(), NotWritten>;

    /// Counted in pieces from the start of the first page. Each is written only once after its page was erased.
    fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten>;
}

pub fn piece(pages: &impl Pages, at: usize) -> Option<Piece> {
    let mut piece = BLANK;
    pages.read(at, &mut piece).ok().map(|()| piece)
}

/// Writes a piece. What counts is whether it is there afterwards, whatever the writer said.
pub fn set(pages: &mut impl Writer, at: usize, bytes: &Piece) -> Result<(), NotWritten> {
    if *bytes != BLANK {
        _ = pages.write(at / PIECE, bytes);
    }
    if piece(pages.pages(), at) == Some(*bytes) { Ok(()) } else { Err(NotWritten) }
}

/// Erases a page, also one that seems to be erased: an erase that lost its power can look as if it was done.
pub fn wipe(pages: &mut impl Writer, page: usize) -> Result<(), NotWritten> {
    pages.erase(page)?;
    if is_erased(pages.pages(), page) { Ok(()) } else { Err(NotWritten) }
}

/// Nothing is left on it that could be read.
pub fn is_erased(pages: &impl Pages, page: usize) -> bool {
    (page * PAGE..(page + 1) * PAGE).step_by(PIECE).all(|at| piece(pages, at) == Some(BLANK))
}
