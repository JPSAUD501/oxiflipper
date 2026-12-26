// SPDX-License-Identifier: GPL-3.0-only

/// What is wrong with a file that is not text. A text file has the errors of `oxiflipper-files`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flaw {
    /// It ends before all that it says is there.
    CutShort,
    /// It has more dots than the display, or than the memory there is for it.
    TooLarge,
    /// It has no dots, or no pictures.
    Empty,
    /// It is a file of another kind, or of a version that is not known.
    OtherKind,
    /// Its bytes are not those that were written.
    Damaged,
}
