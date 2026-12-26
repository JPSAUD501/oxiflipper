// SPDX-License-Identifier: GPL-3.0-only

//! What a theme is once it was looked at, and the file that is written beside it, so that a start reads one file and not
//! hundreds.
//!
//! The file is a [`Header`], and then blocks, each with a [`Block`] before what it has. Icons have the name of
//! their file, so a firmware with other icons reads the same one.

use oxiflipper_packs::Flaw;
use oxiflipper_protocol::oxi::LookCheckResultWhy;

/// The prepared file, in the folder of the theme. Its name keeps it out of the lists of a person.
pub const PREPARED: &str = ".oxi.theme";

/// Why a file of a theme is left out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// It has more dots, or more bytes, than there is room for.
    TooBig,
    CutShort,
    WrongSize,
    Missing,
    NotAFont,
    /// A text file with something in it that makes no sense, or a file that is not as it was written.
    Damaged,
}

impl From<Flaw> for Why {
    fn from(flaw: Flaw) -> Self {
        match flaw {
            Flaw::TooLarge => Self::TooBig,
            Flaw::CutShort => Self::CutShort,
            Flaw::Empty => Self::WrongSize,
            Flaw::OtherKind | Flaw::Damaged => Self::Damaged,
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

/// How much of a theme is of use here.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Summary {
    pub letters: u8,
    pub icons: u8,
    pub animations: u8,
    /// Files that are wrong.
    pub left_out: u16,
    /// Icons with nothing wrong, for which there is no place here.
    pub unused: u16,
}

impl Summary {
    pub const fn is_empty(self) -> bool {
        self.letters == 0 && self.icons == 0 && self.animations == 0
    }
}

/// How the prepared file starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Header {
    pub summary: Summary,
    /// Of the names, the sizes and the dates of all files of the theme. With another one it has to be prepared again.
    pub digest: u32,
}

impl Header {
    pub const BYTES: usize = 16;
    /// The mark, and the version after it.
    const MARK: [u8; 5] = *b"OXTH\x01";

    pub fn write(self) -> [u8; Self::BYTES] {
        let Summary { letters, icons, animations, left_out, unused } = self.summary;
        let mut bytes = [0; Self::BYTES];
        bytes[..5].copy_from_slice(&Self::MARK);
        bytes[5..8].copy_from_slice(&[letters, icons, animations]);
        bytes[8..10].copy_from_slice(&left_out.to_le_bytes());
        bytes[10..12].copy_from_slice(&unused.to_le_bytes());
        bytes[12..].copy_from_slice(&self.digest.to_le_bytes());
        bytes
    }

    /// There is none for a file of another version.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let [m, a, r, k, version, letters, icons, animations, l0, l1, u0, u1, d0, d1, d2, d3] = *bytes.first_chunk()?;
        let summary = Summary {
            letters,
            icons,
            animations,
            left_out: u16::from_le_bytes([l0, l1]),
            unused: u16::from_le_bytes([u0, u1]),
        };
        let digest = u32::from_le_bytes([d0, d1, d2, d3]);
        ([m, a, r, k, version] == Self::MARK).then_some(Self { summary, digest })
    }
}

/// What comes next in the prepared file: its name, and after that so many bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block {
    pub kind: Kind,
    /// How long the name is.
    pub name: u8,
    pub bytes: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The whole file of the letters, by its name without the ending: "Primary". It was checked.
    Letters,
    /// By its folder and name, "Archive/dir_10px": the width, the height, and the rows as
    /// [`Picture`](oxiflipper_packs::Picture) has them.
    Icon,
}

impl Block {
    pub const BYTES: usize = 4;

    pub fn write(self) -> [u8; Self::BYTES] {
        let [low, high] = self.bytes.to_le_bytes();
        let kind = match self.kind {
            Kind::Letters => 1,
            Kind::Icon => 2,
        };
        [kind, self.name, low, high]
    }

    /// There is none at the end of the file.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let [kind, name, low, high] = *bytes.first_chunk()?;
        let kind = match kind {
            1 => Kind::Letters,
            2 => Kind::Icon,
            _ => return None,
        };
        Some(Self { kind, name, bytes: u16::from_le_bytes([low, high]) })
    }
}
