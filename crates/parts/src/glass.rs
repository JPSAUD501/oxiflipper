// SPDX-License-Identifier: GPL-3.0-only

//! What the display has, and which part of a new picture it does not have yet. The bus takes 2 µs for each byte, so only
//! what changed goes there.

use core::ops::Range;

use oxiflipper_design::{Display, Frame, HEIGHT, WIDTH, column};

/// The memory of the display is in strips of eight rows, with a byte for each column.
pub const STRIPS: usize = HEIGHT / 8;

/// The newest picture, and what of it is late. The rest of it is on the display.
pub struct Glass {
    strips: [[u8; WIDTH]; STRIPS],
    /// The columns of each strip that the display does not have. None is all zeros, so that this costs no flash.
    late: [Range<u8>; STRIPS],
}

impl Glass {
    /// Clear, as if the display were too. It is not when it starts: see [`Glass::forget`].
    pub const fn new() -> Self {
        Self { strips: [[0; WIDTH]; STRIPS], late: [const { 0..0 }; STRIPS] }
    }

    /// Nobody knows what the display has, so all of the picture is late.
    pub fn forget(&mut self) {
        self.late = [const { 0..WIDTH as u8 }; STRIPS];
    }

    /// All of the newest picture, strip after strip.
    pub const fn picture(&self) -> &[u8] {
        self.strips.as_flattened()
    }

    pub fn is_late(&self) -> bool {
        self.late.iter().any(|late| !Range::is_empty(late))
    }

    /// The next piece for the display: which strip it is in, its first column, and its bytes. It is late until
    /// [`Glass::has`].
    pub fn next(&self) -> Option<(u8, u8, &[u8])> {
        let strip = self.late.iter().position(|late| !Range::is_empty(late))?;
        let late = self.late.get(strip)?;
        let bytes = self.strips.get(strip)?.get(usize::from(late.start)..usize::from(late.end))?;
        Some((strip as u8, late.start, bytes))
    }

    /// The display has all of what was late in this strip.
    pub fn has(&mut self, strip: u8) {
        if let Some(late) = self.late.get_mut(usize::from(strip)) {
            *late = 0..0;
        }
    }
}

impl Display for Glass {
    fn take(&mut self, picture: &Frame) {
        for ((strip, late), new) in self.strips.iter_mut().zip(&mut self.late).zip(picture.strips()) {
            if strip == new {
                continue;
            }
            let is_other = |(old, new): (&u8, &u8)| old != new;
            let first = strip.iter().zip(new).position(is_other).unwrap_or(0) as u8;
            let end = strip.iter().zip(new).rposition(is_other).map_or(WIDTH, |last| last + 1) as u8;
            is_late_too(late, first..end);
            *strip = *new;
        }
    }

    fn column(&self, x: usize) -> u64 {
        column(&self.strips, x)
    }

    fn set_column(&mut self, x: usize, dots: u64) {
        for ((strip, late), new) in self.strips.iter_mut().zip(&mut self.late).zip(dots.to_le_bytes()) {
            if strip[x] != new {
                strip[x] = new;
                is_late_too(late, x as u8..x as u8 + 1);
            }
        }
    }
}

fn is_late_too(late: &mut Range<u8>, more: Range<u8>) {
    *late = if Range::is_empty(late) { more } else { late.start.min(more.start)..late.end.max(more.end) };
}

impl Default for Glass {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_design::{Area, Canvas, Ink, Moment, Turn};

    use super::*;

    fn picture(bars: &[(i32, i32, i32, i32)]) -> Frame {
        let mut frame = Frame::new();
        let mut canvas = Canvas::new(&mut frame, Turn::Landscape, Moment::default());
        bars.iter().for_each(|(x, y, width, height)| canvas.fill(Area::new(*x, *y, *width, *height), Ink::Dark));
        frame
    }

    /// Sends up to so many pieces. Gives how many bytes that were.
    fn send(glass: &mut Glass, display: &mut [[u8; WIDTH]; STRIPS], most: usize) -> usize {
        let mut sent = 0;
        for _ in 0..most {
            let Some((strip, column, bytes)) = glass.next() else { break };
            let from = usize::from(column);
            display[usize::from(strip)][from..from + bytes.len()].copy_from_slice(bytes);
            sent += bytes.len();
            glass.has(strip);
        }
        sent
    }

    #[test]
    fn the_display_ends_with_the_newest_picture_and_gets_only_what_changed() {
        let (mut glass, mut display) = (Glass::new(), [[0xa5; WIDTH]; STRIPS]);
        glass.forget();
        assert_eq!(send(&mut glass, &mut display, STRIPS), WIDTH * STRIPS);
        glass.take(&Frame::new());
        assert!(!glass.is_late());

        let bar = picture(&[(10, 0, 5, 9)]);
        glass.take(&bar);
        assert_eq!(send(&mut glass, &mut display, STRIPS), 10);
        glass.take(&bar);
        assert!(!glass.is_late());
        glass.set_column(12, 0b11 << 8);
        assert_eq!(glass.column(12), 0b11 << 8);
        assert_eq!(send(&mut glass, &mut display, STRIPS), 2);
        assert!(!glass.is_late() && display[0][12] == 0 && display[1][12] == 0b11);

        // A newer one comes before all of the last is there, and takes some of it back.
        glass.take(&picture(&[(0, 0, 128, 64)]));
        send(&mut glass, &mut display, 3);
        let last = picture(&[(10, 0, 5, 9), (100, 60, 28, 4)]);
        glass.take(&last);
        send(&mut glass, &mut display, STRIPS);
        assert!(!glass.is_late() && display.iter().eq(last.strips()));
    }
}
