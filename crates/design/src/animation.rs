// SPDX-License-Identifier: GPL-3.0-only

use crate::{Drawing, canvas::Canvas};

/// A picture that moves: a few drawings of one size, one after the other, and then the first again. Ours are in the code
/// itself, with [`animation!`](crate::animation!).
///
/// It has no clock and nothing to start or stop. The time says which drawing is there, and the shell has it, so an app
/// does nothing for a picture to move. The display shows a new picture every 33 ms at most, and a drawing that stays for
/// less than that may never be seen.
#[derive(Clone, Copy)]
pub struct Animation<'a> {
    first: Drawing<'a>,
    /// The bits of all of them, one after the other.
    bits: &'a [u8],
    count: usize,
    every: u16,
}

impl<'a> Animation<'a> {
    /// The bits are those of a [`Drawing`], of one after the other, and each stays for so many milliseconds. There is
    /// none when the bits are no whole number of drawings, or when they stay for no time.
    pub const fn of(width: usize, height: usize, bits: &'a [u8], every: u16) -> Option<Self> {
        let Some(first) = Drawing::of(width, height, bits) else { return None };
        let size = first.bits().len();
        if every == 0 || !bits.len().is_multiple_of(size) {
            return None;
        }
        Some(Self { first, bits, count: bits.len() / size, every })
    }

    pub const fn width(&self) -> i32 {
        self.first.width()
    }

    pub const fn height(&self) -> i32 {
        self.first.height()
    }

    /// How many drawings it has.
    pub const fn count(&self) -> usize {
        self.count
    }

    /// The bits of all of its drawings.
    pub const fn bits(&self) -> &'a [u8] {
        self.bits
    }

    /// For how many milliseconds each drawing stays.
    pub const fn every(&self) -> u16 {
        self.every
    }

    /// How long all of it takes, in milliseconds.
    pub const fn length(&self) -> u32 {
        self.count as u32 * self.every as u32
    }

    /// Which drawing is there so many milliseconds after it began.
    pub const fn place(&self, age: u32) -> usize {
        (age / self.every as u32) as usize % self.count
    }

    /// This drawing of it. After the last one comes the first.
    pub fn drawing(&self, place: usize) -> Drawing<'a> {
        let size = self.first.bits().len();
        let bits = self.bits.get(place % self.count * size..).unwrap_or(self.bits);
        Drawing::of(self.width() as usize, self.height() as usize, bits).unwrap_or(self.first)
    }

    /// The drawing that is there so many milliseconds after it began.
    pub fn at(&self, age: u32) -> Drawing<'a> {
        self.drawing(self.place(age))
    }

    /// The same when it is only played once, and then rests at its first drawing.
    pub(crate) fn once(&self, age: u32) -> Drawing<'a> {
        if age < self.length() { self.at(age) } else { self.first }
    }

    /// For how long the drawing that is there stays yet, in milliseconds.
    pub(crate) const fn left(&self, age: u32) -> u32 {
        self.every as u32 - age % self.every as u32
    }

    /// Whether the last drawing is there, so many milliseconds after it began.
    pub const fn is_last(&self, age: u32) -> bool {
        self.place(age) + 1 == self.count
    }
}

impl Canvas<'_> {
    /// Draws it as it is now. It goes on for as long as it is drawn. What moves only for a while is
    /// [`Animation::at`] with an age that the app counts.
    pub fn play(&mut self, animation: &Animation<'_>, x: i32, y: i32) {
        self.play_since(animation, self.moment().now, x, y);
    }

    /// The same for one that began so many milliseconds ago.
    pub(crate) fn play_since(&mut self, animation: &Animation<'_>, age: u32, x: i32, y: i32) {
        if animation.count > 1 {
            self.moves(animation.left(age));
        }
        self.draw(&animation.at(age), x, y);
    }
}

/// How tall each of these drawings is.
#[doc(hidden)]
pub const fn height_of(drawings: &[&[&str]]) -> usize {
    let mut at = 0;
    while at < drawings.len() {
        assert!(drawings[at].len() == drawings[0].len(), "every drawing has the same height");
        at += 1;
    }
    drawings[0].len()
}

/// Makes an [`Animation`](crate::Animation) when the code is compiled: how long each drawing stays, in milliseconds, and
/// then the rows of each in braces, as [`drawing!`](crate::drawing!) has them.
#[macro_export]
macro_rules! animation {
    ($every:literal $({ $($row:literal)+ })+) => {{
        const ROWS: &[&str] = &[$($($row),+),+];
        const WIDTH: usize = ROWS[0].len();
        const HEIGHT: usize = $crate::height_of(&[$(&[$($row),+]),+]);
        const BYTES: usize = ROWS.len() * WIDTH.div_ceil(8);
        const MOVING: $crate::Animation<'static> =
            $crate::Animation::of(WIDTH, HEIGHT, &$crate::pack::<BYTES>(ROWS), $every)
                .expect("each drawing stays for a while");
        MOVING
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLINK: Animation = animation!(100 { "#." "##" } { ".." ".#" } { ".#" ".." });

    fn is_dark(drawing: &Drawing<'_>) -> [bool; 4] {
        [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| drawing.is_dark(x, y))
    }

    #[test]
    fn each_drawing_stays_for_its_time_and_the_first_comes_again() {
        let (one, two, three) = ([true, false, true, true], [false, false, false, true], [false, true, false, false]);
        for (age, there, is_last) in [
            (0, one, false),
            (99, one, false),
            (100, two, false),
            (299, three, true),
            (300, one, false),
            (u32::MAX, two, false),
        ] {
            assert_eq!(is_dark(&BLINK.at(age)), there, "{age}");
            assert_eq!(BLINK.is_last(age), is_last, "{age}");
        }
        assert_eq!(is_dark(&BLINK.once(299)), three);
        assert_eq!(is_dark(&BLINK.once(500)), one);
    }

    #[test]
    fn there_is_none_of_half_a_drawing_or_of_no_time() {
        assert!(Animation::of(9, 2, &[0; 8], 100).is_some_and(|animation| animation.count() == 2));
        assert!(Animation::of(9, 2, &[0; 6], 100).is_none());
        assert!(Animation::of(9, 2, &[], 100).is_none());
        assert!(Animation::of(9, 2, &[0; 8], 0).is_none());
    }
}
