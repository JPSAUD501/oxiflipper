// SPDX-License-Identifier: GPL-3.0-only

//! The pictures on the card: BMP with one bit for each dot, which every computer and phone opens. A picture has the size
//! of the display, so a cell is as many dots there as on the screen.

use oxiflipper_design::{HEIGHT, Line, WIDTH};
use oxiflipper_files::{Error, Fault as Wrong};
use oxiflipper_kit::{Fault, Files, Over, Trouble};

use crate::{Grid, Shape};

/// The two headers and the two colors.
const HEAD: usize = 14 + 40 + 8;
/// The dots, in either shape.
const DOTS: usize = WIDTH * HEIGHT / 8;
const SIZE: usize = HEAD + DOTS;

/// The first color is for clear and the second one, which is all zeros, for dark.
fn head(shape: Shape) -> [u8; HEAD] {
    let (width, height) = shape.size();
    let mut head = [0; HEAD];
    let mut put = |at: usize, bytes: &[u8]| head[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, b"BM");
    put(2, &(SIZE as u32).to_le_bytes());
    put(10, &(HEAD as u32).to_le_bytes());
    put(14, &40u32.to_le_bytes());
    put(18, &width.to_le_bytes());
    put(22, &height.to_le_bytes());
    // One plane, one bit for each dot, and nothing packed.
    put(26, &[1, 0, 1, 0]);
    put(34, &(DOTS as u32).to_le_bytes());
    put(46, &2u32.to_le_bytes());
    put(54, &[0xff, 0xff, 0xff, 0]);
    head
}

/// Eight dots in a byte, from the last row to the first. A row is whole words in both shapes, so nothing comes after it.
fn dots(grid: &Grid, at: usize) -> u8 {
    let (width, height) = grid.shape().size();
    let (row, column) = ((at * 8) as i32 / width, (at * 8) as i32 % width);
    let y = (height - 1 - row) / grid.cell();
    (0..8).fold(0, |bits, dot| bits << 1 | u8::from(grid.is_dark((column + dot) / grid.cell(), y)))
}

/// Saves the picture, with `more` after it, which nobody who opens it as a picture looks at.
pub fn save(files: &mut dyn Files, name: &str, over: Over, grid: &Grid, more: &str) -> Result<(), Trouble> {
    let mut bytes = head(grid.shape()).into_iter().chain((0..DOTS).map(|at| dots(grid, at))).chain(more.bytes());
    files.save(name, over, &mut |piece| {
        let places = piece.iter_mut();
        places.map_while(|place| bytes.next().map(|byte| *place = byte)).count()
    })
}

/// Any picture of one bit in the size of the display opens. A cell is dark when at least half of its dots are, so one
/// from an app with smaller cells opens too.
pub fn read(files: &mut dyn Files, name: &str, cell: i32) -> Result<Grid, Fault> {
    const OTHER: Fault = Fault::Content(Error { line: 1, fault: Wrong::OtherKind });
    let mut head = [0; HEAD];
    if fill(files, name, 0, &mut head)? < HEAD || !head.starts_with(b"BM") {
        return Err(OTHER);
    }
    let number = |at: usize| i32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    // A height under zero is that the first row comes first.
    let (width, height) = (number(18), number(22));
    let shape = [Shape::Wide, Shape::Tall].into_iter().find(|shape| shape.size() == (width, height.saturating_abs()));
    let has_one_bit = head[28] == 1 && head[29] == 0 && number(30) == 0;
    // The colors come right after the second header, which other programs make longer.
    let places = (u32::try_from(number(10)), u32::try_from(number(14)));
    let (Some(shape), true, (Ok(from), Ok(longer))) = (shape, has_one_bit, places) else { return Err(OTHER) };
    let mut colors = [0; 8];
    let mut dots = [0; DOTS];
    if fill(files, name, longer.saturating_add(14), &mut colors)? < colors.len()
        || fill(files, name, from, &mut dots)? < DOTS
    {
        return Err(OTHER);
    }
    let light = |color: &[u8]| color[..3].iter().map(|part| u32::from(*part)).sum::<u32>();
    let is_first_dark = light(&colors[..4]) < light(&colors[4..]);
    let is_dark = |x: i32, y: i32| {
        let row = if height > 0 { height - 1 - y } else { y };
        let at = (row * width + x) as usize;
        (dots[at / 8] & 0x80 >> (at % 8) != 0) != is_first_dark
    };

    let mut grid = Grid::new(cell, shape);
    for (x, y) in grid.cells() {
        let all = (0..cell * cell).map(|dot| (x * cell + dot % cell, y * cell + dot / cell));
        let dark = all.filter(|(x, y)| is_dark(*x, *y)).count() as i32;
        grid.set(x, y, 2 * dark >= cell * cell);
    }
    Ok(grid)
}

/// What [`save`] put after the picture.
pub fn read_more(files: &mut dyn Files, name: &str) -> Result<Option<Line>, Trouble> {
    let mut bytes = [0; 256];
    let count = fill(files, name, SIZE as u32, &mut bytes)?;
    let text = str::from_utf8(&bytes[..count]).unwrap_or_default();
    Ok((!text.is_empty()).then(|| Line::from_format(format_args!("{text}"))))
}

/// As much as there is, up to all of `into`.
fn fill(files: &mut dyn Files, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
    let mut filled = 0;
    while filled < into.len() {
        match files.read(name, from.saturating_add(filled as u32), &mut into[filled..])? {
            0 => break,
            count => filled += count,
        }
    }
    Ok(filled)
}
