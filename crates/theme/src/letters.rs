// SPDX-License-Identifier: GPL-3.0-only

//! How a letter of a font comes to stand in a line of ours.

use oxiflipper_design::theme::{Alphabet, Face, Form};
use oxiflipper_packs::{FontStart, Glyph, Letters};

/// What stands where, in a font whose letters come one after the other.
#[derive(Clone, Copy)]
pub(crate) struct Fit {
    face: Face,
    /// The row that its letters stand on.
    foot: i32,
}

/// The columns of a letter, each with the top dot in the lowest bit.
pub(crate) struct Columns {
    dots: [u16; Alphabet::WIDEST],
    count: usize,
}

impl Columns {
    pub fn dots(&self) -> &[u16] {
        &self.dots[..self.count]
    }

    /// Those that it has dots in.
    pub fn rows(&self) -> u16 {
        self.dots().iter().fold(0, |rows, dots| rows | dots)
    }

    pub fn form(&self) -> Form {
        Form::of(self.rows())
    }

    /// How many it takes in an [`Alphabet`].
    pub fn bytes(&self) -> u16 {
        (self.count * self.form().bytes()) as u16
    }
}

/// The best place for the letters of a font, found by a look at all of them.
///
/// Letters stand where ours do, or a row lower when more of them have room that way: a font can have tall capitals and
/// short tails. Large digits stand alone, so they get as much air above as below.
pub(crate) enum Search {
    Line { face: Face, fits: [u16; 2] },
    Numerals { foot: Option<i32> },
}

pub(crate) const fn face(letters: Letters) -> Face {
    match letters {
        Letters::Bold => Face::Bold,
        Letters::Regular => Face::Regular,
        Letters::Keyboard => Face::Keys,
        Letters::Numerals => Face::Numerals,
        Letters::Percent => Face::Percent,
    }
}

impl Search {
    pub const fn new(face: Face) -> Self {
        match face {
            Face::Numerals => Self::Numerals { foot: None },
            face => Self::Line { face, fits: [0; 2] },
        }
    }

    const fn lines(face: Face) -> [Fit; 2] {
        let foot = face.foot() as i32;
        [Fit { face, foot }, Fit { face, foot: foot + 1 }]
    }

    pub fn see(&mut self, code: u8, glyph: &Glyph<'_>) {
        match self {
            Self::Line { face, fits } => {
                for (fits, fit) in fits.iter_mut().zip(Self::lines(*face)) {
                    *fits += u16::from(fit.columns(code, glyph).is_some());
                }
            }
            Self::Numerals { foot } if code == b'0' => {
                let (rows, tall) = (i32::from(Face::Numerals.rows()), i32::from(glyph.height));
                *foot = Some((rows - tall) / 2 + tall - 1 + i32::from(glyph.bottom));
            }
            Self::Numerals { .. } => {}
        }
    }

    /// There is none for large digits without a "0".
    pub fn best(self) -> Option<Fit> {
        match self {
            Self::Line { face, fits: [first, second] } => Some(Self::lines(face)[usize::from(second > first)]),
            Self::Numerals { foot } => foot.map(|foot| Fit { face: Face::Numerals, foot }),
        }
    }
}

impl Fit {
    /// None for a letter that we never write there, or that has no room: then ours stands there, with all of its text.
    pub fn columns(&self, code: u8, glyph: &Glyph<'_>) -> Option<Columns> {
        if code < Alphabet::FIRST || !self.face.writes(char::from(code)) {
            return None;
        }
        let (width, height) = (usize::from(glyph.width), i32::from(glyph.height));
        let has_dots = width > 0 && height > 0;
        // One that starts before its place would lie on the letter before it.
        let left = usize::from(glyph.left.max(0).unsigned_abs());
        let top = self.foot - i32::from(glyph.bottom) - height + 1;
        if has_dots && (top < 0 || top + height > i32::from(self.face.rows())) {
            return None;
        }
        let count = usize::from(glyph.advance.max(0).unsigned_abs()).max(if has_dots { left + width } else { 0 });
        if !(1..=Alphabet::WIDEST).contains(&count) {
            return None;
        }
        let mut dots = [0; Alphabet::WIDEST];
        if has_dots {
            glyph.runs(|x, y, length| {
                for column in dots.iter_mut().skip(left + usize::from(x)).take(length.into()) {
                    *column |= 1 << (top + i32::from(y));
                }
            });
        }
        Some(Columns { dots, count })
    }
}

/// How long a letter can be in the file, with the end after the last one.
pub(crate) const LONGEST: usize = FontStart::LONGEST_LETTER + 2;
