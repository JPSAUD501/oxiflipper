// SPDX-License-Identifier: GPL-3.0-only

//! Text with more than one kind of letter: some of its words in another weight, or turned over, and letters that an app
//! brings.

use crate::{
    Drawing,
    canvas::{Area, Canvas},
    frame::{Fit, Ink},
    letters::{Align, LINE, Name, Weight},
};
use oxiflipper_quick::{self as quick, JOINED};

/// Some words of a text that are written alike. The next ones go on right after them, so a space between two words is in
/// one of the two. A "\n" ends the line.
#[derive(Clone, Copy)]
pub struct Span<'a> {
    pub text: &'a str,
    pub weight: Weight,
    /// Clear letters in a dark box.
    pub is_inverted: bool,
}

impl<'a> Span<'a> {
    pub const fn new(text: &'a str) -> Self {
        Self { text, weight: Weight::Regular, is_inverted: false }
    }

    pub const fn weight(self, weight: Weight) -> Self {
        Self { weight, ..self }
    }

    pub const fn inverted(self) -> Self {
        Self { is_inverted: true, ..self }
    }
}

/// Between two letters: which of the spans, and which byte of its text.
type Place = (usize, usize);

/// One line of some spans.
struct Row {
    from: Place,
    end: Place,
    width: i32,
    /// Where the next one begins.
    next: Place,
    /// A word goes on in the next one, because it is wider than a line.
    is_split: bool,
}

/// The lines of a text no wider than this. A line ends where that of our words does.
fn rows<'a>(spans: &'a [Span<'a>], room: i32) -> impl Iterator<Item = Row> {
    let mut next = (0, 0);
    core::iter::from_fn(move || {
        let row = row(spans, next, room)?;
        next = row.next;
        Some(row)
    })
}

/// Whether the sign at this place, after this byte, joins what is around it: see [`quick::joins`]. That may be in other spans.
#[inline(always)]
fn is_joined(spans: &[Span<'_>], last: u8, place @ (at, byte): Place) -> bool {
    // Only a digit before it can join anything, or the 2 of a year after it, so most of them are known at once.
    let may_join = last.is_ascii_digit() || spans[at].text.as_bytes().get(byte + 1).is_none_or(|next| *next == b'2');
    may_join && joins(spans, last, place)
}

#[inline(never)]
fn joins(spans: &[Span<'_>], last: u8, (at, byte): Place) -> bool {
    /// More than the longest word that counts.
    const NEAR: usize = 16;
    let (_, here) = spans[at].text.as_bytes().split_at(byte);
    let all = here.iter().chain(spans[at + 1..].iter().flat_map(|span| span.text.as_bytes()));
    let mut near = [last; NEAR];
    let count = near[1..].iter_mut().zip(all).map(|(to, byte)| *to = *byte).count();
    quick::joins(&near[..=count], 1)
}

/// What comes at this place or in the spans after it.
fn first_byte(spans: &[Span<'_>], (at, byte): Place) -> Option<u8> {
    let here = spans[at].text.as_bytes().get(byte);
    here.or_else(|| spans[at + 1..].iter().find_map(|span| span.text.as_bytes().first())).copied()
}

#[inline(never)]
fn row(spans: &[Span<'_>], start: Place, room: i32) -> Option<Row> {
    // Where it starts once it has a letter, and where the last one ends, with how wide it is there.
    let (mut from, mut end, mut wide) = (None, start, 0);
    // Where it can end before it is full, after a word or else within one.
    let (mut cut, mut is_after_word) = (None, false);
    let (mut width, mut boxed) = (-1, None);
    // The byte before this letter.
    let mut before = b' ';
    let mut place = start;
    while let Some(span) = spans.get(place.0) {
        // It can have a box, and then there is less of it in one step.
        let (text, left) = (span.text.as_bytes(), room - width - 3);
        let Some((code, next, wider)) = quick::run(text, place.1, left, span.weight.hand()) else {
            place = (place.0 + 1, 0);
            continue;
        };
        let (here, after, byte) = (place, (place.0, next), code.min(0xff) as u8);
        place = after;
        let last = core::mem::replace(&mut before, text[next - 1]);
        if byte == b'\n' {
            let (from, end) = from.map_or((here, here), |from| (from, end));
            return Some(Row { from, end, width: wide, next: after, is_split: false });
        }
        if byte == b' ' && from.is_none() {
            continue;
        }
        // The box has a dot of air on each side of its words.
        let air = if span.is_inverted && boxed.replace(here.0) != Some(here.0) { 2 } else { 0 };
        width += wider + 1 + air;
        match byte {
            b' ' if !is_joined(spans, last, here) => {
                (cut, is_after_word) = (Some((end, wide, after)), true);
                continue;
            }
            b' ' | JOINED if from.is_some() => {
                if !is_after_word {
                    cut = Some((end, wide, after));
                }
                continue;
            }
            _ => {}
        }
        if let Some(from) = from
            && width > room
        {
            let (end, width, next) = cut.unwrap_or((end, wide, here));
            return Some(Row { from, end, width, next, is_split: cut.is_none() });
        }
        let sign = match byte {
            // One alone on a line would belong to nothing.
            _ if from.is_none() || is_after_word => None,
            b'-' | b'/' if is_joined(spans, last, here) => None,
            b'-' | b'/' | b'_' => Some((after, width, after)),
            // An address or a file also breaks before a dot, and a number does not.
            b'.' if first_byte(spans, after).is_some_and(|next| next.is_ascii_alphabetic()) => Some((end, wide, here)),
            _ => None,
        };
        if sign.is_some() {
            cut = sign;
        }
        from.get_or_insert(here);
        (end, wide) = (after, width);
    }
    from.map(|from| Row { from, end, width: wide, next: end, is_split: false })
}

/// How many lines these words take when they are this wide.
pub fn span_lines(spans: &[Span<'_>], room: i32) -> i32 {
    rows(spans, room).count() as i32
}

/// Letters that an app brings, each as a [`Drawing`]. They are for what the letters of the system cannot say: the digits
/// of a game, signs of its own. Words are written with ours, that a person already reads.
#[derive(Clone, Copy)]
pub struct Font<'a> {
    pub letters: &'a [(char, Drawing<'a>)],
    /// Between one letter and the next.
    pub gap: i32,
    /// How wide a space is, unless it is one of the letters.
    pub space: i32,
}

impl<'a> Font<'a> {
    pub const fn new(letters: &'a [(char, Drawing<'a>)]) -> Self {
        Self { letters, gap: 1, space: 3 }
    }

    fn find(&self, letter: char) -> Option<&'a Drawing<'a>> {
        self.letters.iter().find(|(name, _)| *name == letter).map(|(_, drawing)| drawing)
    }

    /// The box in the place of a letter that is not here. It is as large as the first one that is.
    fn unknown(&self) -> Area {
        self.letters.first().map_or(Area::new(0, 0, 0, 0), |(_, first)| Area::new(0, 0, first.width(), first.height()))
    }

    fn width_of(&self, letter: char) -> i32 {
        match self.find(letter) {
            Some(drawing) => drawing.width(),
            None if letter == ' ' => self.space,
            None => self.unknown().width,
        }
    }

    /// How wide the text is, without the gap after its last letter.
    pub fn width(&self, text: &str) -> i32 {
        text.chars().map(|letter| self.width_of(letter) + self.gap).sum::<i32>()
            - if text.is_empty() { 0 } else { self.gap }
    }
}

impl Canvas<'_> {
    /// Writes a text of several kinds of letters on as many lines as it takes, and says how many. The words are ours, so
    /// the picture is broken when the area has no room for all of them.
    pub fn write_spans(&mut self, spans: &[Span<'_>], area: Area, align: Align) -> i32 {
        let count = self.write_spans_from(spans, 0, area, align);
        if count > area.height / LINE {
            self.worsen(Fit::Broken);
        }
        count
    }

    /// The same for a text that the person goes through, with this line first. Only as many as have room are there, so
    /// a [`scroll_bar`](Self::scroll_bar) has to say that there are more.
    pub fn write_spans_from(&mut self, spans: &[Span<'_>], first: i32, area: Area, align: Align) -> i32 {
        let mut count = 0;
        for row in rows(spans, area.width) {
            let y = area.y + (count - first) * LINE;
            if count >= first && y + LINE <= area.bottom() {
                if row.is_split || row.width > area.width {
                    self.worsen(Fit::Broken);
                }
                self.write_spans_row(spans, &row, align.left(align.point(area), row.width), y);
            }
            count += 1;
        }
        count
    }

    fn write_spans_row(&mut self, spans: &[Span<'_>], row: &Row, x: i32, y: i32) {
        let mut left = x;
        for (at, span) in spans.iter().enumerate().take(row.end.0 + 1).skip(row.from.0) {
            let from = if at == row.from.0 { row.from.1 } else { 0 };
            let end = if at == row.end.0 { row.end.1 } else { span.text.len() };
            let text = span.text.get(from..end).unwrap_or("");
            if text.is_empty() {
                continue;
            }
            let (air, width) = (i32::from(span.is_inverted), span.weight.width(text));
            self.write(text, left + air, y + 1, Align::Left, span.weight);
            if span.is_inverted {
                self.fill(Area::new(left, y, width + 2, LINE), Ink::Flip);
            }
            left += width + 1 + 2 * air;
        }
    }

    /// Writes a name that may be longer than its place. Then it goes by, one line after the other, and rests at its end.
    /// What takes a held key waits for it, as on every other screen.
    pub fn write_name(&mut self, name: Name<'_>, area: Area, align: Align, weight: Weight) -> i32 {
        self.write_target(name.into(), area, align, weight)
    }

    /// Writes with the letters of an app, with their top at `y`. One that the app did not bring is an empty box.
    pub fn write_with(&mut self, font: &Font<'_>, text: &str, x: i32, y: i32, align: Align) {
        let mut left = align.left(x, font.width(text));
        let sight = self.columns_in_sight();
        for letter in text.chars() {
            let width = font.width_of(letter);
            let is_seen = left < sight.end && left.saturating_add(width) > sight.start;
            match font.find(letter) {
                Some(drawing) if is_seen => self.draw_letter(drawing, left, y),
                None if letter == ' ' => {}
                None if is_seen => {
                    self.worsen(Fit::Shortened);
                    self.frame(Area { x: left, y, ..font.unknown() }, self.ink());
                }
                _ => self.worsen(Fit::Broken),
            }
            left = left.saturating_add(width + font.gap);
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::{string::String, vec::Vec};

    use super::*;
    use crate::letters::wrap;

    /// Where one span ends says nothing about where a line does.
    #[test]
    fn a_text_in_spans_has_the_lines_of_the_whole() {
        let text = "Segure o cartão atrás do aparelho até o fim da leitura_de_todos-os-setores\n\
                    em 25/12/2026 14:30, a 433.92 MHz, ou abra portao.sub";
        for (room, cut) in (6..120).flat_map(|room| text.char_indices().map(move |(cut, _)| (room, cut))) {
            let spans = [&text[..cut], "", &text[cut..]].map(Span::new);
            let lines = rows(&spans, room).map(|row| {
                let part = |(at, span): (usize, &Span<'_>)| {
                    let from = if at == row.from.0 { row.from.1 } else { 0 };
                    let end = if at == row.end.0 { row.end.1 } else { span.text.len() };
                    String::from(&span.text[from..end])
                };
                spans.iter().enumerate().take(row.end.0 + 1).skip(row.from.0).map(part).collect::<String>()
            });
            let whole = wrap(text, room, Weight::Regular).collect::<Vec<_>>();
            assert_eq!(lines.collect::<Vec<_>>(), whole, "{room} {cut}");
        }
    }
}
