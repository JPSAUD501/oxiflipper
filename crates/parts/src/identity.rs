// SPDX-License-Identifier: GPL-3.0-only

//! Who this Flipper is, from the memory that the factory writes once.

/// How much of that memory there is to read.
pub const LENGTH: usize = 32;

/// What the memory starts with, before the number that says how the rest is written.
const MARK: [u8; 2] = 0xbabe_u16.to_le_bytes();

/// There are two displays, and each one needs its own contrast.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Panel {
    /// The first one that was used, so a device that does not say has it.
    #[default]
    Erc,
    Mgg,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Case {
    Black,
    White,
    Transparent,
}

/// Where the device was sold, which says what it may send.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Region {
    /// With Russia.
    Europe,
    /// The United States, Canada and Australia.
    America,
    Japan,
    World,
}

/// What the factory did not write, or what nobody can read, is `None`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Identity {
    /// The version of the board.
    pub board: Option<u8>,
    pub panel: Panel,
    pub case: Option<Case>,
    pub region: Option<Region>,
    name: [u8; 8],
}

impl Identity {
    /// The factory changed what it writes twice, and the first bytes say which one this is.
    pub fn read(bytes: &[u8; LENGTH]) -> Self {
        /// The last board that was made before there was a mark.
        const LAST_WITHOUT_MARK: u8 = 10;
        let none = Self::default();
        match *bytes {
            [a, b, 1, ..] if [a, b] == MARK => {
                Self { board: Some(bytes[8]), case: case(bytes[12]), region: region(bytes[13]), ..none }
                    .with_name(&bytes[16..])
            }
            [a, b, 2, ..] if [a, b] == MARK => {
                let half = Self { board: Some(bytes[8]), panel: Panel::read(bytes), ..none };
                // The second half is written later than the first, so it can be missing.
                if bytes[16] == u8::MAX {
                    half
                } else {
                    Self { case: case(bytes[16]), region: region(bytes[17]), ..half }.with_name(&bytes[24..])
                }
            }
            [board @ ..=LAST_WITHOUT_MARK, ..] => Self { board: Some(board), ..none }.with_name(&bytes[8..]),
            _ => none,
        }
    }

    /// The name that the device came with.
    pub fn name(&self) -> Option<&str> {
        let end = self.name.iter().position(|byte| *byte == 0).unwrap_or(self.name.len());
        str::from_utf8(&self.name[..end]).ok().filter(|name| !name.is_empty())
    }

    fn with_name(self, bytes: &[u8]) -> Self {
        let mut name = [0; 8];
        name.iter_mut().zip(bytes).for_each(|(to, from)| *to = *from);
        Self { name, ..self }
    }
}

impl Panel {
    /// From the memory of the factory, for a program that asks nothing else.
    pub const fn read(bytes: &[u8; LENGTH]) -> Self {
        match *bytes {
            [a, b, 2, _, _, _, _, _, _, _, _, _, 2, ..] if a == MARK[0] && b == MARK[1] => Self::Mgg,
            _ => Self::Erc,
        }
    }

    /// The ratio of its resistors, from 0 to 7, and its contrast, from 0 to 63.
    pub const fn contrast(self) -> (u8, u8) {
        match self {
            Self::Erc => (5, 32),
            Self::Mgg => (6, 28),
        }
    }
}

const fn case(byte: u8) -> Option<Case> {
    match byte {
        1 => Some(Case::Black),
        2 => Some(Case::White),
        3 => Some(Case::Transparent),
        _ => None,
    }
}

const fn region(byte: u8) -> Option<Region> {
    match byte {
        1 => Some(Region::Europe),
        2 => Some(Region::America),
        3 => Some(Region::Japan),
        4 => Some(Region::World),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATE: &[u8] = &[0x10, 0x20, 0x30, 0x60];

    /// Laid out as upstream's `furi_hal_version.c` says. No device was read. What is not written has every bit set.
    fn memory(parts: &[&[u8]]) -> [u8; LENGTH] {
        let mut memory = [0xff; LENGTH];
        memory.iter_mut().zip(parts.iter().copied().flatten()).for_each(|(to, from)| *to = *from);
        memory
    }

    #[test]
    fn reads_every_layout_of_the_factory() {
        let third = Identity::read(&memory(&[
            &[0xbe, 0xba, 2, 0],
            DATE,
            &[12, 7, 9, 6, 2, 0, 0, 0],
            &[1, 4, 0, 0, 0, 0, 0, 0],
            b"Lunaria\0",
        ]));
        assert_eq!((third.board, third.panel), (Some(12), Panel::Mgg));
        assert_eq!((third.case, third.region, third.name()), (Some(Case::Black), Some(Region::World), Some("Lunaria")));

        let second = Identity::read(&memory(&[&[0xbe, 0xba, 1, 0], DATE, &[11, 7, 8, 5, 2, 1, 0, 0], b"Garagem8"]));
        assert_eq!((second.board, second.panel), (Some(11), Panel::Erc));
        let rest = (second.case, second.region, second.name());
        assert_eq!(rest, (Some(Case::White), Some(Region::Europe), Some("Garagem8")));

        let first = Identity::read(&memory(&[&[10, 7, 8, 5], DATE, b"Proto\0\0\0"]));
        assert_eq!((first.board, first.panel, first.name()), (Some(10), Panel::Erc, Some("Proto")));
    }

    #[test]
    fn half_of_it_still_says_which_display_it_is() {
        let half = Identity::read(&memory(&[&[0xbe, 0xba, 2, 0], DATE, &[12, 7, 9, 6, 2, 0, 0, 0]]));
        assert_eq!((half.panel, half.case, half.name()), (Panel::Mgg, None, None));
    }

    #[test]
    fn what_nobody_can_read_starts_as_the_first_display() {
        assert_eq!(Identity::read(&memory(&[])), Identity::default());
        // A layout from after this firmware, which could have the display anywhere.
        assert_eq!(Identity::read(&memory(&[&[0xbe, 0xba, 3, 0], DATE, &[2; 24]])), Identity::default());
    }
}
