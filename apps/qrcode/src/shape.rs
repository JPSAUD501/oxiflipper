// SPDX-License-Identifier: GPL-3.0-only

//! Which code a text gets, when there is more than one that it fits in.

use oxiflipper_qr::{Code, LAST, Level, Mode};

/// What a file or a person asked for. Whatever is not there is chosen.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Wish {
    pub mode: Option<Mode>,
    pub version: Option<u8>,
    pub level: Option<Level>,
}

/// A code that the text fits in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shape {
    pub mode: Mode,
    pub version: u8,
    pub level: Level,
}

/// What can be chosen for it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Mode,
    Version,
    Level,
}

impl Shape {
    /// The closest one to what is wanted, and for the rest the one with the largest dots, and then the one that reads
    /// best when it is dirty. None when the text is too long for all of them.
    pub fn of(text: &[u8], wish: Wish) -> Option<Self> {
        let least = Mode::of(text);
        let mode = wish.mode.map_or(least, |mode| mode.max(least));
        let mode = modes(text).filter(|other| *other <= mode).last()?;
        let first = versions(text, mode).next()?;
        // As in Momentum, a version that there is no room for on the display is as good as none.
        let version = wish.version.filter(|version| *version <= LAST).map_or(first, |version| version.max(first));
        let most = levels(text, mode, version).last()?;
        Some(Self { mode, version, level: wish.level.map_or(most, |level| level.min(most)) })
    }

    /// The next one that differs in this part, or the one before. After the last comes the first. What is chosen for
    /// the other parts stays, as far as the text still fits.
    pub fn step(self, text: &[u8], part: Part, is_back: bool) -> Self {
        let wish = match part {
            // Another way to pack it has other versions, and the smallest of them is the best again.
            Part::Mode => Wish { mode: next(modes(text), self.mode, is_back), ..Wish::default() },
            Part::Version => Wish {
                mode: Some(self.mode),
                version: next(versions(text, self.mode), self.version, is_back),
                level: Some(self.level),
            },
            Part::Level => Wish {
                mode: Some(self.mode),
                version: Some(self.version),
                level: next(levels(text, self.mode, self.version), self.level, is_back),
            },
        };
        Self::of(text, wish).unwrap_or(self)
    }

    pub fn code(self, text: &[u8]) -> Option<Code> {
        Code::new(text, self.mode, self.version, self.level)
    }
}

fn modes(text: &[u8]) -> impl Iterator<Item = Mode> + Clone {
    let fits = |mode: &Mode| mode.takes(text) && Level::Low.fits(*mode, LAST, text.len());
    Mode::ALL.into_iter().filter(fits)
}

fn versions(text: &[u8], mode: Mode) -> impl Iterator<Item = u8> + Clone {
    (1..=LAST).filter(move |version| Level::Low.fits(mode, *version, text.len()))
}

fn levels(text: &[u8], mode: Mode, version: u8) -> impl Iterator<Item = Level> + Clone {
    Level::ALL.into_iter().filter(move |level| level.fits(mode, version, text.len()))
}

fn next<T: Copy + PartialEq>(all: impl Iterator<Item = T> + Clone, now: T, is_back: bool) -> Option<T> {
    let last = all.clone().last();
    if is_back {
        all.take_while(|other| *other != now).last().or(last)
    } else {
        let mut after = all.clone().skip_while(|other| *other != now).skip(1);
        after.next().or_else(|| all.clone().next())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_gets_the_largest_dots_and_then_the_best_correction() {
        let shape = |text: &[u8], wish| Shape::of(text, wish).map(|shape| (shape.mode, shape.version, shape.level));
        let any = Wish::default();
        assert_eq!(shape(b"7", any), Some((Mode::Numbers, 1, Level::High)));
        // 17 letters only fit in the first version with the least correction.
        assert_eq!(shape(b"seventeen letters", any), Some((Mode::Bytes, 1, Level::Low)));
        // What was asked for gives way to what the text needs.
        let small = Wish { mode: Some(Mode::Numbers), version: Some(1), level: Some(Level::High) };
        assert_eq!(shape(b"more than seventeen", small), Some((Mode::Bytes, 2, Level::Quartile)));
        let large = Wish { mode: Some(Mode::Bytes), version: Some(40), level: Some(Level::Medium) };
        assert_eq!(shape(b"7", large), Some((Mode::Bytes, 1, Level::Medium)));
        // As digits it fits, and as anything else it does not.
        assert_eq!(shape(&[b'7'; 700], large), Some((Mode::Numbers, LAST, Level::Low)));
        assert_eq!(shape(&[b'a'; 322], any), None);
    }

    #[test]
    fn a_larger_version_never_takes_a_correction_that_does_not_fit() {
        // Version 2 has room for 14 letters with the highest one, and Momentum's app makes a broken code of these 17.
        let wish = Wish { version: Some(2), level: Some(Level::High), ..Wish::default() };
        let shape = Shape::of(b"seventeen letters", wish).expect("it fits");
        assert_eq!((shape.version, shape.level), (2, Level::Quartile));
        assert!(shape.code(b"seventeen letters").is_some());
    }

    #[test]
    fn the_choices_go_round() {
        let shape = Shape::of(b"7", Wish::default()).expect("it fits");
        assert_eq!(shape.step(b"7", Part::Version, true).version, LAST);
        assert_eq!(shape.step(b"7", Part::Version, true).step(b"7", Part::Version, false), shape);
        assert_eq!(shape.step(b"7", Part::Level, false).level, Level::Low);
        assert_eq!(shape.step(b"7", Part::Mode, true).mode, Mode::Bytes);
    }
}
