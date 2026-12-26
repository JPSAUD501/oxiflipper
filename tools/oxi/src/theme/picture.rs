// SPDX-License-Identifier: GPL-3.0-only

//! A PNG as the pictures of a theme are: a dot is dark or not, a row starts on a byte, and its first dot is the lowest bit.

use std::io::Cursor;

use oxiflipper_area_look::Why;
use oxiflipper_packs::Size;
use png::{ColorType, Decoder, Transformations};

/// A picture in the format of a `.bm` file, with the size that such a file does not say.
pub struct Picture {
    pub size: Size,
    pub file: Vec<u8>,
}

/// How far back a copy goes, and how much it has at most: heatshrink with a window of 8 bits and a length of 4.
const WINDOW: usize = 256;
const LONGEST: usize = 16;
const COPY_BITS: usize = 1 + 8 + 4;
const LITERAL_BITS: usize = 1 + 8;

impl Picture {
    pub fn of_png(png: &[u8]) -> Result<Self, Why> {
        let mut decoder = Decoder::new(Cursor::new(png));
        decoder.set_transformations(Transformations::normalize_to_color8());
        // The size first, so that a large photo takes no memory.
        let header = decoder.read_header_info().map_err(|_| Why::Damaged)?;
        let size = Size::new(header.width, header.height)?;
        let mut reader = decoder.read_info().map_err(|_| Why::Damaged)?;
        let mut bytes = vec![0; reader.output_buffer_size().ok_or(Why::TooBig)?];
        let info = reader.next_frame(&mut bytes).map_err(|_| Why::Damaged)?;
        let gray: Vec<i32> = match info.color_type {
            ColorType::Grayscale => bytes.iter().map(|gray| i32::from(*gray)).collect(),
            ColorType::GrayscaleAlpha => {
                let (dots, _) = bytes.as_chunks::<2>();
                dots.iter().map(|[gray, alpha]| on_white(i32::from(*gray), *alpha)).collect()
            }
            ColorType::Rgb => bytes.as_chunks::<3>().0.iter().map(|color| luma(*color)).collect(),
            ColorType::Rgba => {
                let (dots, _) = bytes.as_chunks::<4>();
                dots.iter().map(|[red, green, blue, alpha]| on_white(luma([*red, *green, *blue]), *alpha)).collect()
            }
            ColorType::Indexed => return Err(Why::Damaged),
        };
        Ok(Self { size, file: pack(&dither(&gray, size)) })
    }
}

/// How light a color is, from 0 to 255 (ITU-R BT.601).
fn luma(color: [u8; 3]) -> i32 {
    let [red, green, blue] = color.map(i32::from);
    (red * 299 + green * 587 + blue * 114 + 500) / 1000
}

/// What is behind a picture is the light of the display. Upstream's packer makes it dark, and with it the whole picture.
fn on_white(gray: i32, alpha: u8) -> i32 {
    let alpha = i32::from(alpha);
    (gray * alpha + 255 * (255 - alpha) + 127) / 255
}

/// Grays become dots of both kinds, by Floyd and Steinberg. A picture that has no grays stays as it is.
fn dither(gray: &[i32], size: Size) -> Vec<u8> {
    let width = usize::from(size.width());
    let mut rows = Vec::with_capacity(size.bytes());
    // What each dot of the next row is too light or too dark, in 16ths. One more on both sides needs no exception.
    let mut below = vec![0; width + 2];
    for line in gray.chunks_exact(width) {
        let mut here = std::mem::replace(&mut below, vec![0; width + 2]);
        for start in (0..width).step_by(8) {
            let mut byte = 0;
            for x in start..width.min(start + 8) {
                let wanted = (line[x] + here[x + 1] / 16).clamp(0, 255);
                let is_dark = wanted <= 128;
                byte |= u8::from(is_dark) << (x - start);
                let left = wanted - if is_dark { 0 } else { 255 };
                here[x + 2] += 7 * left;
                below[x] += 3 * left;
                below[x + 1] += 5 * left;
                below[x + 2] += left;
            }
            rows.push(byte);
        }
    }
    rows
}

/// The rows as a `.bm` file: packed when that is shorter.
fn pack(rows: &[u8]) -> Vec<u8> {
    let packed = shrink(rows);
    let is_shorter = packed.len() + 4 < rows.len() + 1;
    match u16::try_from(packed.len()) {
        Ok(length) if is_shorter => [&[1, 0][..], &length.to_le_bytes(), &packed].concat(),
        _ => [&[0][..], rows].concat(),
    }
}

/// The format of heatshrink, by Scott Vokes: a 1 and a byte, or a 0, how far back a copy starts and how long it is.
fn shrink(bytes: &[u8]) -> Vec<u8> {
    let mut bits = Bits::default();
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let length = |from: usize| {
            let same = bytes[from..].iter().zip(&bytes[at..]).take(LONGEST).take_while(|(one, other)| one == other);
            same.count()
        };
        let copy =
            (at.saturating_sub(WINDOW)..at).map(|from| (length(from), at - from)).max_by_key(|(length, _)| *length);
        match copy {
            Some((length, back)) if length * LITERAL_BITS > COPY_BITS => {
                bits.put(((back - 1) << 4 | (length - 1)) as u16, COPY_BITS);
                at += length;
            }
            _ => {
                bits.put(1 << 8 | u16::from(*byte), LITERAL_BITS);
                at += 1;
            }
        }
    }
    bits.bytes
}

/// The highest bit of each byte is the first.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    count: usize,
}

impl Bits {
    fn put(&mut self, number: u16, bits: usize) {
        for bit in (0..bits).rev() {
            if self.count.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if let Some(last) = self.bytes.last_mut() {
                *last |= ((number >> bit & 1) as u8) << (7 - self.count % 8);
            }
            self.count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_packs::PictureReader;

    use super::*;

    /// The reader is the one of the device, which reads what upstream's packer made.
    #[test]
    fn the_device_reads_the_same_dots() {
        // Rows that repeat, far and near, and noise that cannot be packed.
        let noise = |at: usize| (at * at * 31 % 251) as u8;
        let kinds: [&dyn Fn(usize) -> u8; 4] =
            [&|_| 0, &|at| (at / 48) as u8, &|at| noise(at % 300), &|at| if at < 700 { noise(at) } else { 0xAA }];
        for (width, height) in [(128, 64), (9, 9), (1, 1), (100, 47)] {
            let size = Size::new(width, height).expect("it fits");
            for (kind, byte) in kinds.iter().enumerate() {
                let rows: Vec<u8> = (0..size.bytes()).map(byte).collect();
                let file = pack(&rows);
                assert!(file.len() <= rows.len() + 1);
                let mut room = [0; Size::MOST_BYTES];
                let mut reader = PictureReader::new(size, &mut room).expect("there is room");
                reader.read(&file);
                let picture = reader.finish().expect("it is whole");
                let read: Vec<u8> = picture.rows.iter().map(|row| row.reverse_bits()).collect();
                assert_eq!(read, rows, "{width} by {height}, {kind}");
            }
        }
    }
}
