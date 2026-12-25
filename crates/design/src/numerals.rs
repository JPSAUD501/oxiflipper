// SPDX-License-Identifier: GPL-3.0-only

//! Large digits, for the one number a screen is about.

use crate::{Drawing, canvas::Canvas, drawing, frame::Fit};

pub const NUMERAL_HEIGHT: i32 = 14;
const GAP: i32 = 2;

macro_rules! numeral {
    ($($row:literal)+) => { const { &drawing!($($row)+) } };
}

/// The digits, and what goes between and after them. Nothing else has a large form.
const fn numeral(character: char) -> Option<&'static Drawing<'static>> {
    Some(match character {
        '0' => numeral![
            ".#####."
            "#######"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "#######"
            ".#####."
        ],
        '1' => numeral![
            "...##.."
            "..###.."
            ".####.."
            ".####.."
            "...##.."
            "...##.."
            "...##.."
            "...##.."
            "...##.."
            "...##.."
            "...##.."
            "...##.."
            ".######"
            ".######"
        ],
        '2' => numeral![
            ".#####."
            "#######"
            "##...##"
            ".....##"
            ".....##"
            ".....##"
            "....###"
            "...###."
            "..###.."
            ".###..."
            "###...."
            "##....."
            "#######"
            "#######"
        ],
        '3' => numeral![
            ".#####."
            "#######"
            "##...##"
            ".....##"
            ".....##"
            "..####."
            "..####."
            ".....##"
            ".....##"
            ".....##"
            ".....##"
            "##...##"
            "#######"
            ".#####."
        ],
        '4' => numeral![
            "....###"
            "...####"
            "...####"
            "..##.##"
            "..##.##"
            ".##..##"
            ".##..##"
            "##...##"
            "##...##"
            "#######"
            "#######"
            ".....##"
            ".....##"
            ".....##"
        ],
        '5' => numeral![
            "#######"
            "#######"
            "##....."
            "##....."
            "##....."
            "######."
            "#######"
            ".....##"
            ".....##"
            ".....##"
            ".....##"
            "##...##"
            "#######"
            ".#####."
        ],
        '6' => numeral![
            ".#####."
            "#######"
            "##...##"
            "##....."
            "##....."
            "######."
            "#######"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "#######"
            ".#####."
        ],
        '7' => numeral![
            "#######"
            "#######"
            ".....##"
            ".....##"
            "....##."
            "....##."
            "....##."
            "...##.."
            "...##.."
            "...##.."
            "..##..."
            "..##..."
            "..##..."
            "..##..."
        ],
        '8' => numeral![
            ".#####."
            "#######"
            "##...##"
            "##...##"
            "##...##"
            ".#####."
            ".#####."
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "#######"
            ".#####."
        ],
        '9' => numeral![
            ".#####."
            "#######"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "##...##"
            "#######"
            ".######"
            ".....##"
            ".....##"
            "##...##"
            "#######"
            ".#####."
        ],
        ':' => numeral![
            ".."
            ".."
            ".."
            ".."
            "##"
            "##"
            ".."
            ".."
            ".."
            "##"
            "##"
            ".."
            ".."
            ".."
        ],
        '.' => numeral![
            ".."
            ".."
            ".."
            ".."
            ".."
            ".."
            ".."
            ".."
            ".."
            ".."
            ".."
            ".."
            "##"
            "##"
        ],
        // The decimal sign of most languages, Portuguese among them.
        ',' => numeral![
            "..."
            "..."
            "..."
            "..."
            "..."
            "..."
            "..."
            "..."
            "..."
            "..."
            ".##"
            ".##"
            ".##"
            "##."
        ],
        '-' => numeral![
            "....."
            "....."
            "....."
            "....."
            "....."
            "....."
            "#####"
            "#####"
            "....."
            "....."
            "....."
            "....."
            "....."
            "....."
        ],
        '°' => numeral![
            ".###."
            "##.##"
            "##.##"
            ".###."
            "....."
            "....."
            "....."
            "....."
            "....."
            "....."
            "....."
            "....."
            "....."
            "....."
        ],
        _ => return None,
    })
}

pub fn numerals_width(text: &str) -> i32 {
    text.chars().filter_map(numeral).map(|drawing| drawing.width() + GAP).sum::<i32>().max(GAP) - GAP
}

impl Canvas<'_> {
    /// Writes the digits from this corner. A character with no large form is left out, and breaks the picture.
    pub fn write_numerals(&mut self, text: &str, x: i32, y: i32) {
        let mut left = x;
        let sight = self.columns_in_sight();
        for character in text.chars() {
            let Some(drawing) = numeral(character) else {
                self.worsen(Fit::Broken);
                continue;
            };
            if left < sight.end && left + drawing.width() > sight.start {
                drawing.dots().for_each(|(column, row)| self.letter_dot(left + column, y + row));
            } else {
                // Each of its dots is lost.
                self.worsen(Fit::Broken);
            }
            left += drawing.width() + GAP;
        }
    }
}
