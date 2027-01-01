// SPDX-License-Identifier: GPL-3.0-only

//! Text with more than one kind of letter: some of its words in another weight, or turned over, and letters that an app
//! brings.

use crate::{
    Drawing,
    canvas::{Area, Canvas},
    frame::{Fit, Ink},
    letters::{self, Align, JOINED, LINE, Name, Weight, is_between},
};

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

/// The letters of all the spans from a place on, each with its own.
struct Letters<'a> {
    spans: &'a [Span<'a>],
    at: usize,
    rest: letters::Letters<'a>,
}

fn letters<'a>(spans: &'a [Span<'a>], (at, start): Place) -> Letters<'a> {
    Letters { spans, at, rest: letters::letters_from(spans.get(at).map_or("", |span| span.text), start) }
}

impl Iterator for Letters<'_> {
    type Item = (Place, char);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some((byte, letter)) = self.rest.next() {
                return Some(((self.at, byte), letter));
            }
            let span = self.spans.get(self.at + 1)?;
            (self.at, self.rest) = (self.at + 1, letters::letters(span.text));
        }
    }
}

/// The lines of a text no wider than this. A line ends where that of our words does.
fn rows<'a>(spans: &'a [Span<'a>], room: i32) -> impl Iterator<Item = Row> {
    let mut next = Some((0, 0));
    core::iter::from_fn(move || {
        let row = row(spans, next?, room)?;
        next = Some(row.next);
        Some(row)
    })
}

/// Whether the letter before `after` joins what is around it: see [`is_between`].
fn is_joined(spans: &[Span<'_>], before: char, letter: char, after: Place) -> bool {
    is_between(before, letter, || letters(spans, after).map(|(_, letter)| letter))
}

fn row(spans: &[Span<'_>], start: Place, room: i32) -> Option<Row> {
    // Where it starts once it has a letter, and where the last one ends, with how wide it is there.
    let (mut from, mut end, mut wide) = (None, start, 0);
    // Where it can end before it is full, after a word or else within one.
    let (mut after_word, mut within_word) = (None, None);
    let (mut last, mut before_dot) = (' ', None);
    let (mut width, mut box_of) = (-1, None);
    // The spans one by one, because what each of them has is the same for all of its letters.
    for (at, span) in spans.iter().enumerate().skip(start.0) {
        for (byte, letter) in letters::letters_from(span.text, if at == start.0 { start.1 } else { 0 }) {
            let (place, after) = ((at, byte), (at, byte + letter.len_utf8()));
            let (own, may_end) = span.weight.width_in_word(letter);
            // Nearly all letters are inside of a word, and say nothing of where a line ends.
            let is_inside = !may_end && last != '.';
            if letter == '\n' {
                let (from, end) = from.map_or((place, place), |from| (from, end));
                return Some(Row { from, end, width: wide, next: after, is_split: false });
            }
            if letter == ' ' && from.is_none() {
                continue;
            }
            // The box has a dot of air on each side of its words.
            let air = if span.is_inverted && box_of.replace(at) != Some(at) { 2 } else { 0 };
            width += own + 1 + air;
            let before = core::mem::replace(&mut last, letter);
            match letter {
                _ if is_inside => {}
                ' ' | JOINED if letter == ' ' || from.is_some() => {
                    let word = if letter == JOINED || is_joined(spans, before, letter, after) {
                        &mut within_word
                    } else {
                        &mut after_word
                    };
                    *word = Some((end, wide, after));
                    continue;
                }
                '.' => before_dot = from.map(|_| (end, wide, place)),
                _ if before == '.' && letter.is_ascii_alphabetic() => within_word = before_dot.or(within_word),
                _ => {}
            }
            if width > room
                && let Some(from) = from
            {
                let word = after_word.or(within_word);
                let (end, width, next) = word.unwrap_or((end, wide, place));
                return Some(Row { from, end, width, next, is_split: word.is_none() });
            }
            // A sign alone on a line would belong to nothing.
            let can_end = may_end
                && from.is_some()
                && (letter == '_' || matches!(letter, '-' | '/') && !is_joined(spans, before, letter, after));
            from.get_or_insert(place);
            (end, wide) = (after, width);
            if can_end {
                within_word = Some((after, width, after));
            }
        }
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
        letters::only_letters(text).map(|letter| self.width_of(letter) + self.gap).sum::<i32>()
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
        for letter in letters::only_letters(text) {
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
                let letters = letters(&spans, row.from).take_while(|(place, _)| *place < row.end);
                letters.map(|(_, letter)| letter).collect::<String>()
            });
            let whole = wrap(text, room, Weight::Regular).collect::<Vec<_>>();
            assert_eq!(lines.collect::<Vec<_>>(), whole, "{room} {cut}");
        }
    }
}
