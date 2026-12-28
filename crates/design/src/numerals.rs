// SPDX-License-Identifier: GPL-3.0-only

//! Large digits, for the one number a screen is about.

use crate::{
    Drawing,
    canvas::{Area, Canvas},
    drawing,
    frame::{Fit, Ink},
    letters::{Align, only_letters},
    theme::{Face, Room},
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
        // Before a number that is only about right.
        '~' => numeral![
            "......."
            "......."
            "......."
            "......."
            "......."
            ".##..##"
            "#######"
            "##..##."
            "......."
            "......."
            "......."
            "......."
            "......."
            "......."
        ],
        // Between two groups of digits.
        '/' => numeral![
            "......#"
            ".....##"
            ".....##"
            "....##."
            "....##."
            "...##.."
            "...##.."
            "..##..."
            "..##..."
            ".##...."
            ".##...."
            "##....."
            "##....."
            "#......"
        ],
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
        '%' => numeral![
            "##...##"
            "##...##"
            "##..##."
            "....##."
            "...##.."
            "...##.."
            "...##.."
            "..##..."
            "..##..."
            "..##..."
            ".##...."
            ".##..##"
            "##...##"
            "##...##"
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

/// How wide each one is with the gap after it, by its code up to that of "°", which is the last one that there is.
static WIDTHS: [u8; '°' as usize + 1] = {
    let mut widths = [0; '°' as usize + 1];
    let mut code = 0;
    while code < widths.len() {
        if let Some(drawing) = numeral(code as u8 as char) {
            widths[code] = (drawing.width() + GAP) as u8;
        }
        code += 1;
    }
    widths
};

pub fn numerals_width(text: &str) -> i32 {
    let width_of = |letter: char| WIDTHS.get(letter as usize).map_or(0, |width| i32::from(*width));
    only_letters(text).map(width_of).sum::<i32>().max(GAP) - GAP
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
    /// For a number that stays on one line.
    pub fn on_a_line(text: &str, width: i32, height: i32) -> Self {
        let (wide, tall) = Self::Double.of(text);
        if wide <= width && tall <= height { Self::Double } else { Self::Plain }
    }

    /// How many times as large as [`Self::Plain`] a digit is.
    pub const fn times(self) -> i32 {
        if let Self::Plain = self { 1 } else { 2 }
    }

    pub fn for_room(text: &str, width: i32, height: i32) -> Self {
        let fits = |size: &Self| {
            let (wide, tall) = size.of(text);
            wide <= width && tall <= height
        };
        // Three groups in a column are no number any more.
        let is_pair = text.bytes().filter(|byte| PARTS.contains(&(*byte).into())).count() == 1;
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
            if canvas.write_double_in_theme(text, width, y) {
                return;
            }
            let mut left = (width - 2 * numerals_width(text)) / 2;
            for drawing in only_letters(text).map(numeral) {
                let Some(drawing) = drawing else {
                    canvas.worsen(Fit::Broken);
                    continue;
                };
                if left < canvas.width() {
                    canvas.draw_large(drawing, left, y);
                }
                left += 2 * (drawing.width() + GAP);
            }
        };
        match size {
            Size::Plain => self.write_numerals_within(text, (width - numerals_width(text)) / 2, y, width),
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
        self.write_numerals_within(text, x, y, 0);
    }

    /// The same for digits that are alone in the middle of a place, which has this much room for wider ones.
    pub(crate) fn write_numerals_within(&mut self, text: &str, x: i32, y: i32, room: i32) {
        if self.fits_in_theme(only_letters(text), Face::Numerals, i32::MAX) {
            let own = numerals_width(text);
            let room = Room { x: x + own / 2, align: Align::Center, top: y, own, most: room.max(own) };
            if self.write_in_theme(only_letters(text), Face::Numerals, room) {
                return;
            }
        }
        let mut left = x;
        let sight = self.columns_in_sight();
        for character in only_letters(text) {
            let Some(drawing) = numeral(character) else {
                self.worsen(Fit::Broken);
                continue;
            };
            if left < sight.end && left + drawing.width() > sight.start {
                self.draw_letter(drawing, left, y);
            } else {
                // Each of its dots is lost, and so are all that come after it.
                self.worsen(Fit::Broken);
                if left >= sight.end {
                    return;
                }
            }
            left += drawing.width() + GAP;
        }
    }

    /// A number in one of the sizes of one line, hollow: a line around each of its digits. The lines of two of them are
    /// one. They are ours with every theme, because nobody knows the form of others.
    pub(crate) fn outline_number(&mut self, text: &str, size: Size, x: i32, y: i32) {
        let times = size.times();
        let is_whole = text.chars().all(|character| numeral(character).is_some());
        if !is_whole || x < 0 || x + times * numerals_width(text) > self.width() {
            self.worsen(Fit::Broken);
        }
        for ink in [Ink::Dark, Ink::Clear] {
            let mut left = x;
            for drawing in text.chars().filter_map(numeral) {
                for (column, row) in drawing.dots() {
                    let dot = Area::new(left + times * column, y + times * row, times, times);
                    if ink == Ink::Dark {
                        self.fill(dot.inset(-1, 0), ink);
                        self.fill(dot.inset(0, -1), ink);
                    } else {
                        self.fill(dot, ink);
                    }
                }
                left += times * (drawing.width() + GAP);
            }
        }
    }
}
