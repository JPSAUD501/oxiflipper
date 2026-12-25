// SPDX-License-Identifier: GPL-3.0-only

//! How a text becomes lines on the display. A paragraph may begin with marks, an escape and a letter each, that say how
//! all of it looks, as in every text that Momentum shows.

use oxiflipper_design::{Align, Canvas, LINE, Line, Weight};
use oxiflipper_viewer::{BAR, CELL, Document, Flow, draw_bar, line_start};

const ESCAPE: u8 = 0x1b;
/// A tab is as wide as this.
const TAB: &str = "    ";
/// On the left of the text.
const MARGIN: i32 = 1;

/// The lines for one way to hold the device.
#[derive(Clone, Copy)]
pub struct Lines {
    room: i32,
    count: u32,
}

/// How a paragraph looks.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Look {
    pub is_bold: bool,
    /// Every letter has a place as wide as the others.
    pub is_even: bool,
    pub align: Side,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Side {
    #[default]
    Left,
    Center,
    Right,
}

struct Row {
    look: Look,
    /// What is drawn, without the marks before it and the space that it ends with.
    from: u32,
    to: u32,
    /// Where the next one starts.
    end: u32,
}

impl Look {
    /// What the marks at the start of a paragraph say, and where its text starts. As in Momentum a mark that means
    /// nothing is not shown either, and of two that say the same the last one counts.
    pub fn read(document: &Document, start: u32) -> (Self, u32) {
        let (mut look, mut at) = (Self::default(), start);
        while document.byte(at) == Some(ESCAPE) {
            let Some(mark) = document.byte(at + 1) else { break };
            match mark {
                b'#' => (look.is_bold, look.is_even) = (true, false),
                b'*' => (look.is_bold, look.is_even) = (false, true),
                b'c' => look.align = Side::Center,
                b'r' => look.align = Side::Right,
                _ => {}
            }
            at += 2;
        }
        (look, at)
    }

    const fn weight(self) -> Weight {
        if self.is_bold { Weight::Bold } else { Weight::Regular }
    }

    /// With the gap after it.
    fn width(self, letter: char) -> i32 {
        match letter {
            _ if is_hidden(letter) => 0,
            _ if self.is_even => CELL,
            '\t' => self.weight().width(TAB) + 1,
            _ => self.weight().width(letter.encode_utf8(&mut [0; 4])) + 1,
        }
    }
}

/// What a computer writes beside the text: the mark at the start of some files, and what Windows ends its lines with.
const fn is_hidden(letter: char) -> bool {
    matches!(letter, '\r' | '\u{feff}')
}

impl Lines {
    pub const fn new(is_portrait: bool) -> Self {
        let (width, height) = if is_portrait { (64, 128) } else { (128, 64) };
        Self { room: width - BAR - MARGIN, count: (height / LINE) as u32 }
    }

    /// The row that starts here. It ends between two words when it can.
    fn row(self, document: &Document, start: u32) -> Row {
        let (look, from) = match line_start(document, start) {
            Some(paragraph) => {
                let (look, text) = Look::read(document, paragraph);
                (look, text.max(start))
            }
            // The paragraph is so long that nobody knows how it began.
            None => (Look::default(), start),
        };
        let (mut at, mut width, mut has_word, mut gap) = (from, 0, false, None);
        while let Some((letter, long)) = document.letter(at) {
            let next = at + long;
            if letter == '\n' {
                return Row { look, from, to: at, end: next };
            }
            let is_space = matches!(letter, ' ' | '\t');
            let after = width + look.width(letter);
            // The gap after the last letter needs no room.
            if after - 1 > self.room {
                let (to, end) = match gap {
                    _ if is_space => (at, next),
                    Some(gap) => gap,
                    None => (at, at),
                };
                return Row { look, from, to, end };
            }
            if is_space && has_word {
                gap = Some((at, next));
            }
            has_word |= !is_space;
            (width, at) = (after, next);
        }
        Row { look, from, to: at, end: at }
    }

    pub fn draw(self, document: &Document, top: u32, canvas: &mut Canvas<'_>) {
        let mut start = top;
        let first = (canvas.height() - self.count as i32 * LINE) / 2 + 1;
        for index in 0..self.count as i32 {
            if start >= document.size() {
                break;
            }
            let row = self.row(document, start);
            self.draw_row(document, &row, first + index * LINE, canvas);
            start = row.end.max(start + 1);
        }
        draw_bar(canvas, top, start, document.size());
    }

    fn draw_row(self, document: &Document, row: &Row, y: i32, canvas: &mut Canvas<'_>) {
        let Row { look, from, to, .. } = *row;
        let mut letters = Line::default();
        let mut at = from;
        while let Some((letter, long)) = document.letter(at).filter(|_| at < to) {
            let (shown, count) = match letter {
                _ if is_hidden(letter) => (' ', 0),
                '\t' if look.is_even => (' ', 1),
                '\t' => (' ', TAB.len()),
                _ => (letter, 1),
            };
            // A row is never longer than a line has room for.
            (0..count).for_each(|_| {
                letters.push(shown);
            });
            at += long;
        }
        let text = letters.as_str();
        let (x, align) = match look.align {
            Side::Left => (MARGIN, Align::Left),
            Side::Center => (MARGIN + self.room / 2, Align::Center),
            Side::Right => (MARGIN + self.room, Align::Right),
        };
        if !look.is_even {
            return canvas.write(text, x, y, align, look.weight());
        }
        let width = text.chars().count() as i32 * CELL - 1;
        let left = match look.align {
            Side::Left => x,
            Side::Center => x - width / 2,
            Side::Right => x - width,
        };
        for (index, letter) in text.chars().enumerate() {
            let letter = Line::from_format(format_args!("{letter}"));
            let inset = (CELL - 1 - Weight::Regular.width(letter.as_str())) / 2;
            canvas.write(letter.as_str(), left + index as i32 * CELL + inset, y, Align::Left, Weight::Regular);
        }
    }
}

impl Flow for Lines {
    fn rows(&self) -> u32 {
        self.count
    }

    fn end(&self, document: &Document, start: u32) -> u32 {
        self.row(document, start).end
    }

    fn anchor(&self, document: &Document, at: u32) -> u32 {
        line_start(document, at).unwrap_or_else(|| {
            // From the middle of a long paragraph, but never from the middle of a letter.
            let from = at.saturating_sub(300);
            (from..at).find(|at| document.byte(*at).is_none_or(|byte| byte & 0xc0 != 0x80)).unwrap_or(at)
        })
    }
}
