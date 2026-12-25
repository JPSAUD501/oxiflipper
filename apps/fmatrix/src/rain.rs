// SPDX-License-Identifier: GPL-3.0-only

//! The columns that fall. The numbers are those of Momentum's app.

use oxiflipper_kit::Random;

use crate::options::Options;

/// Dots from one letter to the next, across and down.
pub const ACROSS: i32 = 6;
pub const DOWN: i32 = 8;
/// As many letters as the longest column has.
const LONGEST: usize = 10;
/// One letter in so many becomes another one in each step. In Momentum all of them do, and none can be read.
const CHANGES: u32 = 4;

#[derive(Clone, Copy, Debug)]
pub struct Column {
    /// The foot of the lowest letter. The others are over it.
    pub y: i32,
    pub speed: i32,
    letters: [u8; LONGEST],
    length: usize,
}

/// The letters that can fall, one after the other.
pub fn pool(options: &Options) -> impl Iterator<Item = u8> + Clone + use<> {
    let sets: [(bool, &[u8]); 4] = [
        (options.capitals, b"ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
        (options.small, b"abcdefghijklmnopqrstuvwxyz"),
        (options.numbers, b"0123456789"),
        (options.symbols, b"!@#$%^&*()_+-=[]{}|;:,.<>?/~`"),
    ];
    sets.into_iter().filter(|(is_in, _)| *is_in).flat_map(|(_, letters)| letters.iter().copied())
}

fn letter(options: &Options, random: &mut Random) -> u8 {
    let mut letters = pool(options);
    let at = random.below(letters.clone().count() as u32);
    letters.nth(at as usize).unwrap_or(b'A')
}

impl Column {
    pub const NONE: Self = Self { y: 0, speed: 1, letters: [b' '; LONGEST], length: 0 };

    /// One that is still over the picture, which is so high.
    pub fn new(options: &Options, height: i32, random: &mut Random) -> Self {
        let mut among = |least: u16, most: u16| least + random.below(u32::from(most - least) + 1) as u16;
        let length = among(options.shortest.get(), options.longest.get()).into();
        let speed = among(options.slowest.get(), options.fastest.get()).into();
        // With the first option it is somewhere in one height, as in Momentum.
        let wait = height * 5 / i32::from(options.new.get());
        let y = -(random.below(wait as u32) as i32);
        Self { y, speed, letters: [0; LONGEST].map(|_| letter(options, random)), length }
    }

    #[cfg(test)]
    pub const fn at(y: i32, length: usize, speed: i32) -> Self {
        Self { y, speed, letters: [b'A'; LONGEST], length }
    }

    /// Each letter, and where its foot is.
    pub fn letters(&self) -> impl Iterator<Item = (u8, i32)> + '_ {
        let feet = (0..).map(|at| self.y - at * DOWN);
        self.letters[..self.length.min(LONGEST)].iter().copied().zip(feet)
    }

    /// Falls, and says whether something of it is still to be seen.
    pub fn falls(&mut self, height: i32) -> bool {
        self.y += self.speed;
        self.y - self.length as i32 * DOWN <= height
    }

    pub fn step(&mut self, options: &Options, height: i32, random: &mut Random) {
        if !self.falls(height) {
            *self = Self::new(options, height, random);
        }
        for at in 0..self.letters.len() {
            if random.below(CHANGES) == 0 {
                self.letters[at] = letter(options, random);
            }
        }
    }

    /// Other letters, as soon as the person chose others.
    pub fn renew(&mut self, options: &Options, random: &mut Random) {
        self.letters = self.letters.map(|_| letter(options, random));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Momentum's app draws, by the feet of its letters, until the column begins again.
    #[test]
    fn a_column_falls_as_in_momentum() {
        let golden = oxiflipper_golden::open("apps/fmatrix");
        for case in golden.cases().iter().filter(|case| case.find("frames").is_some()) {
            let number = |name| case.get(name).parse::<i32>().expect("a number");
            let mut column = Column::at(number("y"), number("length") as usize, number("speed"));
            for (at, frame) in case.get("frames").split(" / ").enumerate() {
                let feet = column.letters().map(|(_, y)| y).filter(|y| (0..64).contains(y));
                let feet = feet.map(|y| y.to_string()).collect::<Vec<_>>().join(" ");
                assert_eq!(feet, if frame == "-" { "" } else { frame }, "{}, step {at}", case.name());
                column.falls(64);
            }
            assert!(!Column { y: column.y - column.speed, ..column }.falls(64), "{}", case.name());
        }
    }

    #[test]
    fn the_letters_are_those_of_momentum() {
        let golden = oxiflipper_golden::open("apps/fmatrix");
        for case in golden.cases().iter().filter(|case| case.find("pool").is_some()) {
            let is_on = |name| case.get(name) == "1";
            let options = Options {
                capitals: is_on("capitals"),
                small: is_on("small"),
                numbers: is_on("numbers"),
                symbols: is_on("symbols"),
                ..Options::FIRST
            };
            assert_eq!(pool(&options).collect::<Vec<_>>(), case.get("pool").as_bytes(), "{}", case.name());
        }
    }
}
