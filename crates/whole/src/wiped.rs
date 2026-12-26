// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ports::machine::Trouble;

/// How an erase went, for the start that comes after it. It is one word beside the clock, because all else is gone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wiped {
    /// The power went before the end, or a part hung. Some of it can still be there.
    Halfway,
    Whole,
    /// The settings are gone, and the card is as it was, or cannot be read.
    ButTheCard(Trouble),
}

impl Wiped {
    /// Which word beside the clock has it. Upstream uses the first eight of the twenty, and the trial of a new firmware
    /// the seventeenth.
    pub const WORD: usize = 17;

    const MARK: u32 = 0x0f12_0000;

    /// None when nothing was erased.
    pub const fn read(word: u32) -> Option<Self> {
        if word & 0xffff_0000 != Self::MARK {
            return None;
        }
        Some(match word as u16 {
            1 => Self::Whole,
            2 => Self::ButTheCard(Trouble::NoCard),
            3 => Self::ButTheCard(Trouble::OtherCard),
            4 => Self::ButTheCard(Trouble::InUse),
            5 => Self::ButTheCard(Trouble::Full),
            6 => Self::ButTheCard(Trouble::Locked),
            7 => Self::ButTheCard(Trouble::Failed),
            _ => Self::Halfway,
        })
    }

    pub const fn word(self) -> u32 {
        let number = match self {
            Self::Halfway => 0,
            Self::Whole => 1,
            Self::ButTheCard(Trouble::NoCard) => 2,
            Self::ButTheCard(Trouble::OtherCard) => 3,
            Self::ButTheCard(Trouble::InUse) => 4,
            Self::ButTheCard(Trouble::Full) => 5,
            Self::ButTheCard(Trouble::Locked) => 6,
            Self::ButTheCard(Trouble::Failed) => 7,
        };
        Self::MARK | number
    }
}
