// SPDX-License-Identifier: GPL-3.0-only

//! Four bytes in a row, as Momentum's HEX Viewer has them: where they are, what they are, and the letters they would be.

use oxiflipper_design::{Align, Area, Canvas, Ink, LINE, Line, Weight};
use oxiflipper_kit::{Ask, Both, Bytes, Language};

use crate::{document::Document, pager::Flow};

const BYTES: u32 = 4;
/// Every digit up to F is this wide, with the gap after it.
const DIGIT: i32 = 5;
const HEX: i32 = 2 * DIGIT - 1;
/// Almost every letter, and the gap after it.
pub const CELL: i32 = 6;
/// The letters beside the bytes have this much, which is enough for all of them.
const WIDE_CELL: i32 = CELL + 1;

/// The rows of bytes, for one way to hold the device.
#[derive(Clone, Copy)]
pub struct Rows {
    pub is_portrait: bool,
    pub count: u32,
}

impl Rows {
    /// As many as there is room for in this height.
    pub const fn within(height: i32, is_portrait: bool) -> Self {
        let one = Self { is_portrait, count: 1 };
        Self { is_portrait, count: (height / one.height()) as u32 }
    }

    /// In portrait what a row has takes two lines, and a rule parts it from the next.
    pub const fn height(self) -> i32 {
        if self.is_portrait { 2 * LINE + 1 } else { LINE }
    }
}

impl Flow for Rows {
    fn rows(&self) -> u32 {
        self.count
    }

    fn end(&self, document: &Document, start: u32) -> u32 {
        (start - start % BYTES).saturating_add(BYTES).min(document.size())
    }

    fn anchor(&self, _document: &Document, at: u32) -> u32 {
        at - at % BYTES
    }
}

pub const fn is_printable(byte: u8) -> bool {
    matches!(byte, b' '..=b'~')
}

/// What stands for a byte that is no letter, in a cell that starts here.
pub fn draw_unknown(canvas: &mut Canvas<'_>, x: i32, y: i32) {
    canvas.dot(x + CELL / 2 - 1, y + 3, Ink::Dark);
}

/// How many digits the last place of a file needs. No row has fewer than 4.
fn digits_of(size: u32) -> usize {
    (u32::BITS - size.saturating_sub(1).leading_zeros()).div_ceil(4).max(4) as usize
}

/// Where a byte is, in hex, with as many digits as the last one of the file needs.
pub fn address(at: u32, size: u32) -> Line {
    let digits = digits_of(size);
    Line::from_format(format_args!("{at:0digits$X}"))
}

/// Draws the rows from `top` on. The byte at `pointer` is the selected one, and `changed` is what it would be.
pub fn draw_bytes(
    canvas: &mut Canvas<'_>,
    document: &Document,
    rows: Rows,
    top: u32,
    pointer: Option<(u32, Option<u8>)>,
) {
    let width = canvas.width();
    // Held upright there is room for 7 digits beside the letters, which is for files of up to 256 MB. Of 8 the first is
    // left out.
    let digits = if rows.is_portrait { digits_of(document.size()).min(7) } else { digits_of(document.size()) };
    let addresses = digits as i32 * DIGIT;
    let letter = ((width - addresses - 1) / BYTES as i32).min(WIDE_CELL);
    let letters = width - letter * BYTES as i32;
    let (hexes, pitch, under) = if rows.is_portrait {
        (1, (width - 2 - HEX) / 3, LINE)
    } else {
        let pitch = HEX + 3;
        (addresses + (letters - addresses - 3 * pitch - HEX) / 2, pitch, 0)
    };
    for row in 0..rows.count {
        let (start, y) = (top.saturating_add(row * BYTES), row as i32 * rows.height() + 1);
        if start >= document.size() {
            break;
        }
        let place = address(start, document.size());
        let place = place.as_str();
        canvas.write(place.get(place.len() - digits..).unwrap_or(place), 0, y, Align::Left, Weight::Regular);
        for (at, byte) in document.bytes(start, start.saturating_add(BYTES)).iter().enumerate() {
            let pointed = pointer.filter(|(pointer, _)| *pointer == start + at as u32);
            let byte = pointed.and_then(|(_, changed)| changed).unwrap_or(*byte);
            let (x, letter_x) = (hexes + at as i32 * pitch, letters + at as i32 * letter);
            draw_hex(canvas, byte, x, y + under);
            draw_letter(canvas, byte, letter_x, y);
            if pointed.is_some() {
                canvas.select(Area::new(x - 1, y + under - 1, HEX + 2, LINE - 1));
                canvas.select(Area::new(letter_x - 1, y - 1, CELL + 1, LINE - 1));
            }
        }
        if rows.is_portrait && row + 1 < rows.count {
            canvas.rule(y + rows.height() - 2);
        }
    }
}

/// Each digit has a place of its own, so the columns are straight.
fn draw_hex(canvas: &mut Canvas<'_>, byte: u8, x: i32, y: i32) {
    let hex = Line::from_format(format_args!("{byte:02X}"));
    let (first, second) = hex.as_str().split_at(1);
    canvas.write(first, x, y, Align::Left, Weight::Regular);
    canvas.write(second, x + DIGIT, y, Align::Left, Weight::Regular);
}

fn draw_letter(canvas: &mut Canvas<'_>, byte: u8, x: i32, y: i32) {
    if is_printable(byte) {
        let text = Line::from_format(format_args!("{}", char::from(byte)));
        let inset = (CELL - 1 - Weight::Regular.width(text.as_str())) / 2;
        canvas.write(text.as_str(), x + inset, y, Align::Left, Weight::Regular);
    } else {
        draw_unknown(canvas, x, y);
    }
}

/// Asks for a place as the rows have it. [`place_of`] reads the answer.
pub fn ask_address(at: u32, size: u32, language: Language) -> Ask {
    const TITLE: Both<&str> = Both { english: "Address, in hex", portuguese: "Endereço, em hex" };
    let most = digits_of(size).div_ceil(2);
    let bytes = at.to_be_bytes();
    let bytes = Bytes::new(&bytes[bytes.len() - most..]).unwrap_or_default();
    Ask::Hex { title: TITLE.of(language), least: 1, most, bytes }
}

pub fn place_of(address: &[u8]) -> u32 {
    address.iter().fold(0, |place, byte| place << 8 | u32::from(*byte))
}
