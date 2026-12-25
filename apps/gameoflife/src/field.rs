// SPDX-License-Identifier: GPL-3.0-only

//! The cells and their rule. A cell lives on with two or three others around it, and one comes to life where there are
//! three. Past the edge nothing lives.

use oxiflipper_kit::Random;

pub const COLUMNS: u32 = 128;
pub const ROWS: usize = 64;

/// How many cells a new patch is wide and high.
const PATCH: u32 = 16;

/// A bit for each cell of a row. The lowest one is on the left.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Field(pub [u128; ROWS]);

/// Adds three numbers of one bit, 128 times at once. Gives the ones and the twos.
const fn add(one: u128, two: u128, three: u128) -> (u128, u128) {
    let both = one ^ two;
    (both ^ three, one & two | both & three)
}

impl Field {
    /// One in four cells lives.
    pub fn new(random: &mut Random) -> Self {
        let mut field = Self([0; ROWS]);
        field.fill(0, 0, COLUMNS, ROWS as u32, 4, random);
        field
    }

    /// One in so many cells of this part comes to life, and the others stay as they are.
    fn fill(&mut self, x: u32, y: u32, width: u32, height: u32, one_in: u32, random: &mut Random) {
        for row in self.0.iter_mut().skip(y as usize).take(height as usize) {
            for column in x..x + width {
                *row |= u128::from(random.below(one_in) == 0) << column;
            }
        }
    }

    /// A few cells everywhere, as in each generation of Momentum's.
    pub fn sprinkle(&mut self, random: &mut Random) {
        self.fill(0, 0, COLUMNS, ROWS as u32, 100, random);
    }

    /// Many cells in one place, so that something comes of them.
    pub fn add_patch(&mut self, random: &mut Random) {
        let (x, y) = (random.below(COLUMNS - PATCH + 1), random.below(ROWS as u32 - PATCH + 1));
        self.fill(x, y, PATCH, PATCH, 3, random);
    }

    /// The next generation.
    pub fn step(&mut self) {
        let mut above = 0;
        for y in 0..ROWS {
            let (here, below) = (self.0[y], self.0.get(y + 1).copied().unwrap_or(0));
            let (top, top_twos) = add(above << 1, above, above >> 1);
            let (bottom, bottom_twos) = add(below << 1, below, below >> 1);
            let (sides, side_twos) = add(here << 1, here >> 1, 0);
            let (ones, more_twos) = add(top, bottom, sides);
            let (twos, fours) = add(top_twos, bottom_twos, side_twos);
            // Two or three around it is a single two.
            let is_one_two = (twos ^ more_twos) & !(fours | twos & more_twos);
            self.0[y] = is_one_two & (ones | here);
            above = here;
        }
    }

    pub fn count(&self) -> u32 {
        self.0.iter().map(|row| row.count_ones()).sum()
    }

    /// A number that is most likely another one for another field: FNV-1a, 32 bits at a time.
    pub fn mark(&self) -> u32 {
        let words = self.0.iter().flat_map(|row| [0, 32, 64, 96].map(|from| (row >> from) as u32));
        words.fold(0x811c_9dc5, |mark, word| (mark ^ word).wrapping_mul(0x0100_0193))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str) -> Field {
        let rows: Vec<u128> = text.split(' ').map(|row| u128::from_str_radix(row, 16).expect("a row")).collect();
        Field(rows.try_into().expect("64 rows"))
    }

    /// Momentum's draws its first row and its first column, but takes them for empty when it counts.
    #[test]
    fn generations_go_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/life").cases() {
            let mut field = field(case.get("start"));
            for _ in 0..case.get("generations").parse().expect("a number") {
                field.0[0] = 0;
                field.0.iter_mut().for_each(|row| *row &= !1);
                field.step();
            }
            assert!(field == self::field(case.get("then")), "{}", case.name());
        }
    }

    /// The edges that Momentum's leaves out are a part of ours.
    #[test]
    fn three_in_a_row_turn_at_the_edge() {
        let upright = Field(core::array::from_fn(|y| u128::from(y < 3)));
        let mut field = upright.clone();
        field.step();
        assert_eq!(field.0[..3], [0, 0b11, 0]);
        let mut field = Field(core::array::from_fn(|y| if y == ROWS - 1 { 7 << 125 } else { 0 }));
        field.step();
        assert_eq!(field.0[ROWS - 2..], [1 << 126, 1 << 126]);
    }
}
