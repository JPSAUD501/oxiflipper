// SPDX-License-Identifier: GPL-3.0-only

//! Large digits, for the one number a screen is about.

use oxiflipper_quick::{PART, Sums, code, sums};

use crate::{
    Drawing,
    canvas::{Area, Canvas},
    drawing,
    frame::{Fit, Ink},
    letters::Align,
    theme::{Face, Room},
};

pub const NUMERAL_HEIGHT: i32 = 14;
const GAP: i32 = 2;

macro_rules! numeral {
    ($($row:literal)+) => { const { &drawing!($($row)+) } };
}

/// The digits, and what goes before, between and after them. Nothing else has a large form.
pub(crate) const fn numeral(character: char) -> Option<&'static Drawing<'static>> {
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

/// The form of each character that has one.
fn forms(text: &str) -> impl Iterator<Item = &'static Drawing<'static>> {
    #[inline(never)]
    fn next(text: &[u8], at: &mut usize) -> Option<&'static Drawing<'static>> {
        while let Some((code, next)) = code(text, *at) {
            *at = next;
            if let Some(form) = char::from_u32(code).and_then(numeral) {
                return Some(form);
            }
        }
        None
    }
    let mut at = 0;
    core::iter::from_fn(move || next(text.as_bytes(), &mut at))
}

/// How wide each one is with the gap after it, by its code up to that of "°", which is the last one that there is.
static WIDTHS: [u8; '°' as usize + 1] = {
    let mut widths = [0; '°' as usize + 1];
    let mut code = 0;
    while code < widths.len() {
        if let Some(drawing) = numeral(code as u8 as char) {
            widths[code] = (drawing.width() + GAP) as u8 | if matches!(code as u8, b':' | b' ') { PART } else { 0 };
        }
        code += 1;
    }
    widths
};

/// The same without the gap after the last one.
const fn without_gap(width: i32) -> i32 {
    if width > GAP { width - GAP } else { 0 }
}

pub fn numerals_width(text: &str) -> i32 {
    Numerals::of(text).width()
}

/// A number, and how wide it is. Whoever writes it first looks for room, and its digits are counted once for both.
#[derive(Clone, Copy)]
pub(crate) struct Numerals<'a> {
    pub text: &'a str,
    sums: Sums,
}

impl<'a> Numerals<'a> {
    pub fn of(text: &'a str) -> Self {
        Self { text, sums: sums(text.as_bytes(), &WIDTHS) }
    }

    pub const fn width(&self) -> i32 {
        without_gap(self.sums.whole)
    }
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
    pub const fn on_a_line(number: &Numerals<'_>, width: i32, height: i32) -> Self {
        let (wide, tall) = Self::Double.of(number);
        if wide <= width && tall <= height { Self::Double } else { Self::Plain }
    }

    /// How many times as large as [`Self::Plain`] a digit is.
    pub const fn times(self) -> i32 {
        if let Self::Plain = self { 1 } else { 2 }
    }

    pub fn for_room(number: &Numerals<'_>, width: i32, height: i32) -> Self {
        let fits = |size: Self| {
            let (wide, tall) = size.of(number);
            wide <= width && tall <= height
        };
        if fits(Self::Double) {
            Self::Double
        // Three groups in a column are no number any more.
        } else if number.sums.parts == 2 && fits(Self::Stacked) {
            Self::Stacked
        } else {
            Self::Plain
        }
    }

    /// How wide and how tall the number is.
    pub const fn of(self, number: &Numerals<'_>) -> (i32, i32) {
        match self {
            Self::Plain => (number.width(), NUMERAL_HEIGHT),
            Self::Double => (2 * number.width(), 2 * NUMERAL_HEIGHT),
            Self::Stacked => (2 * without_gap(number.sums.widest), 4 * NUMERAL_HEIGHT + 2 * GAP),
        }
    }
}

impl Canvas<'_> {
    /// Writes a number in this size, around the middle of a place as wide as this one.
    pub(crate) fn write_number(&mut self, number: &Numerals<'_>, size: Size, width: i32, y: i32) {
        match size {
            Size::Plain => self.write_numerals_within(number, (width - number.width()) / 2, y, width),
            Size::Double => self.write_double(number, width, y),
            Size::Stacked => {
                for (part, row) in number.text.split(PARTS).zip(0..) {
                    self.write_double(&Numerals::of(part), width, y + row * 2 * (NUMERAL_HEIGHT + GAP));
                }
            }
        }
    }

    fn write_double(&mut self, number: &Numerals<'_>, width: i32, y: i32) {
        if self.write_double_in_theme(number.text, width, y) {
            return;
        }
        if number.sums.has_unknown {
            self.worsen(Fit::Broken);
        }
        let mut left = (width - 2 * number.width()) / 2;
        let end = (left + 2 * number.sums.whole).min(self.width());
        for drawing in forms(number.text) {
            if left >= end {
                break;
            }
            self.draw_large(drawing, left, y);
            left += 2 * (drawing.width() + GAP);
        }
    }

    /// The same as [`Self::write_numerals`] for digits that are alone in the middle of a place, which has this much room
    /// for wider ones.
    pub(crate) fn write_numerals_within(&mut self, number: &Numerals<'_>, x: i32, y: i32, room: i32) {
        let text = number.text;
        if self.fits_in_theme([text.as_bytes(), b""], Face::Numerals, i32::MAX) {
            let own = number.width();
            let room = Room { x: x + own / 2, align: Align::Center, top: y, own, most: room.max(own) };
            if self.write_in_theme([text.as_bytes(), b""], Face::Numerals, room) {
                return;
            }
        }
        let sight = self.columns_in_sight();
        let (mut left, end) = (x, x + number.sums.whole);
        let mut is_lost = number.sums.has_unknown;
        for drawing in forms(text) {
            // What comes after the last one with a form can be long.
            if left >= end {
                break;
            }
            if left >= sight.end {
                is_lost = true;
                break;
            }
            if left + drawing.width() > sight.start {
                self.draw_letter(drawing, left, y);
            } else {
                is_lost = true;
            }
            left += drawing.width() + GAP;
        }
        if is_lost {
            self.worsen(Fit::Broken);
        }
    }

    /// A number in one of the sizes of one line, hollow: a line around each of its digits. The lines of two of them are
    /// one. They are ours with every theme, because nobody knows the form of others.
    pub(crate) fn outline_number(&mut self, number: &Numerals<'_>, size: Size, x: i32, y: i32) {
        let times = size.times();
        if number.sums.has_unknown || x < 0 || x + times * number.width() > self.width() {
            self.worsen(Fit::Broken);
        }
        for ink in [Ink::Dark, Ink::Clear] {
            let mut left = x;
            for drawing in forms(number.text) {
                for at in 0..drawing.width() * drawing.height() {
                    let (column, row) = (at % drawing.width(), at / drawing.width());
                    if drawing.is_dark(column, row) {
                        let dot = Area::new(left + times * column, y + times * row, times, times);
                        let around = if ink == Ink::Dark { 1 } else { 0 };
                        self.fill(dot.inset(-around, 0), ink);
                        self.fill(dot.inset(0, -around), ink);
                    }
                }
                left += times * (drawing.width() + GAP);
            }
        }
    }
}
