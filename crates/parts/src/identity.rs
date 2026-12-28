// SPDX-License-Identifier: GPL-3.0-only

//! Who this Flipper is, from the memory that the factory writes once and the number that the chip has.

use core::fmt;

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

/// The versions of what the device is made of. Who repairs one asks for them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Make {
    /// Which firmware it takes. Ours is for 7.
    pub target: u8,
    pub body: u8,
    /// Of the wires between the boards.
    pub connect: u8,
}

/// No other chip has the same one. A computer knows the device by it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Serial(pub [u8; 8]);

impl fmt::Display for Serial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02X}"))
    }
}

/// What the factory did not write, or what nobody can read, is `None`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Identity {
    pub serial: Serial,
    /// Which of its layouts the factory used, counted from 0.
    pub layout: Option<u8>,
    /// When it was made, in seconds since 1970.
    pub made: Option<u32>,
    /// The version of the board.
    pub board: Option<u8>,
    pub make: Option<Make>,
    pub panel: Panel,
    pub case: Option<Case>,
    pub region: Option<Region>,
    name: [u8; 8],
}

impl Identity {
    /// The factory changed what it writes twice, and the first bytes say which one this is.
    pub fn read(bytes: &[u8; LENGTH], serial: Serial) -> Self {
        /// The last board that was made before there was a mark.
        const LAST_WITHOUT_MARK: u8 = 10;
        let [_, _, layout, _, a, b, c, d, board, target, body, connect, ..] = *bytes;
        let known = Self {
            serial,
            layout: Some(layout),
            made: Some(u32::from_le_bytes([a, b, c, d])),
            board: Some(board),
            make: Some(Make { target, body, connect }),
            ..Self::default()
        };
        match *bytes {
            [a, b, 1, ..] if [a, b] == MARK => {
                Self { case: case(bytes[12]), region: region(bytes[13]), ..known }.with_name(&bytes[16..])
            }
            [a, b, 2, ..] if [a, b] == MARK => {
                let half = Self { panel: Panel::read(bytes), ..known };
                // The second half is written later than the first, so it can be missing.
                if bytes[16] == u8::MAX {
                    half
                } else {
                    Self { case: case(bytes[16]), region: region(bytes[17]), ..half }.with_name(&bytes[24..])
                }
            }
            [board @ ..=LAST_WITHOUT_MARK, target, body, connect, ..] => {
                let make = Some(Make { target, body, connect });
                Self { layout: Some(0), board: Some(board), make, ..known }.with_name(&bytes[8..])
            }
            _ => Self { serial, ..Self::default() },
        }
    }

    /// The name that the device came with.
    pub fn name(&self) -> Option<&str> {
        let end = self.name.iter().position(|byte| *byte == 0).unwrap_or(self.name.len());
        str::from_utf8(&self.name[..end]).ok().filter(|name| !name.is_empty())
    }

    /// With the name and the color of the case that the person chose, where there is one.
    pub fn known_as(self, name: Option<&str>, case: Option<Case>) -> Self {
        let known = Self { case: case.or(self.case), ..self };
        name.map_or(known, |name| known.with_name(name.as_bytes()))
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

    /// How it looks right, with what the person adds to the contrast.
    pub fn voltages(self, more: i8) -> Voltages {
        let (ratio, contrast) = match self {
            Self::Erc => (5, 32),
            Self::Mgg => (6, 28),
        };
        let contrast = more.saturating_add(contrast).clamp(0, Voltages::MOST as i8) as u8;
        Voltages { contrast, ratio, is_bias_seventh: false }
    }
}

/// What makes the dots of a display darker or lighter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Voltages {
    /// Up to [`Voltages::MOST`].
    pub contrast: u8,
    /// Of its resistors, from 0 to 7.
    pub ratio: u8,
    /// 1/7, and not 1/9.
    pub is_bias_seventh: bool,
}

impl Voltages {
    pub const MOST: u8 = 63;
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

    fn read(memory: &[u8; LENGTH]) -> Identity {
        Identity::read(memory, Serial::default())
    }

    #[test]
    fn reads_every_layout_of_the_factory() {
        let third = read(&memory(&[
            &[0xbe, 0xba, 2, 0],
            DATE,
            &[12, 7, 9, 6, 2, 0, 0, 0],
            &[1, 4, 0, 0, 0, 0, 0, 0],
            b"Lunaria\0",
        ]));
        assert_eq!((third.board, third.panel), (Some(12), Panel::Mgg));
        assert_eq!((third.case, third.region, third.name()), (Some(Case::Black), Some(Region::World), Some("Lunaria")));

        assert_eq!((third.layout, third.made), (Some(2), Some(0x6030_2010)));
        assert_eq!(third.make, Some(Make { target: 7, body: 9, connect: 6 }));

        let second = read(&memory(&[&[0xbe, 0xba, 1, 0], DATE, &[11, 7, 8, 5, 2, 1, 0, 0], b"Garagem8"]));
        assert_eq!((second.board, second.panel), (Some(11), Panel::Erc));
        let rest = (second.case, second.region, second.name());
        assert_eq!(rest, (Some(Case::White), Some(Region::Europe), Some("Garagem8")));

        let first = read(&memory(&[&[10, 7, 8, 5], DATE, b"Proto\0\0\0"]));
        assert_eq!((first.board, first.panel, first.name()), (Some(10), Panel::Erc, Some("Proto")));
        assert_eq!((first.layout, first.made), (Some(0), Some(0x6030_2010)));
        assert_eq!(first.make, Some(Make { target: 7, body: 8, connect: 5 }));
    }

    #[test]
    fn a_shorter_name_leaves_nothing_of_the_one_before() {
        let own = read(&memory(&[&[10, 7, 8, 5], DATE, b"Garagem8"]));
        let known = own.known_as(Some("Oxi"), Some(Case::White));
        assert_eq!((known.name(), known.case, known.board), (Some("Oxi"), Some(Case::White), own.board));
        assert_eq!(own.known_as(None, None), own);
    }

    #[test]
    fn half_of_it_still_says_which_display_it_is() {
        let half = read(&memory(&[&[0xbe, 0xba, 2, 0], DATE, &[12, 7, 9, 6, 2, 0, 0, 0]]));
        assert_eq!((half.panel, half.case, half.name()), (Panel::Mgg, None, None));
    }

    #[test]
    fn what_nobody_can_read_starts_as_the_first_display() {
        assert_eq!(read(&memory(&[])), Identity::default());
        // A layout from after this firmware, which could have the display anywhere.
        assert_eq!(read(&memory(&[&[0xbe, 0xba, 3, 0], DATE, &[2; 24]])), Identity::default());
    }
}
