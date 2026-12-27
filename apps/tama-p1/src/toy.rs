// SPDX-License-Identifier: GPL-3.0-only

//! The toy around the chip: which key and which dot is where, and how fast it all goes.

use oxiflipper_e0c6s46::{CLOCK, Chip, Rom, Stop, Tone};

/// Dots in a row, and rows.
pub const COLUMNS: usize = 32;
pub const ROWS: usize = 16;

/// Time is counted in parts, so that nothing is lost to a remainder: neither a millisecond nor a cycle of the chip is a
/// whole number of the other, and both are of these.
pub const PARTS: u32 = 16_384;
const PARTS_OF_A_CYCLE: u32 = PARTS * 1000 / CLOCK;

/// How many cycles are done at once: a second of the pet. Whatever is left over is done the next time, so after
/// something that took long the pet catches up, and the keys are heard meanwhile.
const PIECE: u32 = CLOCK;

/// The toy's own three keys. More than one can be down.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Buttons(u8);

impl Buttons {
    pub const NONE: Self = Self(0);
    // By the bit of the input that each is at.
    pub const A: Self = Self(4);
    pub const B: Self = Self(2);
    pub const C: Self = Self(1);

    pub const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// An input is low while its key is down. Nothing is at the fourth.
    const fn inputs(self) -> u8 {
        7 & !self.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Speed {
    Normal,
    Double,
    Fourfold,
}

impl Speed {
    pub const fn times(self) -> u32 {
        match self {
            Self::Normal => 1,
            Self::Double => 2,
            Self::Fourfold => 4,
        }
    }

    pub const fn faster(self) -> Self {
        match self {
            Self::Normal => Self::Double,
            Self::Double => Self::Fourfold,
            Self::Fourfold => Self::Normal,
        }
    }

    pub const fn slower(self) -> Self {
        match self {
            Self::Normal => Self::Fourfold,
            Self::Double => Self::Normal,
            Self::Fourfold => Self::Double,
        }
    }
}

/// What the display of the toy shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    /// A bit for each dot, the lowest for the one on the left.
    rows: [u32; ROWS],
    /// A bit for each icon, from the first of the upper four to the last of the lower ones.
    icons: u8,
}

pub const ICONS: usize = 8;

impl Picture {
    pub const EMPTY: Self = Self { rows: [0; ROWS], icons: 0 };

    pub fn is_dark(&self, column: usize, row: usize) -> bool {
        self.rows[row] >> column & 1 != 0
    }

    pub const fn is_lit(&self, icon: usize) -> bool {
        self.icons >> icon & 1 != 0
    }

    fn of(chip: &Chip) -> Self {
        let mut picture = Self::EMPTY;
        for (row, dots) in picture.rows.iter_mut().enumerate() {
            for column in 0..COLUMNS {
                // The glass is wired from both of its ends, and two of the chip's columns are for the icons.
                let wire = match column {
                    0..=7 => column,
                    8..=15 => column + 1,
                    16..=23 => 52 - column,
                    _ => 51 - column,
                };
                *dots |= u32::from(chip.is_dark(wire, row)) << column;
            }
        }
        for icon in 0..ICONS {
            let (wire, row) = if icon < 4 { (8, icon) } else { (28, icon + 8) };
            picture.icons |= u8::from(chip.is_dark(wire, row)) << icon;
        }
        picture
    }
}

pub struct Toy {
    pub chip: Chip,
    pub speed: Speed,
    /// Until when time went by for it.
    pub at: u32,
    /// The time that it still has to go through. It may have gone a little further than it should.
    left: i64,
}

impl Toy {
    pub const fn new(now: u32) -> Self {
        Self { chip: Chip::new(Buttons::NONE.inputs()), speed: Speed::Normal, at: now, left: 0 }
    }

    /// What was until now does not count, because the toy stood still.
    pub const fn go_on_from(&mut self, now: u32) {
        (self.at, self.left) = (now, 0);
    }

    pub fn press(&mut self, buttons: Buttons) {
        self.chip.set_keys(buttons.inputs());
    }

    pub fn picture(&self) -> Picture {
        Picture::of(&self.chip)
    }

    /// Lives up to now. `hear` gets what the buzzer did, and for how many [`PARTS`] of a millisecond.
    pub fn run(&mut self, rom: &Rom, now: u32, mut hear: impl FnMut(Option<Tone>, u32)) -> Result<(), Stop> {
        self.left += i64::from(now.wrapping_sub(self.at)) * i64::from(PARTS);
        self.at = now;
        let mut done = 0;
        while self.left > 0 && done < PIECE {
            let tone = self.chip.tone();
            let cycles = self.chip.step(rom)?;
            let time = cycles * PARTS_OF_A_CYCLE / self.speed.times();
            hear(tone, time);
            self.left -= i64::from(time);
            done += cycles;
        }
        Ok(())
    }
}
