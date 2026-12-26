// SPDX-License-Identifier: GPL-3.0-only

//! The file on the display, as bytes or as text, and under it the byte that is selected.

use oxiflipper_design::{Align, Area, Canvas, Drawing, LINE, Line, Turn, Weight, drawing};
use oxiflipper_viewer::{
    BAR, CELL, Document, Flow, Pager, Rows, address, draw_bar, draw_bytes, draw_unknown, is_printable, line_start,
};

use crate::words::Words;

/// Stands for the end of a line, which is a byte like the others.
const END: Drawing = drawing!("....#" "....#" ".#..#" "#####" ".#...");

/// How the file is laid out, for one way to hold the device.
#[derive(Clone, Copy)]
pub enum Page {
    Bytes(Rows),
    /// Every byte has a cell, and a line of the text begins a row.
    Text {
        columns: u32,
        count: u32,
    },
}

/// The byte that is selected, and what it is to become.
#[derive(Clone, Copy)]
pub struct Pointer {
    pub at: u32,
    pub draft: Option<u8>,
}

const fn width_of(is_portrait: bool) -> i32 {
    (if is_portrait { 64 } else { 128 }) - BAR - 1
}

/// What is over the foot.
const fn height_of(is_portrait: bool) -> i32 {
    if is_portrait { 84 } else { 41 }
}

impl Page {
    pub const fn new(is_text: bool, is_portrait: bool) -> Self {
        let height = height_of(is_portrait);
        if is_text {
            Self::Text { columns: (width_of(is_portrait) / CELL) as u32, count: (height / LINE) as u32 }
        } else {
            Self::Bytes(Rows::within(height, is_portrait))
        }
    }

    pub const fn held(is_text: bool, turn: Turn) -> Self {
        Self::new(is_text, matches!(turn, Turn::Portrait))
    }

    pub fn draw(self, document: &Document, pager: Pager, pointer: Pointer, words: &Words, canvas: &mut Canvas<'_>) {
        let is_portrait = canvas.is_portrait();
        let height = height_of(is_portrait);
        let mut place = canvas.part(Area::new(1, 0, width_of(is_portrait), height));
        match self {
            Self::Bytes(rows) => {
                draw_bytes(&mut place, document, rows, pager.top(), Some((pointer.at, pointer.draft)));
            }
            Self::Text { count, .. } => self.draw_text(count, document, pager.top(), pointer, &mut place),
        }
        let bar = Area::new(0, 0, canvas.width(), height);
        draw_bar(&mut canvas.part(bar), pager.top(), pager.sees_until(&self, document), document.size());
        canvas.rule(height + 1);
        let foot = Area::new(1, height + 3, canvas.width() - 2, canvas.height() - height - 3);
        draw_foot(document, pointer, words, &mut canvas.part(foot));
    }

    fn draw_text(self, count: u32, document: &Document, top: u32, pointer: Pointer, canvas: &mut Canvas<'_>) {
        let mut start = top;
        for row in 0..count as i32 {
            let end = if start < document.size() { self.end(document, start) } else { break };
            let y = row * LINE + 1;
            for (column, byte) in document.bytes(start, end).iter().enumerate() {
                let x = column as i32 * CELL;
                let is_pointed = start + column as u32 == pointer.at;
                let byte = pointer.draft.filter(|_| is_pointed).unwrap_or(*byte);
                match byte {
                    b'\n' => canvas.draw(&END, x, y + 1),
                    _ if is_printable(byte) => {
                        let letter = Line::from_format(format_args!("{}", char::from(byte)));
                        let inset = (CELL - 1 - Weight::Regular.width(letter.as_str())) / 2;
                        canvas.write(letter.as_str(), x + inset, y, Align::Left, Weight::Regular);
                    }
                    _ => draw_unknown(canvas, x, y),
                }
                if is_pointed {
                    canvas.select(Area::new(x - 1, y - 1, CELL + 1, LINE - 1));
                }
            }
            start = end;
        }
    }
}

impl Flow for Page {
    fn rows(&self) -> u32 {
        match self {
            Self::Bytes(rows) => rows.rows(),
            Self::Text { count, .. } => *count,
        }
    }

    fn end(&self, document: &Document, start: u32) -> u32 {
        match self {
            Self::Bytes(rows) => rows.end(document, start),
            Self::Text { columns, .. } => {
                let bytes = document.bytes(start, start.saturating_add(*columns));
                let line = bytes.iter().position(|byte| *byte == b'\n').map_or(bytes.len(), |end| end + 1);
                start + line as u32
            }
        }
    }

    fn anchor(&self, document: &Document, at: u32) -> u32 {
        match self {
            Self::Bytes(rows) => rows.anchor(document, at),
            Self::Text { columns, .. } => line_start(document, at).unwrap_or(at - at % columns),
        }
    }
}

/// A byte in hex, as a letter when it is one, and as a number.
fn told(byte: u8) -> Line {
    match byte {
        b'\n' => Line::from_format(format_args!("0A · \\n · 10")),
        b'\r' => Line::from_format(format_args!("0D · \\r · 13")),
        b'\t' => Line::from_format(format_args!("09 · \\t · 9")),
        b' ' => Line::from_format(format_args!("20 · ␣ · 32")),
        _ if is_printable(byte) => Line::from_format(format_args!("{byte:02X} · {} · {byte}", char::from(byte))),
        _ => Line::from_format(format_args!("{byte:02X} · {byte}")),
    }
}

/// Where and what the selected byte is, and what the keys do with it.
fn draw_foot(document: &Document, pointer: Pointer, words: &Words, canvas: &mut Canvas<'_>) {
    let now = document.byte(pointer.at).unwrap_or(0);
    let (first, second, ok, other) = match pointer.draft {
        None => {
            let place = address(pointer.at, document.size());
            (Line::from_format(format_args!("0x{}", place.as_str())), told(now), words.change, words.hold)
        }
        Some(draft) => {
            let new = told(draft);
            (told(now), Line::from_format(format_args!("> {}", new.as_str())), words.save, words.cancel)
        }
    };
    let ok_width = Weight::Bold.width("OK") + 4;
    if canvas.is_portrait() {
        canvas.write(first.as_str(), 0, 1, Align::Left, Weight::Regular);
        canvas.write(second.as_str(), 0, 1 + LINE, Align::Left, Weight::Regular);
        canvas.write("OK", 0, 2 + 2 * LINE, Align::Left, Weight::Bold);
        canvas.write(ok, ok_width, 2 + 2 * LINE, Align::Left, Weight::Regular);
        canvas.write(other, 0, 2 + 3 * LINE, Align::Left, Weight::Regular);
    } else {
        let right = canvas.width();
        canvas.write(first.as_str(), 0, 0, Align::Left, Weight::Regular);
        canvas.write(second.as_str(), right, 0, Align::Right, Weight::Regular);
        canvas.write("OK", 0, LINE, Align::Left, Weight::Bold);
        canvas.write(ok, ok_width, LINE, Align::Left, Weight::Regular);
        canvas.write(other, right, LINE, Align::Right, Weight::Regular);
    }
}
