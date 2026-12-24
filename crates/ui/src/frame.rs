// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;

use embedded_graphics::{Pixel, pixelcolor::BinaryColor, prelude::*};

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;
/// The display's controller takes strips of 8 rows, one byte per column with the top row in bit 0.
const STRIP_ROWS: usize = 8;

/// One picture for the display, kept in the layout its controller takes.
pub struct Frame([u8; WIDTH * HEIGHT / STRIP_ROWS]);

impl Frame {
    pub const fn new() -> Self {
        Self([0; _])
    }

    /// The strips from top to bottom.
    pub fn strips(&self) -> impl Iterator<Item = &[u8; WIDTH]> {
        self.0.as_chunks().0.iter()
    }

    pub fn is_on(&self, point: Point) -> bool {
        Self::locate(point).is_some_and(|(byte, bit)| self.0[byte] & bit != 0)
    }

    fn locate(point: Point) -> Option<(usize, u8)> {
        let x = usize::try_from(point.x).ok().filter(|x| *x < WIDTH)?;
        let y = usize::try_from(point.y).ok().filter(|y| *y < HEIGHT)?;
        Some((y / STRIP_ROWS * WIDTH + x, 1 << (y % STRIP_ROWS)))
    }
}

impl Default for Frame {
    fn default() -> Self {
        Self::new()
    }
}

impl OriginDimensions for Frame {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for Frame {
    type Color = BinaryColor;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Infallible>
    where
        I: IntoIterator<Item = Pixel<BinaryColor>>,
    {
        for Pixel(point, color) in pixels {
            if let Some((byte, bit)) = Self::locate(point) {
                match color {
                    BinaryColor::On => self.0[byte] |= bit,
                    BinaryColor::Off => self.0[byte] &= !bit,
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::vec::Vec;

    use super::*;

    #[test]
    fn a_pixel_lands_where_the_controller_reads_it() {
        let mut frame = Frame::new();
        let on = |x, y| Pixel(Point::new(x, y), BinaryColor::On);
        // The last three are outside and must not touch the picture.
        let Ok(()) = frame.draw_iter([on(0, 0), on(3, 9), on(127, 63), on(-1, 0), on(128, 0), on(0, 64)]);

        let lit: Vec<_> = frame
            .strips()
            .enumerate()
            .flat_map(|(strip, bytes)| {
                bytes.iter().enumerate().filter(|(_, byte)| **byte != 0).map(move |(x, byte)| (strip, x, *byte))
            })
            .collect();
        assert_eq!(lit, [(0, 0, 0b1), (1, 3, 0b10), (7, 127, 0b1000_0000)]);
    }
}
