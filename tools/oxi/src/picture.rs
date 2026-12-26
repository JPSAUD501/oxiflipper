// SPDX-License-Identifier: GPL-3.0-only

//! What the display shows, turned the way that the person holds the device.

use oxiflipper_client::oxi::{ScreenImageResult, screen_image_result::Turn as Held};
use oxiflipper_design::{HEIGHT, Turn, WIDTH};

/// The dots of the display and the light behind them, as `docs/screens` has them.
const LIGHT: [u8; 3] = [0xff, 0x8c, 0x29];
const DOT: [u8; 3] = [0x1b, 0x12, 0x0c];
/// Each dot becomes a square this wide, so that a model can read the letters.
const SCALE: usize = 6;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Picture {
    /// Eight bands of 128 columns, with the top dot of each band in the lowest bit.
    pub dots: Vec<u8>,
    pub turn: Turn,
}

impl Picture {
    pub const BYTES: usize = WIDTH * HEIGHT / 8;

    /// None when a newer device says something that this does not know.
    pub fn read(said: &ScreenImageResult) -> Option<Self> {
        let turn = match Held::try_from(said.turn).ok()? {
            Held::Landscape => Turn::Landscape,
            Held::LandscapeFlipped => Turn::LeftHanded,
            Held::Portrait => Turn::Portrait,
            Held::PortraitFlipped => return None,
        };
        (said.picture.len() == Self::BYTES).then(|| Self { dots: said.picture.clone(), turn })
    }

    const fn size(&self) -> (usize, usize) {
        match self.turn {
            Turn::Portrait => (HEIGHT, WIDTH),
            Turn::Landscape | Turn::LeftHanded => (WIDTH, HEIGHT),
        }
    }

    fn is_dark(&self, x: usize, y: usize) -> bool {
        let (x, y) = match self.turn {
            Turn::Landscape => (x, y),
            Turn::LeftHanded => (WIDTH - 1 - x, HEIGHT - 1 - y),
            Turn::Portrait => (y, HEIGHT - 1 - x),
        };
        self.dots.get(y / 8 * WIDTH + x).is_some_and(|band| band & 1 << (y % 8) != 0)
    }

    pub fn as_png(&self) -> Result<Vec<u8>, png::EncodingError> {
        let (width, height) = self.size();
        let pixels: Vec<u8> = (0..height * SCALE)
            .flat_map(|y| (0..width * SCALE).map(move |x| (x / SCALE, y / SCALE)))
            .map(|(x, y)| u8::from(self.is_dark(x, y)))
            .collect();
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, (width * SCALE) as u32, (height * SCALE) as u32);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_palette([LIGHT, DOT].concat());
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(file)
    }

    /// With two dots in each letter, one above the other.
    pub fn as_text(&self) -> String {
        let (width, height) = self.size();
        let line = |y: usize| {
            let letter = |x: usize| match (self.is_dark(x, y), self.is_dark(x, y + 1)) {
                (true, true) => '\u{2588}',
                (true, false) => '\u{2580}',
                (false, true) => '\u{2584}',
                (false, false) => ' ',
            };
            (0..width).map(letter).collect::<String>().trim_end().to_owned() + "\n"
        };
        (0..height).step_by(2).map(line).collect()
    }
}
