// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_packs::Flaw;
use oxiflipper_protocol::oxi::LookCheckResultWhy;
use oxiflipper_ui::Stays;

/// Why a file of a theme is left out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Why {
    /// It has more dots, or more bytes, than there is room for.
    TooBig,
    CutShort,
    WrongSize,
    Missing,
    NotAFont,
    /// A text file with something in it that makes no sense.
    Damaged,
}

impl From<Flaw> for Why {
    fn from(flaw: Flaw) -> Self {
        match flaw {
            Flaw::TooLarge => Self::TooBig,
            Flaw::CutShort => Self::CutShort,
            Flaw::Empty => Self::WrongSize,
            Flaw::OtherKind => Self::Damaged,
        }
    }
}

impl From<Why> for LookCheckResultWhy {
    fn from(why: Why) -> Self {
        match why {
            Why::TooBig => Self::TooBig,
            Why::CutShort => Self::CutShort,
            Why::WrongSize => Self::WrongSize,
            Why::Missing => Self::Missing,
            Why::NotAFont => Self::NotAFont,
            Why::Damaged => Self::Damaged,
        }
    }
}
