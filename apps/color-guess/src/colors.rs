// SPDX-License-Identifier: GPL-3.0-only

//! The colors that are asked for, and how close a guess is to one.

use oxiflipper_design::Key;
use oxiflipper_kit::Random;

/// Six digits, from the first one of the red to the last one of the blue.
pub type Digits = [u8; 6];

pub struct Guess {
    pub digits: Digits,
    /// The digit that Up and Down change.
    pub at: usize,
}

impl Guess {
    pub fn of(color: u32) -> Self {
        Self { digits: core::array::from_fn(|at| (color >> (20 - 4 * at) & 0xF) as u8), at: 0 }
    }

    /// Whether a digit is another one now.
    pub fn touch(&mut self, key: Key) -> bool {
        let count = self.digits.len();
        match key {
            Key::Left => self.at = (self.at + count - 1) % count,
            Key::Right => self.at = (self.at + 1) % count,
            Key::Up => self.digits[self.at] = (self.digits[self.at] + 1) % 16,
            Key::Down => self.digits[self.at] = (self.digits[self.at] + 15) % 16,
            Key::Ok | Key::Back => {}
        }
        matches!(key, Key::Up | Key::Down)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Easy,
    Normal,
    Hard,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::Easy, Self::Normal, Self::Hard];

    const fn colors(self) -> &'static [u32] {
        match self {
            Self::Easy => &EASY,
            Self::Normal => &NORMAL,
            Self::Hard => &HARD,
        }
    }

    /// One of them, and not the one from before.
    pub fn color(self, before: u32, random: &mut Random) -> u32 {
        let colors = self.colors();
        let at = random.below(colors.len() as u32) as usize;
        if colors[at] == before { colors[(at + 1) % colors.len()] } else { colors[at] }
    }
}

pub fn color(digits: &Digits) -> u32 {
    digits.iter().fold(0, |color, digit| color << 4 | u32::from(*digit))
}

/// How far two colors are from each other: the sum of the distances of their red, green and blue.
pub fn distance(one: u32, other: u32) -> u32 {
    one.to_be_bytes().into_iter().zip(other.to_be_bytes()).map(|(one, other)| u32::from(one.abs_diff(other))).sum()
}

/// The same from 0 to 100, as Momentum shows it. Only the color itself is at 100.
pub fn closeness(distance: u32) -> u32 {
    const FURTHEST: u32 = 3 * 255;
    let left = FURTHEST - distance.min(FURTHEST);
    let rounded = (200 * left + FURTHEST) / (2 * FURTHEST);
    if distance > 0 { rounded.min(99) } else { rounded }
}

/// Those of Leedave's Color Guess.
const EASY: [u32; 24] = [
    0xff_00_00, 0x00_ff_00, 0x00_00_ff, 0xff_ff_00, 0xff_00_ff, 0x00_ff_ff, 0xff_ff_ff, 0x50_00_00, 0x00_50_00,
    0x00_00_50, 0x50_50_00, 0x50_00_50, 0x00_50_50, 0x50_50_50, 0x00_00_c0, 0x01_01_01, 0xcc_cc_cc, 0xcc_00_cc,
    0x00_cc_cc, 0xcc_cc_00, 0xcc_00_00, 0x00_cc_00, 0x00_00_cc, 0x00_00_00,
];

/// The same.
const NORMAL: [u32; 30] = [
    0xa0_4a_00, 0x30_80_30, 0xc0_30_30, 0x00_e0_90, 0x00_00_ad, 0xaf_00_af, 0xbb_30_30, 0xcc_cc_00, 0xcc_80_00,
    0x00_80_f0, 0x00_90_20, 0x90_20_50, 0xbc_00_ff, 0xff_6a_00, 0xc5_c5_c5, 0xaf_af_c0, 0xce_ce_00, 0xcf_65_00,
    0x2b_2b_00, 0x55_ee_11, 0xff_33_ff, 0x22_66_ff, 0x53_00_53, 0x33_99_ff, 0xff_00_33, 0x99_ff_22, 0xab_00_ab,
    0x55_ff_55, 0x99_99_ff, 0xe5_00_e5,
];

/// The same.
const HARD: [u32; 33] = [
    0x94_27_5d, 0xb4_f7_3e, 0xc8_33_fd, 0x81_3f_00, 0xb7_7b_51, 0xe2_b7_39, 0x37_8b_3a, 0x37_3e_8b, 0x8b_37_85,
    0x8b_41_37, 0xff_bd_b5, 0x3a_3a_a7, 0x37_a6_bd, 0xbd_47_37, 0x62_13_08, 0x08_62_38, 0x2d_41_37, 0x71_17_61,
    0xdc_26_bc, 0xdc_26_6e, 0x26_dc_81, 0x8d_45_00, 0xb8_c2_2b, 0x2b_c2_a0, 0x90_64_c1, 0x73_2b_c2, 0x56_10_a3,
    0xa3_10_34, 0xe5_0c_41, 0x6d_00_1a, 0x15_9b_bc, 0x32_bc_15, 0x53_e6_0c,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> u32 {
        u32::from_str_radix(text, 16).expect("a color")
    }

    #[test]
    fn the_levels_have_the_colors_of_momentum() {
        let golden = oxiflipper_golden::open("apps/color-guess");
        for (level, case) in Level::ALL.into_iter().zip(golden.cases()) {
            assert_eq!(level.colors(), case.all("color").map(parsed).collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_guess_is_as_close_as_in_momentum() {
        let golden = oxiflipper_golden::open("apps/color-guess");
        let mut count = 0;
        for case in golden.cases().iter().filter(|case| case.name().starts_with("round")) {
            let wanted = parsed(case.get("color"));
            let (mut guess, mut is_first) = (Guess::of(0), true);
            for line in case.all("key") {
                let parts: Vec<&str> = line.split(' ').collect();
                let [key, now, close, felt] = parts[..] else { panic!("{line}") };
                let key = match key {
                    "u" => Key::Up,
                    "d" => Key::Down,
                    "l" => Key::Left,
                    _ => Key::Right,
                };
                let before = distance(wanted, color(&guess.digits));
                let has_changed = guess.touch(key);
                assert_eq!(color(&guess.digits), parsed(now), "{line}");
                if !has_changed {
                    continue;
                }
                let after = distance(wanted, color(&guess.digits));
                let close: u32 = close.trim_end_matches('%').parse().expect("a number");
                assert_eq!(closeness(after), if after > 0 { close.min(99) } else { close }, "{line}");
                // Momentum compares what it shows, so it misses the smallest steps, and says that the first one is
                // always closer.
                match felt {
                    "found" => assert_eq!(after, 0),
                    "farther" => assert!(after > before, "{line}"),
                    "closer" => assert!(after < before || is_first, "{line}"),
                    _ => assert_eq!(closeness(after), closeness(before), "{line}"),
                }
                (count, is_first) = (count + 1, false);
            }
        }
        assert!(count > 500);
    }
}
