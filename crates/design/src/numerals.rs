// SPDX-License-Identifier: GPL-3.0-only

//! Large digits, for the one number a screen is about.

use crate::{
    Drawing,
    canvas::{Area, Canvas},
    drawing,
    frame::{Fit, Ink},
};

pub const NUMERAL_HEIGHT: i32 = 14;
const GAP: i32 = 2;

macro_rules! numeral {
    ($($row:literal)+) => { const { &drawing!($($row)+) } };
}

/// The digits, and what goes before, between and after them. Nothing else has a large form.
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
        // As wide as each other, so that nothing moves as one takes the place of the other.
        '-' => numeral![
            "......"
            "......"
            "......"
            "......"
            "......"
            "......"
            "######"
            "######"
            "......"
            "......"
            "......"
            "......"
            "......"
            "......"
        ],
        '+' => numeral![
            "......"
            "......"
            "......"
            "......"
            "..##.."
            "..##.."
            "######"
            "######"
            "..##.."
            "..##.."
            "......"
            "......"
            "......"
            "......"
        ],
        // Between two groups of digits.
        ' ' => numeral![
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

/// One number over the words of a screen, as large as there is room for: at twice the size when it can be. When the
/// display is too narrow for that, what is on both sides of the ":" or the space goes one over the other, as the hours
/// and the minutes of a clock on a wall.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    Plain,
    Double,
    Stacked,
}

const PARTS: [char; 2] = [':', ' '];

impl Size {
    pub fn for_room(text: &str, width: i32, height: i32) -> Self {
        let fits = |size: &Self| {
            let (wide, tall) = size.of(text);
            wide <= width && tall <= height
        };
        // Three groups in a column are no number any more.
        let is_pair = text.matches(PARTS).count() == 1;
        let all = [Self::Double, Self::Stacked].into_iter().filter(|size| is_pair || *size != Self::Stacked);
        all.into_iter().find(fits).unwrap_or(Self::Plain)
    }

    /// How wide and how tall the number is.
    pub fn of(self, text: &str) -> (i32, i32) {
        match self {
            Self::Plain => (numerals_width(text), NUMERAL_HEIGHT),
            Self::Double => (2 * numerals_width(text), 2 * NUMERAL_HEIGHT),
            Self::Stacked => {
                let widest = text.split(PARTS).map(numerals_width).max().unwrap_or(0);
                (2 * widest, 4 * NUMERAL_HEIGHT + 2 * GAP)
            }
        }
    }
}

impl Canvas<'_> {
    /// Writes a number in this size, around the middle of a place as wide as this one.
    pub(crate) fn write_number(&mut self, text: &str, size: Size, width: i32, y: i32) {
        let large = |canvas: &mut Self, text: &str, y| {
            let mut left = (width - 2 * numerals_width(text)) / 2;
            for drawing in text.chars().map(numeral) {
                let Some(drawing) = drawing else {
                    canvas.worsen(Fit::Broken);
                    continue;
                };
                canvas.draw_large(drawing, left, y);
                left += 2 * (drawing.width() + GAP);
            }
        };
        match size {
            Size::Plain => self.write_numerals(text, (width - numerals_width(text)) / 2, y),
            Size::Double => large(self, text, y),
            Size::Stacked => {
                for (part, row) in text.split(PARTS).zip(0..) {
                    large(self, part, y + row * 2 * (NUMERAL_HEIGHT + GAP));
                }
            }
        }
    }

    /// Writes the digits from this corner. A character with no large form is left out, and breaks the picture.
    pub fn write_numerals(&mut self, text: &str, x: i32, y: i32) {
        let mut left = x;
        for character in text.chars() {
            let Some(drawing) = numeral(character) else {
                self.worsen(Fit::Broken);
                continue;
            };
            drawing.dots().for_each(|(column, row)| self.letter_dot(left + column, y + row));
            left += drawing.width() + GAP;
        }
    }

    /// The same digits in the same place, hollow: a line around each of them. The lines of two of them are one.
    pub(crate) fn outline_numerals(&mut self, text: &str, x: i32, y: i32) {
        self.write_numerals(text, x, y);
        for ink in [Ink::Dark, Ink::Clear] {
            let mut left = x;
            for drawing in text.chars().filter_map(numeral) {
                for (column, row) in drawing.dots() {
                    let (x, y) = (left + column, y + row);
                    if ink == Ink::Dark {
                        self.fill(Area::new(x - 1, y, 3, 1), ink);
                        self.fill(Area::new(x, y - 1, 1, 3), ink);
                    } else {
                        self.dot(x, y, ink);
                    }
                }
                left += drawing.width() + GAP;
            }
        }
    }
}
