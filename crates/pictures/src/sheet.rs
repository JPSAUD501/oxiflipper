// SPDX-License-Identifier: GPL-3.0-only

//! Many screens in one picture, so that they are judged side by side.

use std::{error::Error, fs, io::BufWriter, path::Path};

use oxiflipper_design::{Frame, HEIGHT, Turn, WIDTH};

/// The display's own light, and its dots. The third is the paper around the screens.
pub const LIT: [u8; 3] = [0xff, 0x8c, 0x29];
pub const DOT: [u8; 3] = [0x1b, 0x12, 0x0c];
pub const PAPER: [u8; 3] = [0xff, 0xf6, 0xec];
/// The dots of light around the picture, as the display has.
pub const EDGE: usize = 3;
pub const APART: usize = 6;

/// Whether a dot is dark, by where the person sees it.
pub fn is_dark(frame: &Frame, turn: Turn, x: usize, y: usize) -> bool {
    match turn {
        Turn::Landscape => frame.is_dark(x, y),
        Turn::LeftHanded => frame.is_dark(WIDTH - 1 - x, HEIGHT - 1 - y),
        Turn::Portrait => frame.is_dark(y, HEIGHT - 1 - x),
    }
}

pub struct Sheet {
    /// Each dot becomes a square this wide.
    pub scale: usize,
    pub columns: usize,
    pub turn: Turn,
}

impl Sheet {
    pub fn save(&self, frames: &[Frame], path: &Path) -> Result<(), Box<dyn Error>> {
        let (width, height) = match self.turn {
            Turn::Portrait => (HEIGHT, WIDTH),
            _ => (WIDTH, HEIGHT),
        };
        let (across, down) = (width + 2 * EDGE + APART, height + 2 * EDGE + APART);
        let columns = self.columns.min(frames.len());
        let (sheet_width, sheet_height) = if frames.len() == 1 {
            (across - APART, down - APART)
        } else {
            (columns * across + APART, frames.len().div_ceil(columns) * down + APART)
        };
        let start = if frames.len() == 1 { 0 } else { APART };

        let mut dots = vec![2_u8; sheet_width * sheet_height];
        for (index, frame) in frames.iter().enumerate() {
            let (left, top) = (start + index % columns * across, start + index / columns * down);
            for y in 0..height + 2 * EDGE {
                for x in 0..width + 2 * EDGE {
                    let inside =
                        x.checked_sub(EDGE).zip(y.checked_sub(EDGE)).filter(|(x, y)| *x < width && *y < height);
                    let dark = inside.is_some_and(|(x, y)| is_dark(frame, self.turn, x, y));
                    dots[(top + y) * sheet_width + left + x] = u8::from(dark);
                }
            }
        }

        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let pixels: Vec<u8> = (0..sheet_height * self.scale)
            .flat_map(|y| (0..sheet_width * self.scale).map(move |x| (x, y)))
            .map(|(x, y)| dots[y / self.scale * sheet_width + x / self.scale])
            .collect();
        let file = BufWriter::new(fs::File::create(path)?);
        let mut encoder =
            png::Encoder::new(file, (sheet_width * self.scale) as u32, (sheet_height * self.scale) as u32);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_palette([LIT, DOT, PAPER].concat());
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(())
    }
}
