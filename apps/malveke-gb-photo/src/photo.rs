// SPDX-License-Identifier: GPL-3.0-only

//! The pictures in the memory of a Game Boy Camera, and the images that are made of them.

use oxiflipper_kit::{Files, Trouble};

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 112;
/// How many pictures the camera has room for.
pub const MOST: usize = 30;

/// Two bits for each dot.
const BYTES: usize = WIDTH * HEIGHT / 4;
/// Where the first picture is in the memory, and how far apart two of them are.
const FIRST: u32 = 0x2000;
const APART: u32 = 0x1000;
/// Where the camera keeps the place of each picture in the album.
const PLACES: u32 = 0x11B2;

/// The first half of a line of a tile has the low bits of its eight dots, and the second half the high ones.
const TILE: usize = 16;
const TILES: usize = WIDTH / 8;

pub struct Photo([u8; BYTES]);

/// How many pictures a save has, by its size. One that is cut short has fewer, and one of a game may have none.
pub fn count(size: u32) -> usize {
    (size.saturating_sub(FIRST) / APART).min(MOST as u32) as usize
}

fn fill(files: &mut dyn Files, file: &str, from: u32, into: &mut [u8]) -> Result<(), Trouble> {
    let mut done = 0;
    while done < into.len() {
        match files.read(file, from + done as u32, &mut into[done..])? {
            // It got shorter since its size was looked at.
            0 => return Err(Trouble::Damaged),
            count => done += count,
        }
    }
    Ok(())
}

/// Which pictures were deleted, by a bit for each. The camera only takes them out of the album, so they are still there.
pub fn deleted(files: &mut dyn Files, file: &str) -> Result<u32, Trouble> {
    let mut places = [0; MOST];
    fill(files, file, PLACES, &mut places)?;
    // The camera writes FF. No other place that the album does not have is one of a picture in it.
    Ok((0..).zip(places).filter(|(_, place)| usize::from(*place) >= MOST).map(|(at, _)| 1 << at).sum())
}

impl Photo {
    pub const EMPTY: Self = Self([0; BYTES]);

    pub fn load(&mut self, files: &mut dyn Files, file: &str, at: usize) -> Result<(), Trouble> {
        fill(files, file, FIRST + at as u32 * APART, &mut self.0)
    }

    /// From 0, the lightest, to 3. Outside of the picture it is 0.
    pub fn shade(&self, x: usize, y: usize) -> u8 {
        if x >= WIDTH || y >= HEIGHT {
            return 0;
        }
        let at = (y / 8 * TILES + x / 8) * TILE + y % 8 * 2;
        let bit = |byte: u8| byte >> (7 - x % 8) & 1;
        bit(self.0[at]) | bit(self.0[at + 1]) << 1
    }
}

/// The start of a BMP file, before its dots.
const HEAD: usize = 54;
const IMAGE: usize = HEAD + 3 * WIDTH * HEIGHT;

/// A picture as a BMP file with 24 bits for each dot, from its first byte on.
pub struct Image<'a> {
    photo: &'a Photo,
    /// Red, green and blue of each shade.
    colors: &'a [u32; 4],
    at: usize,
}

impl<'a> Image<'a> {
    pub const fn new(photo: &'a Photo, colors: &'a [u32; 4]) -> Self {
        Self { photo, colors, at: 0 }
    }

    /// The next bytes, and how many there were.
    pub fn fill(&mut self, into: &mut [u8]) -> usize {
        let count = into.len().min(IMAGE - self.at);
        for (byte, at) in into[..count].iter_mut().zip(self.at..) {
            *byte = self.byte(at);
        }
        self.at += count;
        count
    }

    fn byte(&self, at: usize) -> u8 {
        if let Some(at) = at.checked_sub(HEAD) {
            let (dot, part) = (at / 3, at % 3);
            let color = self.colors[usize::from(self.photo.shade(dot % WIDTH, dot / WIDTH))];
            // Blue comes first.
            return color.to_le_bytes()[part];
        }
        let number = |value: u32, from: usize| value.to_le_bytes()[at - from];
        match at {
            0 => b'B',
            1 => b'M',
            2..6 => number(IMAGE as u32, 2),
            10..14 => number(HEAD as u32, 10),
            14..18 => number(40, 14),
            18..22 => number(WIDTH as u32, 18),
            // A negative height is that the first row is on top.
            22..26 => number((HEIGHT as u32).wrapping_neg(), 22),
            26 => 1,
            28 => 24,
            _ => 0,
        }
    }
}
