// SPDX-License-Identifier: GPL-3.0-only

//! From the bytes to the dots.

use crate::{Code, Level, WIDEST, side, words::Words};

/// A code while it is drawn.
pub struct Sheet<'c> {
    rows: &'c mut [u64; WIDEST],
    /// The dots that every code of this version has. The mask leaves them alone.
    fixed: [u64; WIDEST],
    side: usize,
}

impl<'c> Sheet<'c> {
    pub fn draw(code: &'c mut Code, version: u8, level: Level, words: &Words) {
        *code = Code { rows: [0; _], side: side(version) };
        let mut sheet = Self { rows: &mut code.rows, fixed: [0; _], side: code.side };
        sheet.draw_patterns(version);
        sheet.draw_format(level, 0);
        sheet.draw_words(words);
        let mut best = (u32::MAX, 0);
        for mask in 0..8 {
            sheet.draw_format(level, mask);
            sheet.turn_over(mask);
            best = best.min((sheet.penalty(), mask));
            sheet.turn_over(mask);
        }
        sheet.draw_format(level, best.1);
        sheet.turn_over(best.1);
    }

    fn set(&mut self, x: usize, y: usize, is_dark: bool) {
        self.rows[y] = self.rows[y] & !(1 << x) | u64::from(is_dark) << x;
    }

    fn fix(&mut self, x: usize, y: usize, is_dark: bool) {
        self.set(x, y, is_dark);
        self.fixed[y] |= 1 << x;
    }

    fn draw_patterns(&mut self, version: u8) {
        let last = self.side - 1;
        for at in 0..self.side {
            self.fix(6, at, at % 2 == 0);
            self.fix(at, 6, at % 2 == 0);
        }
        // Three large squares, each with a clear edge.
        for (x, y) in [(3, 3), (last - 3, 3), (3, last - 3)] {
            for (dx, dy) in (0_usize..81).map(|at| (at % 9, at / 9)) {
                let far = dx.abs_diff(4).max(dy.abs_diff(4));
                let (x, y) = ((x + dx).wrapping_sub(4), (y + dy).wrapping_sub(4));
                if x <= last && y <= last {
                    self.fix(x, y, far != 2 && far != 4);
                }
            }
        }
        // Small ones, where three lines cross as many. With two lines only the last crossing is free.
        let (near, end) = (6, self.side - 7);
        let lines = [near, (near + end) / 2, end];
        for (column, row) in (0..9).map(|at| (at % 3, at / 3)) {
            let is_corner = matches!((column, row), (0, 0) | (0, 2) | (2, 0));
            let is_there = version >= 7 || version >= 2 && column == 2 && row == 2;
            if is_corner || !is_there {
                continue;
            }
            for (dx, dy) in (0_usize..25).map(|at| (at % 5, at / 5)) {
                let far = dx.abs_diff(2).max(dy.abs_diff(2));
                self.fix(lines[column] + dx - 2, lines[row] + dy - 2, far != 1);
            }
        }
        if version >= 7 {
            // It is there twice, with the bits that correct it.
            let bits = u32::from(version) << 12 | remainder(version.into(), 12, 0x1f25);
            for at in 0..18 {
                let is_dark = bits >> at & 1 == 1;
                let (far, near) = (self.side - 11 + at % 3, at / 3);
                self.fix(far, near, is_dark);
                self.fix(near, far, is_dark);
            }
        }
    }

    /// Which level and mask it has, twice.
    fn draw_format(&mut self, level: Level, mask: u32) {
        let level = match level {
            Level::Low => 1,
            Level::Medium => 0,
            Level::Quartile => 3,
            Level::High => 2,
        };
        let data = level << 3 | mask;
        let bits = (data << 10 | remainder(data, 10, 0x537)) ^ 0x5412;
        for at in 0..15 {
            let is_dark = bits >> at & 1 == 1;
            // Around the first corner, over the line of dots that is there.
            match at {
                0..=5 => self.fix(8, at, is_dark),
                6 | 7 => self.fix(8, at + 1, is_dark),
                8 => self.fix(7, 8, is_dark),
                _ => self.fix(14 - at, 8, is_dark),
            }
            // Beside the two others.
            match at {
                0..=7 => self.fix(self.side - 1 - at, 8, is_dark),
                _ => self.fix(8, self.side - 15 + at, is_dark),
            }
        }
        self.fix(8, self.side - 8, true);
    }

    /// Two columns at a time from the right, up and then down.
    fn draw_words(&mut self, words: &Words) {
        let mut at = 0;
        // The column with the line of dots is left out.
        let pairs = (0..self.side).rev().step_by(2).map(|right| if right <= 6 { right.wrapping_sub(1) } else { right });
        for (pair, right) in pairs.take(self.side / 2).enumerate() {
            for step in 0..self.side {
                let y = if pair % 2 == 0 { self.side - 1 - step } else { step };
                for x in [right, right - 1] {
                    if self.fixed[y] >> x & 1 == 0 {
                        self.set(x, y, words.bit(at));
                        at += 1;
                    }
                }
            }
        }
    }

    /// Twice with the same mask gives back what was there.
    fn turn_over(&mut self, mask: u32) {
        for y in 0..self.side {
            // The mask turns over where this is zero.
            let left = |x: usize| match mask {
                0 => (x + y) % 2,
                1 => y % 2,
                2 => x % 3,
                3 => (x + y) % 3,
                4 => (x / 3 + y / 2) % 2,
                5 => x * y % 2 + x * y % 3,
                6 => (x * y % 2 + x * y % 3) % 2,
                _ => ((x + y) % 2 + x * y % 3) % 2,
            };
            let row = (0..self.side).filter(|x| left(*x) == 0).fold(0, |row, x| row | 1 << x);
            self.rows[y] ^= row & !self.fixed[y];
        }
    }

    /// How hard it may be to read: long runs, plain squares, what looks like a corner, and too much of one color.
    fn penalty(&self) -> u32 {
        let is_dark = |x: usize, y: usize| self.rows[y] >> x & 1 == 1;
        let mut sum = 0;
        for line in 0..self.side {
            sum += line_penalty(self.side, |at| is_dark(at, line));
            sum += line_penalty(self.side, |at| is_dark(line, at));
        }
        let inside = (1 << (self.side - 1)) - 1;
        for pair in self.rows[..self.side].windows(2) {
            let (one, other) = (pair[0], pair[1]);
            let same = !(one ^ other) & !(one ^ one >> 1) & !(other ^ other >> 1);
            sum += 3 * (same & inside).count_ones();
        }
        let dark = self.rows[..self.side].iter().map(|row| row.count_ones()).sum::<u32>();
        // Each 5% away from the half, beyond the first.
        let all = (self.side * self.side) as u32;
        let away = (20 * dark).abs_diff(10 * all);
        sum + 10 * away.div_ceil(all).saturating_sub(1)
    }
}

fn line_penalty(side: usize, is_dark: impl Fn(usize) -> bool) -> u32 {
    let (mut sum, mut run, mut last) = (0, 0, 0_u32);
    for at in 0..side {
        let dot = u32::from(is_dark(at));
        run = if at > 0 && last & 1 == dot { run + 1 } else { 1 };
        sum += match run {
            5 => 3,
            6.. => 1,
            _ => 0,
        };
        last = (last << 1 | dot) & 0x7ff;
        // A corner with four clear dots on one side.
        if at >= 10 && (last == 0x05d || last == 0x5d0) {
            sum += 40;
        }
    }
    sum
}

/// What is left of these bits, with as many zeros after them, when divided by the polynomial.
fn remainder(data: u32, zeros: u32, polynomial: u32) -> u32 {
    (0..zeros).fold(data, |rest, _| (rest << 1) ^ ((rest >> (zeros - 1) & 1) * polynomial))
}
