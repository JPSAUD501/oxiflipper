// SPDX-License-Identifier: GPL-3.0-only

//! What a person reads: our words, what a script prints, and a file of any size, as text or byte by byte.

use crate::{
    canvas::{Area, Canvas},
    drawing,
    drawing::Drawing,
    frame::{Fit, Ink},
    letters::{Align, CELL, Cut, ExactLine, Exactly, LINE, Weight, after_spaces, cut_even, cut_words},
    line::{Text, cut},
    list::scroll_bar,
    value::{Lines, Place, Scroll, Sight},
};

/// Before a line that goes on from the one over it.
const GOES_ON: Drawing<'static> = drawing!("#...." "#..#." "#####" "...#.");

/// Something to read: see [`Scroll::touch`].
///
/// A file may be longer than what the device keeps of it. Then the page gets the part that is around
/// [`Scroll::place`], with [`before`](Self::before) and [`after`](Self::after). A page more on each side of that place
/// is enough for any key, and the next picture is of the part around the new one.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub reading: Reading<'a>,
    pub scroll: &'a Scroll,
    /// What we say about it, in a few words over it. A line parts the two, so nobody takes one for the other. Not over
    /// [`Reading::Bytes`].
    pub notes: &'a str,
    /// The bytes of the whole that are before this part of it, and after it.
    pub before: usize,
    pub after: usize,
    /// The line with this byte of the whole is in black: where a script stopped.
    pub mark: Option<usize>,
    /// What the person does not see from here: "New below".
    pub state: &'a str,
}

#[derive(Clone, Copy)]
pub enum Reading<'a> {
    /// Our words, and a text that is read from its start to its end.
    Words(&'a str),
    /// A file, or what a script prints: every letter is as wide as the others, so columns stay columns. Empty lines
    /// and the spaces at the start of a line are there.
    Columns(&'a str),
    Bytes(Bytes<'a>),
}

/// What is in a file or a memory, byte by byte.
#[derive(Clone, Copy)]
pub struct Bytes<'a> {
    /// All of them, and not only the ones that are at hand.
    pub count: usize,
    /// One that was not read is "??", and never a zero.
    pub byte: &'a dyn Fn(usize) -> Option<u8>,
    /// What a row begins with, from its first byte: the number of a page of a card. It has room for three digits. Its
    /// place in the whole when there is none.
    pub name: Option<&'a dyn Fn(usize) -> Text<8>>,
}

impl<'a> Page<'a> {
    /// Our words, or the text that OK runs.
    pub const fn new(text: &'a str, scroll: &'a Scroll) -> Self {
        Self::of(Reading::Words(text), scroll)
    }

    pub const fn of(reading: Reading<'a>, scroll: &'a Scroll) -> Self {
        Self { reading, scroll, notes: "", before: 0, after: 0, mark: None, state: "" }
    }

    /// `is_exact` is for what OK runs: then no two texts look the same.
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, is_exact: bool) {
        let mut area = canvas.area();
        if canvas.is_portrait() && !self.state.is_empty() {
            let foot = area.take_bottom(LINE + 1);
            canvas.write_lines(self.state, foot.inset(2, 0), Align::Center, Weight::Regular);
        }
        // Its lines are one text, and it is read letter by letter.
        let canvas = &mut canvas.part(area).in_theme(None);
        match self.reading {
            Reading::Bytes(bytes) => {
                if is_exact || !self.notes.is_empty() {
                    canvas.worsen(Fit::Broken);
                }
                self.draw_bytes(canvas, &bytes);
            }
            Reading::Words(text) => self.draw_text(canvas, text, false, is_exact),
            Reading::Columns(text) => {
                if is_exact {
                    canvas.worsen(Fit::Broken);
                }
                self.draw_text(canvas, text, true, false);
            }
        }
    }

    fn draw_text(&self, canvas: &mut Canvas<'_>, text: &str, is_even: bool, is_exact: bool) {
        if !is_even {
            // OK runs all of it, and not only what is in sight.
            canvas.aim_with(text);
        }
        let room = canvas.width() - 8;
        let written = match (is_even, is_exact) {
            (true, _) => Written::Evenly { cells: (canvas.width() - BAR - 1) / CELL },
            (_, true) => {
                let further = GOES_ON.width() + 3;
                Written::Exactly(Exactly { room, further, weight: Weight::Regular, has_ends: true })
            }
            _ => Written::Words,
        };
        let notes = if self.before == 0 { self.notes } else { "" };
        let lines = Read { notes, text, before: self.before, room, written };
        let height = canvas.height();
        let Sight { first, from, furthest, count, passes } = self.scroll.sight(&lines, canvas, self.after == 0);

        let (mut y, mut next, mut seen) = (0, from, (usize::MAX, 0));
        // Where the line is that has the mark, if it is in sight.
        let mut marked = None;
        while let Some(at @ (of, start)) = next {
            let (tall, after) = lines.after(at);
            if y + tall > height {
                break;
            }
            lines.draw(canvas, at, y + 1);
            if of == 1 {
                seen = (seen.0.min(start), start);
                marked = if self.mark.is_some_and(|mark| start <= mark) { Some(y) } else { marked };
            }
            (y, next) = (y + tall, after);
        }
        // The last line before the mark has it, unless the mark is under all that is in sight.
        let is_past = self.mark.zip(next).is_some_and(|(mark, (_, next))| next <= mark);
        if let Some(y) = marked.filter(|_| !is_past) {
            canvas.fill(Area::new(0, y, canvas.width() - BAR, LINE), Ink::Flip);
        }
        if let Some(passes) = passes {
            let area = Area { width: canvas.width() - BAR, ..canvas.area() };
            canvas.again(area, |canvas| {
                let left = passes.left;
                passes.lines(&lines, height).for_each(|(at, y)| lines.draw(canvas, at, y + 1));
                if let Some(y) = marked.filter(|_| !is_past) {
                    canvas.fill(Area { y: y + left, height: LINE, ..area }, Ink::Flip);
                }
            });
        }
        if self.before + self.after > 0 {
            // How many lines there are in the whole is not known, so the bar goes by the bytes.
            let start = seen.0.min(seen.1);
            bar(canvas, start, seen.1 - start, self.before + text.len() + self.after);
        } else if furthest > 0 {
            bar(canvas, first, count - furthest, count);
        }
    }

    fn draw_bytes(&self, canvas: &mut Canvas<'_>, bytes: &Bytes<'_>) {
        // Four, two by two, or eight, each one by itself: so many dots from one to the next, and more in the middle.
        let (across, pair, middle) = if canvas.is_portrait() { (4, 11, 2) } else { (8, 12, 1) };
        let place = |at: usize| at as i32 * pair + if at >= across / 2 { middle } else { 0 };
        // Beside the line that parts them from their places.
        let air = if canvas.is_portrait() { 3 } else { 5 };
        let left = canvas.width() - BAR - place(across - 1) - Weight::Regular.width("00");
        let (count, shown) = (bytes.count.div_ceil(across), (canvas.height() / LINE) as usize);
        let first = self.scroll.first_of(count, across, shown);
        let draw_row = |canvas: &mut Canvas<'_>, row: usize, y: i32| {
            let from = row * across;
            let name = bytes.name.map_or_else(|| place_of(from, bytes.count, across), |name| name(from));
            if Weight::Regular.width(name.as_str()) > left - air {
                canvas.worsen(Fit::Broken);
            }
            canvas.write(name.as_str(), left - air, y, Align::Right, Weight::Regular);
            for at in 0..across.min(bytes.count - from) {
                let pair = (bytes.byte)(from + at).map_or(Text::<8>::from_format(format_args!("??")), |byte| {
                    Text::from_format(format_args!("{byte:02X}"))
                });
                canvas.write(pair.as_str(), left + place(at), y, Align::Left, Weight::Regular);
            }
            if self.mark.is_some_and(|mark| (from..from + across).contains(&mark)) {
                canvas.fill(Area::new(0, y - 1, canvas.width() - BAR, LINE), Ink::Flip);
            }
        };
        let y_of = |row: usize| 1 + (row as i32).wrapping_sub(first as i32).wrapping_mul(LINE);
        (first..count.min(first + shown)).for_each(|row| draw_row(canvas, row, y_of(row)));
        let off = canvas.scroll_text((1, first * across), &|(_, byte)| Some(y_of(byte / across)));
        if off != 0 {
            let area = Area { width: canvas.width() - BAR, height: shown as i32 * LINE + 1, ..canvas.area() };
            canvas.again(area, |canvas| {
                let more = (off.abs() / LINE + 1) as usize;
                for row in first.saturating_sub(more)..count.min(first + shown + more) {
                    draw_row(canvas, row, y_of(row) + off);
                }
            });
        }
        for y in (0..canvas.height()).step_by(2) {
            canvas.dot(left - (air + 1) / 2, y, Ink::Flip);
        }
        if count > shown {
            bar(canvas, first, shown, count);
        }
    }
}

/// What the bar at the right takes.
const BAR: i32 = 3;

/// Where a byte is, in as many digits as there is room for. In a whole that needs more they are the last ones.
fn place_of(at: usize, count: usize, across: usize) -> Text<8> {
    match (across, count) {
        (4, _) => Text::from_format(format_args!("{:03X}", at & 0xfff)),
        (_, ..=0x1_0000) => Text::from_format(format_args!("{at:04X}")),
        _ => Text::from_format(format_args!("{:05X}", at & 0xf_ffff)),
    }
}

fn bar(canvas: &mut Canvas<'_>, first: usize, shown: usize, count: usize) {
    // The bar has fewer dots than that, and a file has more bytes than fit in its sums.
    let by = (count >> 16).max(1);
    let [first, shown, count] = [first, shown, count].map(|bytes| (bytes / by) as i32);
    let place = canvas.area().take_right(BAR);
    scroll_bar(&mut canvas.part(place), first, shown, count);
}

/// The text of a [`Page`], in lines. Its notes are the first text, with the line under them at their end, and what is read
/// is the second.
struct Read<'a> {
    notes: &'a str,
    text: &'a str,
    /// Where the text starts in the whole.
    before: usize,
    room: i32,
    written: Written,
}

#[derive(Clone, Copy)]
enum Written {
    Words,
    Exactly(Exactly),
    Evenly { cells: i32 },
}

impl Lines for Read<'_> {
    fn first(&self) -> Option<Place> {
        if self.notes.is_empty() {
            return self.first_of_text();
        }
        Some((0, self.notes.len() - after_spaces(self.notes).len()))
    }

    #[inline]
    fn after(&self, (of, start): Place) -> (i32, Option<Place>) {
        if of > 0 {
            return (LINE, self.cut(start).next.map(|next| (1, start + next)));
        }
        if start == self.notes.len() {
            return (3, self.first_of_text());
        }
        let next = self.cut_note(start).next.map_or(self.notes.len(), |next| start + next);
        (LINE, Some((0, next)))
    }
}

impl<'a> Read<'a> {
    fn first_of_text(&self) -> Option<Place> {
        let rest = if let Written::Words = self.written { after_spaces(self.text) } else { self.text };
        (!rest.is_empty()).then_some((1, self.before + self.text.len() - rest.len()))
    }

    fn cut_note(&self, start: usize) -> Cut {
        cut_words(cut(self.notes, start..), self.room, Weight::Regular)
    }

    #[inline]
    fn rest(&self, start: usize) -> &'a str {
        cut(self.text, start - self.before..)
    }

    #[inline]
    fn cut(&self, start: usize) -> Cut {
        match self.written {
            Written::Words => cut_words(self.rest(start), self.room, Weight::Regular),
            Written::Exactly(exactly) => exactly.cut(self.rest(start), self.goes_on(start)),
            Written::Evenly { cells } => cut_even(self.rest(start), cells - self.indent(start)),
        }
    }

    /// How many letters further to the right a line begins that goes on from the one over it, so that it looks like none of
    /// its own.
    fn indent(&self, start: usize) -> i32 {
        self.goes_on(start).into()
    }

    /// Whether the line that starts here goes on from the one over it, and is none of the text itself.
    #[inline(always)]
    fn goes_on(&self, start: usize) -> bool {
        let before = (start - self.before).checked_sub(1).and_then(|before| self.text.as_bytes().get(before));
        before.is_some_and(|before| *before != b'\n')
    }

    fn draw(&self, canvas: &mut Canvas<'_>, (of, start): Place, y: i32) {
        if of == 0 && start == self.notes.len() {
            let area = Area::new(0, y - 1, canvas.width() - BAR - 1, 3);
            return canvas.part(area).rule(1);
        }
        let (rest, end) = if of == 0 {
            (cut(self.notes, start..), self.cut_note(start))
        } else {
            (self.rest(start), self.cut(start))
        };
        let line = cut(rest, ..end.end);
        match self.written {
            Written::Exactly(exactly) if of > 0 => {
                let line = ExactLine::cut(rest, end, self.goes_on(start));
                if line.goes_on {
                    canvas.draw(&GOES_ON, 2, y + 1);
                }
                canvas.write_exactly(&line, if line.goes_on { 2 + exactly.further } else { 2 }, y, Weight::Regular);
            }
            Written::Evenly { .. } if of > 0 => canvas.write_even(line, 1 + CELL * self.indent(start), y),
            _ => canvas.write(line.trim_ascii_end(), 2, y, Align::Left, Weight::Regular),
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use crate::{Content, Frame, Key, Moment, Touch, Turn, View};

    fn draw(page: Page<'_>, turn: Turn) -> Frame {
        let mut frame = Frame::new();
        View::new("demo.js", Content::Page(page)).draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
        frame
    }

    /// What prints goes on, and only the person leaves its end.
    #[test]
    fn a_page_stays_at_the_end_until_the_person_goes_up_and_again_from_there() {
        const LINES: &str =
            "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\neleven\ntwelve\nthirteen\nfourteen\n";
        for turn in Turn::ALL {
            let scroll = Scroll::end();
            let part = |lines: usize, after: usize| {
                let end = LINES.split_inclusive('\n').take(lines).map(str::len).sum();
                draw(Page { after, ..Page::of(Reading::Columns(&LINES[..end]), &scroll) }, turn)
            };
            let of = |lines| part(lines, 0);
            assert!(of(13) != of(14) && scroll.is_at_end());
            scroll.touch(Touch::Press(Key::Up));
            let left = of(13);
            assert!(!scroll.is_at_end() && left == of(13));
            scroll.touch(Touch::Press(Key::Down));
            part(13, 1);
            assert!(!scroll.is_at_end(), "the end of what is at hand is not the end of the file");
            scroll.touch(Touch::Press(Key::Up));
            of(13);
            scroll.touch(Touch::Press(Key::Down));
            of(13);
            assert!(scroll.is_at_end() && of(13) != of(14));
        }
    }

    /// Only a part of a file is at hand, and another one after each key.
    #[test]
    fn a_file_in_parts_looks_as_it_does_whole() {
        let mut file = std::string::String::new();
        (0..3000).for_each(|line| file += &std::format!("{line}: {}\n", "word ".repeat(line * 7 % 13)));
        for turn in Turn::ALL {
            let (whole, parts) = (Scroll::default(), Scroll::default());
            for step in 0..600 {
                let from = file[..parts.place().saturating_sub(600)].rfind('\n').map_or(0, |at| at + 1);
                let to = file[..file.len().min(parts.place() + 1200)].rfind('\n').map_or(file.len(), |at| at + 1);
                let part = Page {
                    before: from,
                    after: file.len() - to,
                    ..Page::of(Reading::Columns(&file[from..to]), &parts)
                };
                draw(part, turn);
                draw(Page::of(Reading::Columns(&file), &whole), turn);
                assert_eq!(parts.place(), whole.place(), "{turn:?} {step}");
                let key = if step % 5 == 4 { Key::Up } else { [Key::Right, Key::Down][step % 2] };
                [&whole, &parts].into_iter().for_each(|scroll| scroll.touch(Touch::Press(key)));
            }
        }
    }

    #[test]
    fn a_text_and_its_bytes_are_at_the_same_place() {
        let file = "0123456789abcdef".repeat(200);
        let byte = |at: usize| file.as_bytes().get(at).copied();
        for turn in Turn::ALL {
            let scroll = Scroll::at(1603);
            let bytes = Bytes { count: file.len(), byte: &byte, name: None };
            for _ in 0..3 {
                draw(Page::of(Reading::Bytes(bytes), &scroll), turn);
                draw(Page::of(Reading::Columns(&file), &scroll), turn);
            }
            assert_eq!(scroll.place(), 1603);
            scroll.touch(Touch::Press(Key::Down));
            draw(Page::of(Reading::Bytes(bytes), &scroll), turn);
            assert!((1600..=1616).contains(&scroll.place()));
        }
    }
}
