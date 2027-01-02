// SPDX-License-Identifier: GPL-3.0-only

//! The interface's letter, in two weights, and the lighter one with one width for all of its letters. Capitals are 7 dots
//! tall, small letters 5, and tails go 2 below the line. Accents fit in what is left, so a line of text is always
//! [`LINE`] rows, from one above the capitals. Each letter is as wide as it needs, and every digit is 4 dots wide so that
//! a number does not move as it changes. How each of them looks, and how far a text goes on a line, is in `crates/quick`.

use core::num::NonZeroU32;

use oxiflipper_quick::{
    self as quick, Break, Cut, EVEN, Exact, Hand, JOINED, at_least_one, digest, is_break, is_space,
    look::{BLANK, ENDS, LOOSE, OURS, UNKNOWN},
    part, past_spaces,
};

use crate::{
    canvas::{Area, Canvas, Way},
    frame::{Fit, WIDTH},
    line::{Line, Text, cut},
    motion::STEP,
    theme::Room,
};

/// From the top of an accent to the end of a tail.
pub const LINE: i32 = 10;
/// The row of a line that the capitals start on.
pub(crate) const ABOVE: i32 = 1;
/// What each letter takes in a text whose letters are all as wide: the widest one and its gap.
pub const CELL: i32 = EVEN + 1;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Weight {
    #[default]
    Regular,
    Bold,
    /// The regular letters, each in the middle of a place that is as wide for all of them. What is in one line is under
    /// what has the same place in the line over it.
    Even,
}

/// Which side of the point the text is on.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

impl Align {
    pub(crate) const fn point(self, area: Area) -> i32 {
        match self {
            Self::Left => area.x,
            Self::Center => area.x + area.width / 2,
            Self::Right => area.right(),
        }
    }

    pub(crate) const fn left(self, x: i32, width: i32) -> i32 {
        match self {
            Self::Left => x,
            Self::Center => x - width / 2,
            Self::Right => x - width,
        }
    }
}

impl Weight {
    pub(crate) const fn hand(self) -> Hand {
        match self {
            Self::Regular => Hand::Regular,
            Self::Bold => Hand::Bold,
            Self::Even => Hand::Even,
        }
    }

    /// The same where no two letters may look the same. Nothing of that kind is in columns.
    const fn told_apart(self) -> Hand {
        if let Self::Bold = self { Hand::BoldApart } else { Hand::Apart }
    }

    /// How wide the text is, without the gap after its last letter.
    pub fn width(self, text: &str) -> i32 {
        quick::width(text.as_bytes(), self.hand(), i32::MAX)
    }

    /// The same for whoever only asks whether there is room for it. One that is wider than any display may be wider still.
    pub(crate) fn width_or_more(self, text: &str) -> i32 {
        quick::width(text.as_bytes(), self.hand(), WIDER)
    }

    /// How wide the text is, when it is no wider than this. It looks at no more of a long one than it has to.
    pub(crate) fn width_within(self, text: &str, room: i32) -> Option<i32> {
        Some(quick::width(text.as_bytes(), self.hand(), room)).filter(|width| *width <= room)
    }

    /// The same for the letter with this code.
    pub(crate) fn width_of(self, code: u32) -> i32 {
        quick::wide(code, self.hand())
    }
}

/// Nobody asks how much wider than this a text is.
const WIDER: i32 = 2 * WIDTH as i32;

/// The letters of two texts, one after the other, each by its code.
pub(crate) fn codes<'a>(parts: [&'a [u8]; 2]) -> impl Iterator<Item = u32> + Clone + use<'a> {
    let (mut part, mut at) = (0, 0);
    core::iter::from_fn(move || {
        loop {
            if let Some((code, next)) = quick::code(parts.get(part)?, at) {
                at = next;
                return Some(code);
            }
            (part, at) = (part + 1, 0);
        }
    })
}

/// What a person, a file or a radio calls a thing. It can be of any length and in any alphabet. When there is no room
/// for all of it, its middle is left out, because names that are alike tend to differ at the end.
#[derive(Clone, Copy)]
pub struct Name<'a>(pub &'a str);

/// The words on something. A text by itself is ours, and it has to fit whole. A [`Name`] is not.
#[derive(Clone, Copy)]
pub struct Label<'a> {
    pub(crate) text: &'a str,
    pub(crate) rule: Rule,
}

/// What a text has to be to fit.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rule {
    /// Whole, with its words whole.
    Ours,
    /// Whole, but it may break anywhere: who asks for something, which has to be known to the last letter.
    Identity,
    Name,
}

impl Rule {
    const fn breaks(self) -> Break {
        if matches!(self, Self::Ours) { Break::Words } else { Break::Names }
    }
}

impl<'a> From<&'a str> for Label<'a> {
    fn from(text: &'a str) -> Self {
        Self { text, rule: Rule::Ours }
    }
}

impl<'a> From<Name<'a>> for Label<'a> {
    fn from(Name(text): Name<'a>) -> Self {
        Self { text, rule: Rule::Name }
    }
}

impl<'a> Label<'a> {
    pub const fn text(self) -> &'a str {
        self.text
    }

    /// Whether a person, a file, a tag or a radio said it, and not the firmware.
    pub const fn is_from_outside(self) -> bool {
        !matches!(self.rule, Rule::Ours)
    }

    /// Whether it is a [`Name`], and not our words.
    pub const fn is_name(self) -> bool {
        matches!(self.rule, Rule::Name)
    }

    /// On one line, with all of it told apart, as in [`Weight::width_or_more`].
    pub(crate) fn width(&self, weight: Weight) -> i32 {
        let mut told = Told::EMPTY;
        quick::width(told.tell(self, 0), weight.hand(), WIDER)
    }

    /// How many lines it takes when it is this wide, up to [`TOO_MANY`].
    pub(crate) fn lines(&self, room: i32, weight: Weight) -> i32 {
        self.lines_up_to(TOO_MANY as i32, room, weight)
    }

    /// The same for whoever has room for this many. It lays out no more of them.
    pub(crate) fn lines_up_to(&self, most: i32, room: i32, weight: Weight) -> i32 {
        self.shape_up_to(most, room, weight).0
    }

    /// How many lines it takes, and how wide the last of them is.
    pub(crate) fn shape(&self, room: i32, weight: Weight) -> (i32, i32) {
        self.shape_up_to(TOO_MANY as i32, room, weight)
    }

    fn shape_up_to(&self, most: i32, room: i32, weight: Weight) -> (i32, i32) {
        let mut told = Told::EMPTY;
        let text = told.tell(self, 0);
        let (count, last) = lay_up_to(text, 0, room, weight, self.rule.breaks(), most);
        (count, quick::width(part(text, last.from, last.end), weight.hand(), i32::MAX))
    }

    /// Bold, unless that is what keeps a name from fitting in this many lines, or a word of it from being whole.
    pub(crate) fn weight(&self, room: i32, lines: i32) -> Weight {
        let is_long = self.is_from_outside() && self.lines_up_to(lines + 1, room, Weight::Bold) > lines;
        if is_long { Weight::Regular } else { whole_weight(self.text, room) }
    }

    /// A name with its middle cut, when it is longer than this.
    pub(crate) fn shortened_to(&self, room: i32) -> Option<Line> {
        let is_long = self.is_from_outside() && Weight::Regular.width_within(self.text, room).is_none();
        is_long.then(|| shortened(self.text, room, Weight::Regular))
    }
}

pub(crate) const MORE: &str = "…";

/// What says how a name goes on in the next line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sign {
    None,
    /// In the place of a space that nobody would see: after a "-" or a dot. A name with a space there is another name than
    /// one without it, and their lines are the same.
    Space,
    /// After a part of a word.
    Split,
}

impl Sign {
    const fn text(self) -> &'static [u8] {
        match self {
            Self::None => b"",
            Self::Space => "␣".as_bytes(),
            Self::Split => "¬".as_bytes(),
        }
    }

    /// For the line from `from` to `end`.
    fn at(text: &[u8], from: usize, end: usize) -> Self {
        let after = past_spaces(text, end);
        let Some(first) = text.get(after) else { return Self::None };
        let line = part(text, from, end).trim_ascii_end();
        let has_space = from + line.len() < after;
        let joins = *first == b'.' || matches!(line.last(), Some(b'_' | b'-' | b'/' | b'.'));
        match (has_space, joins) {
            (true, true) => Self::Space,
            (false, false) => Self::Split,
            _ => Self::None,
        }
    }
}

/// More lines than any display has. Who only asks whether a text fits needs to know no more, and to lay out all of a text
/// that does not would take the time that everything else needs.
const TOO_MANY: usize = WIDTH / LINE as usize + 1;

/// Where one line of a text is in it, without the space that it ends at.
#[derive(Clone, Copy)]
struct Piece {
    from: usize,
    end: usize,
    sign: Sign,
}

impl Piece {
    const NONE: Self = Self { from: 0, end: 0, sign: Sign::None };
}

/// The lines of a text, for whoever writes them.
struct Lines<'t> {
    text: &'t [u8],
    weight: Weight,
    /// How many were laid out last.
    count: usize,
    at: [Piece; TOO_MANY],
}

impl<'t> Lines<'t> {
    const fn of(text: &'t [u8], weight: Weight) -> Self {
        Self { text, weight, count: 0, at: [Piece::NONE; TOO_MANY] }
    }

    /// Lays out the text from this byte on, up to this many lines of it, and says how many there are.
    #[inline(never)]
    fn lay(&mut self, from: usize, room: i32, way: Break, most: i32) -> i32 {
        let mut next = past_spaces(self.text, from);
        self.count = 0;
        for piece in self.at.iter_mut().take(most.max(0) as usize) {
            if next >= self.text.len() {
                break;
            }
            *piece = cut_piece(self.text, &mut next, room, self.weight.hand(), way);
            self.count += 1;
        }
        self.count as i32
    }

    /// Where the last line before this one ends, or the text begins.
    fn end_of(&self, count: i32) -> usize {
        count.checked_sub(1).and_then(|last| self.at.get(last as usize)).map_or(0, |last| last.end)
    }
}

/// The line that starts here, and where the next one does.
#[inline(never)]
fn cut_piece(text: &[u8], next: &mut usize, room: i32, hand: Hand, way: Break) -> Piece {
    let (from, mut end) = (*next, quick::line_end(text, *next, room, hand, way));
    let sign_at = |end: usize| if way == Break::Words { Sign::None } else { Sign::at(text, from, end) };
    let mut sign = sign_at(end);
    if sign != Sign::None {
        // Whatever it needs there has the same width.
        let with_sign = quick::end_within(text, from, room - quick::width(sign.text(), hand, room) - 1, hand);
        if with_sign < from + part(text, from, end).trim_ascii_end().len() {
            end = with_sign;
        }
    }
    if end <= from || sign != Sign::None {
        // A line too narrow for any letter would never end.
        end = at_least_one(text, from, end);
        sign = sign_at(end);
    }
    *next = past_spaces(text, end);
    Piece { from, end: trimmed(text, from, end), sign }
}

/// How many lines it would take, up to this many, and the last of these.
#[inline(never)]
fn lay_up_to(text: &[u8], from: usize, room: i32, weight: Weight, way: Break, most: i32) -> (i32, Piece) {
    let (mut next, mut count, mut last) = (past_spaces(text, from), 0, Piece::NONE);
    while count < most && next < text.len() {
        last = cut_piece(text, &mut next, room, weight.hand(), way);
        count += 1;
    }
    (count, last)
}

/// Where the line ends without the space that it ends at.
fn trimmed(text: &[u8], from: usize, end: usize) -> usize {
    let line = part(text, from, end).trim_ascii_end();
    from + line.strip_suffix("\u{a0}".as_bytes()).unwrap_or(line).len()
}

/// The lines of a text no wider than this, broken between words when it can be.
pub fn wrap(text: &str, room: i32, weight: Weight) -> impl Iterator<Item = &str> + Clone {
    let mut next = past_spaces(text.as_bytes(), 0);
    core::iter::from_fn(move || {
        let from = next;
        let line = (from < text.len()).then(|| cut_words(text, from, room, weight))?;
        next = line.next;
        Some(cut(text, from..trimmed(text.as_bytes(), from, line.end)))
    })
}

/// The line of a text that starts here, as [`wrap`] has it. It starts with a letter: see [`past_spaces`]. So a long text is laid
/// out from any of its lines on, and nothing before it matters.
pub(crate) fn cut_words(text: &str, from: usize, room: i32, weight: Weight) -> Cut {
    quick::cut_words(text.as_bytes(), from, room, weight.hand())
}

/// How many lines a text takes, up to [`TOO_MANY`].
#[inline(never)]
pub(crate) fn count_lines(text: &str, room: i32, weight: Weight) -> i32 {
    lay_up_to(text.as_bytes(), 0, room, weight, Break::Words, TOO_MANY as i32).0
}

/// How many lines a text takes, and how wide the widest of them is.
#[inline(never)]
pub(crate) fn extent(text: &str, room: i32, weight: Weight) -> (i32, i32) {
    let (mut count, mut widest) = (0, 0);
    for line in wrap(text, room, weight) {
        (count, widest) = (count + 1, weight.width(line).max(widest));
    }
    (count, widest)
}

/// Whether all of it can be read in this many lines, wherever they break.
pub(crate) fn fits(text: &str, room: i32, lines: i32, weight: Weight) -> bool {
    let lines = lines.max(0);
    lay_up_to(text.as_bytes(), 0, room, weight, Break::Letters, lines + 1).0 <= lines
}

/// Whether its letters alone would have room there. When they do not, no way to break its lines helps, and that is known sooner
/// than from laying them out.
fn has_room(text: &[u8], room: i32, lines: i32, weight: Weight) -> bool {
    let mut left = lines.max(0) * (room + 1);
    codes([text, b""]).all(|code| {
        // At the end of a line a space takes nothing, and a letter that is wider than the line is a line of its own.
        let is_space = code == JOINED.into() || code < 0x80 && is_space(code as u8);
        left -= if is_space { 0 } else { weight.width_of(code).min(room) + 1 };
        left >= 0
    })
}

/// Bold, unless only regular letters keep every word, date and number with its unit whole on lines this wide.
#[inline(never)]
pub(crate) fn whole_weight(text: &str, room: i32) -> Weight {
    // In a text so long nobody looks for one thing, and to go through it takes time.
    const LONG: usize = 48;
    let splits = |hand| quick::splits(text.as_bytes(), room, hand, true);
    if text.len() <= LONG && splits(Hand::Bold) && !splits(Hand::Regular) { Weight::Regular } else { Weight::Bold }
}

/// Whether a line this wide ends in the middle of a word.
pub(crate) fn splits_word(text: &str, room: i32, weight: Weight) -> bool {
    quick::splits(text.as_bytes(), room, weight.hand(), false)
}

/// The person waits for a longer name to go by, and nobody reads more.
const MOST_BYTES: usize = 160;
/// What the number of a name takes.
const NUMBER: usize = " #0000".len();

/// A name that would look like another, as it is told apart where OK acts on it. A space at its ends, or beside another
/// one, is made visible. When it has a letter that is not here, or is longer than anyone reads, a number made from all
/// of it comes last: its [`digest`].
struct Told(Text<MOST_BYTES>);

impl Told {
    const EMPTY: Self = Self(Text::EMPTY);

    /// The text of a label itself, when no other one looks like it. Whoever only measures it needs no number, because all of
    /// them are as wide.
    #[inline(never)]
    fn tell<'t>(&'t mut self, label: &Label<'t>, number: u16) -> &'t [u8] {
        let (Self(told), text) = (self, label.text.as_bytes());
        let is_plain = || text.len() <= MOST_BYTES && quick::look(text) & (UNKNOWN | OURS | ENDS | LOOSE) == 0;
        if !label.is_name() || is_plain() {
            return text;
        }
        // What stays as it is goes over in one piece. It begins at `from`.
        let (mut at, mut from, mut was_space, mut is_whole) = (0, 0, true, true);
        while let Some((code, next)) = quick::code(text, at) {
            let is_space = code == u32::from(b' ');
            let is_lone = !was_space && !matches!(text.get(next), None | Some(b' '));
            let is_known = quick::kind(code) == 0;
            let other = match () {
                () if is_space && !is_lone => Some(Sign::Space.text()),
                () if is_known => None,
                () => Some("\u{fffd}".as_bytes()),
            };
            is_whole &= is_known;
            if told.room() < at - from + other.map_or(next - at, <[u8]>::len) + NUMBER {
                is_whole = false;
                break;
            }
            if let Some(other) = other {
                told.put(part(text, from, at));
                told.put(other);
                from = next;
            }
            (at, was_space) = (next, is_space);
        }
        told.put(part(text, from, at));
        if !is_whole {
            told.put(b" #");
            told.put_hex(number.into(), 4);
        }
        told.as_bytes()
    }
}

/// Tells a name from another one that would look the same, in four digits.
pub(crate) const fn number_of(name: NonZeroU32) -> u16 {
    (name.get() >> 16 ^ name.get()) as u16
}

/// For the names that a person read: see [`NamesRead`](crate::NamesRead).
pub(crate) fn id_of(name: &str) -> NonZeroU32 {
    NonZeroU32::new(digest(0, name.as_bytes())).unwrap_or(NonZeroU32::MIN)
}

/// What the dots take from a line.
pub(crate) fn more(weight: Weight) -> i32 {
    weight.width(MORE) + 1
}

/// As much of the beginning as fits, with dots after it.
pub fn started(text: &str, room: i32, weight: Weight) -> Line {
    let end = start_of(text.as_bytes(), 0, room - more(weight), weight);
    Line::joined(&[cut(text, ..end), MORE])
}

/// As much of both ends as fits, with dots between them. What is alike differs at the end.
pub(crate) fn shortened(text: &str, room: i32, weight: Weight) -> Line {
    let (start, end) = ends_of(text.as_bytes(), room - more(weight), weight);
    Line::joined(&[cut(text, ..start), MORE, cut(text, end..)])
}

/// Where the start of a text ends that fits in one line from there on.
fn start_of(text: &[u8], from: usize, room: i32, weight: Weight) -> usize {
    from + part(text, from, quick::end_within(text, from, room, weight.hand())).trim_ascii_end().len()
}

/// Where the start of a name ends that has only this line, and where its end begins. The end gets more than half, because
/// it may be a number and what kind of file it is. It begins with a word, when there is one that fits.
fn ends_of(text: &[u8], room: i32, weight: Weight) -> (usize, usize) {
    let width = |from: usize| quick::width(part(text, from, text.len()), weight.hand(), room);
    let is_break_at = |at: &usize| text.get(*at).is_some_and(|byte| is_break(*byte));
    let at = longest_end(text, 0, room * 3 / 5, 1, weight);
    let end = if at > 0 && is_break_at(&(at - 1)) {
        at
    } else if let Some(word) = (at..text.len()).find(is_break_at) {
        if word + 1 < text.len() { word + 1 } else { at }
    } else {
        // No letter takes less than two dots or more than four bytes, so a word that fits is no longer than this.
        let near = at.saturating_sub(2 * room.max(0) as usize);
        let word = (near..at).rev().find(is_break_at).map_or(at, |before| before + 1);
        if width(word) <= room * 3 / 4 { word } else { at }
    };
    (start_of(text, 0, room - width(end) - 1, weight), end)
}

/// Where the longest end of a text begins that is behind `from` and fits in this many lines.
fn longest_end(text: &[u8], from: usize, room: i32, lines: i32, weight: Weight) -> usize {
    let mut at = quick::start_within(text, from, room * lines, weight.hand());
    while let Some((_, next)) = quick::code(text, at)
        && lay_up_to(text, at, room, weight, Break::Words, lines + 1).0 > lines
    {
        at = next;
    }
    at
}

/// One line of a text that a machine reads, where every letter and every space counts.
#[derive(Clone, Copy)]
pub(crate) struct ExactLine<'a> {
    line: &'a [u8],
    /// What says how it goes on in the next one. Nothing is one space, or no space after a "-", "_" or "/".
    sign: Sign,
    /// Whether it goes on from the one over it.
    pub goes_on: bool,
}

impl<'a> ExactLine<'a> {
    /// All of a text, which has room.
    pub const fn of(line: &'a str) -> Self {
        Self { line: line.as_bytes(), sign: Sign::None, goes_on: false }
    }

    /// The line of a text that starts here, as [`quick::cut_exactly`] found it.
    pub fn cut(text: &'a str, from: usize, Cut { end, next }: Cut) -> Self {
        let text = text.as_bytes();
        let (line, goes_on) = (part(text, from, end), quick::goes_on(text, from));
        // The end of a line in the text itself is between the two.
        if next != end || end == text.len() {
            return Self { line, sign: Sign::None, goes_on };
        }
        let (line, has_space) = line.strip_suffix(b" ").map_or((line, false), |line| (line, true));
        let sign = match (has_space, line.last().is_none_or(|last| is_break(*last))) {
            (true, true) => Sign::Space,
            (false, false) => Sign::Split,
            _ => Sign::None,
        };
        Self { line, sign, goes_on }
    }
}

/// How a text that a machine reads is laid out. A line that goes on from the one over it starts this much further in, so
/// nobody takes it for a line of its own.
pub(crate) const fn exactly(weight: Weight, room: i32, further: i32, has_ends: bool) -> Exact {
    Exact { hand: weight.told_apart(), room, further, has_ends }
}

/// How wide a text is on one line, with every letter told apart, when it is no wider than this.
pub(crate) fn exact_width_within(text: &str, room: i32, weight: Weight) -> Option<i32> {
    Some(quick::width(text.as_bytes(), weight.told_apart(), room)).filter(|width| *width <= room)
}

/// How long each line of a name that goes by stays, in milliseconds.
const LINE_TIME: u32 = 1000;

/// Where the lines of a text go, and how.
struct Written<'a> {
    area: &'a Area,
    align: Align,
    weight: Weight,
}

impl Canvas<'_> {
    /// Letters from there on, and where the next one would go, as far as anybody sees them: a text can be much longer.
    fn put(&mut self, text: &[u8], mut left: i32, y: i32, weight: Weight) -> i32 {
        let (columns, rows) = (self.columns_in_sight(), self.rows_in_sight());
        let end = if y - ABOVE < rows.end && y - ABOVE + LINE > rows.start { columns.end } else { i32::MIN };
        // Those before the edge are left out in one step, as most of a long text is.
        let (first, before) = if left < columns.start && left < end {
            quick::first_behind(text, columns.start - left, weight.hand())
        } else {
            (0, 0)
        };
        let mut at = first;
        left += before;
        while left < end
            && let Some((code, next)) = quick::code(text, at)
        {
            let is_space = code == u32::from(b' ');
            let wide = if is_space { weight.width_of(code) } else { self.letter(code, left, y, weight) };
            (at, left) = (next, left + wide + 1);
        }
        if part(text, 0, first).iter().chain(part(text, at, text.len())).any(|byte| *byte != b' ') {
            self.worsen(Fit::Broken);
        }
        left
    }

    /// One letter, with its capitals from this row on, and how wide it is.
    pub(crate) fn letter(&mut self, code: u32, x: i32, y: i32, weight: Weight) -> i32 {
        let letter = quick::draw(code, weight == Weight::Bold);
        if letter.is_unknown {
            self.worsen(Fit::Shortened);
        }
        let wide = letter.wide as i32;
        let (x, place) = if weight == Weight::Even { (x + (EVEN - wide) / 2, EVEN) } else { (x, wide) };
        if !self.strokes(x, y - ABOVE, &letter.columns[..letter.wide], Way::Down) {
            // One that is lost, or that falls where nobody can tell it from what is there.
            self.worsen(Fit::Broken);
        }
        place
    }

    /// As [`Canvas::write`], in our own letters.
    pub(crate) fn write_ours(&mut self, text: &str, x: i32, y: i32, align: Align, weight: Weight) {
        let left = if align == Align::Left { x } else { align.left(x, weight.width(text)) };
        self.put(text.as_bytes(), left, y, weight);
    }

    /// Up to three parts in one line of an area, with the gap of a letter between them.
    fn write_row(&mut self, parts: [&[u8]; 3], written: &Written<'_>, row: i32) {
        let Written { area, align, weight } = *written;
        let mut left = area.x;
        if align != Align::Left {
            let mut width = -1;
            for part in parts {
                width += if part.is_empty() { 0 } else { quick::width(part, weight.hand(), i32::MAX) + 1 };
            }
            left = align.left(align.point(*area), width);
        }
        for part in parts {
            left = self.put(part, left, area.y + row * LINE + ABOVE, weight);
        }
    }

    /// So many of the lines, from this row on, and what comes before the first of them.
    #[inline(never)]
    fn write_pieces(&mut self, lines: &Lines<'_>, count: i32, lead: &'static str, written: &Written<'_>, row: i32) {
        let mut lead = lead.as_bytes();
        for (piece, row) in lines.at.iter().zip(row..row + count) {
            self.write_row([lead, part(lines.text, piece.from, piece.end), piece.sign.text()], written, row);
            lead = b"";
        }
    }

    /// Writes what OK acts on. A name that is longer than its lines goes by, one line after the other, and stays at its
    /// end. On a single line both of its ends stay. Until then nothing that takes a held key is offered. With no line
    /// at all for it the picture is broken.
    #[inline(never)]
    pub(crate) fn write_target(&mut self, label: Label<'_>, area: Area, align: Align, weight: Weight) -> i32 {
        let most = area.height / LINE;
        // Nobody can tell what a thing with no name is.
        let is_empty = label.text.is_empty();
        if is_empty && label.is_name() || !is_empty && most <= 0 {
            self.worsen(Fit::Broken);
        }
        if !label.is_name() {
            return self.write_label(label, area, align, weight);
        }
        self.frame.said.names = digest(self.frame.said.names, label.text.as_bytes());
        let (name, mut told) = (id_of(label.text), Told::EMPTY);
        let text = told.tell(&label, number_of(name));
        if most <= 0 || lay_up_to(text, 0, area.width, weight, Break::Letters, most + 1).0 <= most {
            self.frame.said.names_read.add(name);
            return self.write_text(text, Rule::Name, &area, align, weight);
        }
        // What the dots take from the last line comes whole on the line over it. With one line there is none over it,
        // so it is whole beside them.
        let dots = more(weight);
        let room = if most == 1 { area.width - dots } else { area.width };
        let over = lay_up_to(text, 0, room, weight, Break::Letters, i32::MAX).0 - most;
        let crate::Moment { age, name_late, .. } = self.frame.moment;
        let (age, over) = (age.saturating_sub(name_late), over as u32);
        let first = if self.is_name_read(name) { u32::MAX } else { age / LINE_TIME };
        if first >= over {
            self.frame.said.names_read.add(name);
        } else {
            // The mark of what waits for it fills meanwhile.
            self.moves(STEP);
        }
        if most == 1 && first > over {
            // On one line, the end alone would not say which one it is.
            return self.write_text(text, Rule::Name, &area, align, weight);
        }
        if most == 1 && first == over {
            self.moves(LINE_TIME - age % LINE_TIME);
        }
        let (mut lines, mut from) = (Lines::of(text, weight), past_spaces(text, 0));
        for _ in 0..first.min(over) {
            cut_piece(text, &mut from, room, weight.hand(), Break::Letters);
        }
        let written = &Written { area: &area, align, weight };
        let whole = most - i32::from(first < over);
        lines.lay(from, room, Break::Letters, most);
        self.write_pieces(&lines, whole, "", written, 0);
        if whole < most {
            let Piece { from, end, sign } = lines.at[whole as usize];
            let (end, sign) = if most == 1 {
                (end, sign.text())
            } else {
                (start_of(text, from, area.width - dots, weight), &b""[..])
            };
            self.write_row([part(text, from, end), sign, MORE.as_bytes()], written, whole);
            self.worsen(Fit::Shortened);
            // `first` is not there yet, so this is under 100.
            self.frame.said.pass_name((age * 100 / (over * LINE_TIME)) as u8);
        }
        most
    }

    /// Writes at the top of an area, and leaves what is under that.
    pub(crate) fn write_down(&mut self, label: Label<'_>, area: &mut Area, align: Align, weight: Weight) {
        let lines = self.write_label(label, *area, align, weight);
        area.take_top(lines * LINE);
    }

    pub(crate) fn write_label(&mut self, label: Label<'_>, area: Area, align: Align, weight: Weight) -> i32 {
        let text = label.text.as_bytes();
        // Nobody sees the spaces around our words.
        let air = if label.rule == Rule::Ours { text.trim_ascii_end() } else { text };
        self.write_text(air, label.rule, &area, align, weight)
    }

    /// As many lines of a text as there is room for. Says how many it took.
    #[inline(never)]
    fn write_text(&mut self, text: &[u8], rule: Rule, area: &Area, align: Align, weight: Weight) -> i32 {
        // An area can be taller than the display when what is over it had no room.
        let most = (area.height / LINE).min(TOO_MANY as i32 - 1);
        let (hand, mut lines) = (weight.hand(), Lines::of(text, weight));
        // Between words, unless that is what keeps a name from fitting.
        let ways: &[Break] = match rule {
            Rule::Ours => &[Break::Words],
            Rule::Identity => &[Break::Names],
            Rule::Name => &[Break::Names, Break::Units, Break::Letters, Break::Names],
        };
        let mut count = 0;
        for way in ways {
            count = lines.lay(0, area.width, *way, most.max(0) + 1);
            if count <= most || rule == Rule::Name && !has_room(text, area.width, most, weight) {
                break;
            }
        }
        let is_whole = !cfg!(feature = "said")
            || match rule {
                Rule::Name => true,
                _ if count > most => false,
                Rule::Identity => quick::look(text) & (UNKNOWN | OURS | ENDS) == 0,
                Rule::Ours => quick::look(text) & UNKNOWN == 0 && !quick::splits(text, area.width, hand, false),
            };
        if !is_whole {
            self.worsen(Fit::Broken);
        }
        let written = &Written { area, align, weight };
        if count <= most {
            if !(is_whole && self.write_pieces_in_theme(&lines, written)) {
                self.write_pieces(&lines, count, "", written, 0);
            }
            return count;
        }
        self.worsen(Fit::Shortened);
        let room = area.width - more(weight);
        match (rule, most) {
            (_, ..=0) => return 0,
            (Rule::Name, 1) => {
                let (start, end) = ends_of(text, room, weight);
                // At the end of a word, when that does not cost much.
                let is_cut = text.get(start).is_none_or(|next| !is_break(*next));
                let word = part(text, 0, start).iter().rposition(|byte| is_break(*byte));
                let start = word.filter(|at| is_cut && 2 * at >= start).unwrap_or(start);
                self.write_row([part(text, 0, start), MORE.as_bytes(), part(text, end, text.len())], written, 0);
            }
            (Rule::Name, _) => {
                // Its first words whole, and then as much of its end as there is room for.
                let before = most - most / 2;
                self.write_pieces(&lines, before, "", written, 0);
                let from = longest_end(text, lines.end_of(before), room, most / 2, weight);
                let count = lines.lay(from, room, Break::Words, most / 2);
                self.write_pieces(&lines, count, MORE, written, before);
            }
            _ => {
                // Our own words lose their end.
                lines.lay(0, area.width, Break::Words, most);
                self.write_pieces(&lines, most - 1, "", written, 0);
                let from = lines.at[most as usize - 1].from;
                self.write_row(
                    [part(text, from, start_of(text, from, room, weight)), MORE.as_bytes(), b""],
                    written,
                    most - 1,
                );
            }
        }
        most
    }

    /// All of a text in the letters of the theme, when it has all of them and they have room. Says whether it did.
    fn write_pieces_in_theme(&mut self, lines: &Lines<'_>, written: &Written<'_>) -> bool {
        let Written { area, align, weight } = *written;
        let Some(face) = weight.face().filter(|_| self.theme().is_some()) else { return false };
        let (text, pieces) = (lines.text, lines.at.get(..lines.count).unwrap_or_default());
        let parts = |piece: &Piece| [part(text, piece.from, piece.end), piece.sign.text()];
        if !pieces.iter().all(|piece| self.fits_in_theme(parts(piece), face, area.width)) {
            return false;
        }
        for (piece, row) in pieces.iter().zip(0..) {
            let widths = parts(piece)
                .map(|part| if part.is_empty() { 0 } else { quick::width(part, weight.hand(), i32::MAX) + 1 });
            let own = widths.iter().sum::<i32>().max(1) - 1;
            let room = Room { x: align.point(*area), align, top: area.y + row * LINE, own, most: area.width };
            if !self.write_in_theme(parts(piece), face, room) {
                self.write_row([part(text, piece.from, piece.end), piece.sign.text(), b""], written, row);
            }
        }
        true
    }

    /// One line in which each letter has [`CELL`] dots, so that what is in columns stays in them.
    pub fn write_even(&mut self, line: &str, x: i32, y: i32) {
        let (mut column, mut at) = (0, 0);
        while let Some((code, next)) = quick::code(line.as_bytes(), at) {
            if !matches!(code, 0x20 | 0x09 | 0x0d) {
                self.letter(code, x + column * CELL, y, Weight::Even);
            }
            (at, column) = (next, quick::column_after(code, column));
        }
    }

    /// Every space that could be missed is made visible, and a letter that is not here has its number.
    pub(crate) fn write_exactly(&mut self, line: &ExactLine<'_>, x: i32, y: i32, weight: Weight) {
        let (text, mut left, mut at, mut was_space) = (line.line, x, 0, true);
        while let Some((code, next)) = quick::code(text, at) {
            let is_space = code == u32::from(b' ');
            let is_known = quick::kind(code) == 0;
            if is_space && (was_space || matches!(text.get(next), None | Some(b' '))) {
                left = self.put(Sign::Space.text(), left, y, weight);
            } else if is_known {
                left = self.put(part(text, at, next), left, y, weight);
            } else {
                let (boxes, digits) = quick::boxes_and_digits(code);
                for _ in 0..boxes {
                    left = self.put("\u{fffd}".as_bytes(), left, y, weight);
                }
                for digit in (0..digits).rev() {
                    left = self.put(&[quick::digit(code, digit)], left, y, weight);
                }
            }
            (at, was_space) = (next, is_space);
        }
        self.put(line.sign.text(), left, y, weight);
    }

    /// Whether the words of a key are there, and all of them can be read.
    pub(crate) fn need_words(&mut self, words: &str) {
        if quick::look(words.as_bytes()) & (UNKNOWN | ENDS | BLANK) != 0 {
            self.worsen(Fit::Broken);
        }
    }

    /// For words that are ours. What came from somewhere else is a [`Name`](crate::Name) or the value of a
    /// [`Fact`](crate::Fact) of [`Details`](crate::Details), which tell apart letters that we do not have and spaces
    /// that nobody would see. Here nothing does, so a picture where OK needs them is broken.
    pub(crate) fn need_clear(&mut self, words: &str) {
        if quick::look(words.as_bytes()) & (UNKNOWN | LOOSE) != 0 {
            self.frame.said.are_words_unclear = true;
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::{
        collections::{HashMap, HashSet},
        string::String,
        vec::Vec,
    };

    use super::*;
    use crate::{
        Action, Axis, Content, Detail, Frame, Icon, Key, List, Message, Moment, Pad, Picture, Question, Row, Side,
        Touch, Turn, View,
    };

    const NAMES: [&str; 14] = [
        "Gate''",
        "Gate\"",
        "Gate...",
        "Gate…",
        "Gate\n",
        "   ",
        "ворота",
        "вората",
        "ворота.sub",
        "Garage Door A",
        "Condominium A",
        "Mr. Gate - A_B-C.sub",
        "Basement_Entrance_Access_B.sub",
        "Basement_Entrance_Access_B_and_then_the_long_way round to the parking lot-on the.other side_1.sub",
    ];

    #[test]
    fn a_number_stays_with_its_unit() {
        let lines = |text, room| wrap(text, room, Weight::Bold).collect::<Vec<_>>();
        let (whole, unit) = (Weight::Bold.width("4.9\u{a0}V, 0.5"), Weight::Bold.width("0.5\u{a0}A"));
        assert_eq!(lines("4.9\u{a0}V, 0.5\u{a0}A", whole), ["4.9\u{a0}V,", "0.5\u{a0}A"]);
        // Only where both together have no room.
        assert_eq!(lines("0.5\u{a0}A", unit - 1), ["0.5", "A"]);
    }

    fn question(canvas: &mut Canvas<'_>, name: &str) {
        let answers = [Action::press("Keep"), Action::press("Rename"), Action::press("Delete")];
        let question =
            Question { icon: Icon::Trash, thing: Name(name), words: "", by: "", answers: &answers, selected: 2 };
        View::new("Delete it?", Content::Question(question)).draw(canvas);
    }

    /// It takes a press, and a reader outside gets the card.
    fn card(canvas: &mut Canvas<'_>, name: &str) {
        let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(Row::new(Name(name), Action::press("Use").sends()));
        };
        View::new("Cards", Content::List(List { count: 1, selected: 0, row: &row, empty: None })).draw(canvas);
    }

    fn list(canvas: &mut Canvas<'_>, name: &str) {
        let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| show(Row::new(Name(name), Action::hold("Send")));
        let list = List { count: 1, selected: 0, row: &row, empty: None };
        View::new("Remotes", Content::List(list)).draw(canvas);
    }

    fn title(canvas: &mut Canvas<'_>, name: &str) {
        let message = Message { picture: Picture::Icon(Icon::Gate), heading: "Hold OK", body: "", progress: None };
        let action = Some(Action::hold("Send"));
        View { action, ..View::new(Name(name), Content::Invite(message)) }.draw(canvas);
    }

    fn remote(canvas: &mut Canvas<'_>, name: &str) {
        let (vertical, horizontal) =
            (Axis::Adjust("Volume"), Axis::Pair(Some(Side::once("Mute")), Some(Side::once("Input"))));
        let pad = Pad { vertical, horizontal, center: Action::press("More"), pressed: None };
        View::new(Name(name), Content::Pad(pad)).draw(canvas);
    }

    /// The name, and the same with one space more or one letter less.
    fn alike(name: &str) -> impl Iterator<Item = String> {
        let places = name.char_indices().map(|(at, letter)| (at, at + letter.len_utf8()));
        let near = places.flat_map(move |(at, end)| {
            [[&name[..at], " ", &name[at..]].concat(), [&name[..at], &name[end..]].concat()]
        });
        near.chain([String::from(name), [name, " "].concat()])
    }

    #[test]
    fn no_two_names_look_the_same_before_ok_can_act_on_them() {
        type Draw = fn(&mut Canvas<'_>, &str);
        const HOLD: Touch = Touch::Hold(Key::Ok);
        let names = NAMES.into_iter().flat_map(alike).collect::<HashSet<_>>();
        let menu: Draw = |canvas, name| {
            let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::of([Action::hold("Delete"), Action::press("Details")][index]));
            };
            let list = List { count: 2, selected: 0, row: &row, empty: None };
            View::new(Name(name), Content::Menu(list)).draw(canvas);
        };
        let choice: Draw = |canvas, name| {
            let mode = Row::new("Mode", Action::press("Change").sends()).detail(Detail::Choice("Cool".into()));
            let list = List { count: 1, selected: 0, row: &|_, show| show(mode), empty: None };
            View::new(Name(name), Content::Menu(list)).draw(canvas);
        };
        let draws: [(Draw, Touch); 7] = [
            (question, HOLD),
            (list, HOLD),
            (title, HOLD),
            (menu, HOLD),
            (choice, Touch::Press(Key::Right)),
            (remote, Touch::Press(Key::Up)),
            (card, Touch::Press(Key::Ok)),
        ];
        for turn in Turn::ALL {
            for (draw, touch) in draws {
                let mut seen = HashMap::new();
                for name in &names {
                    let mut pictures = Vec::new();
                    // One second after the other, until OK can act on it.
                    loop {
                        assert!(pictures.len() < 30, "{name:?} is never whole");
                        let mut frame = Frame::new();
                        let moment = Moment { age: pictures.len() as u32 * LINE_TIME, ..Moment::default() };
                        draw(&mut Canvas::new(&mut frame, turn, moment), name);
                        pictures.push(frame.strips().flatten().copied().collect::<Vec<_>>());
                        if frame.offers(touch) || frame.sends(touch) {
                            break;
                        }
                    }
                    if let Some(other) = seen.insert(pictures, name) {
                        panic!("{turn:?}: {name:?} looks like {other:?}");
                    }
                }
                let mut frame = Frame::new();
                draw(&mut Canvas::new(&mut frame, turn, Moment::default()), "");
                assert!(!frame.offers(touch) && !frame.sends(touch), "nothing has a name");
            }
        }
    }

    #[test]
    fn a_name_that_was_read_in_a_list_does_not_go_by_on_its_remote() {
        let up = Touch::Press(Key::Up);
        for (turn, name) in Turn::ALL.into_iter().flat_map(|turn| NAMES.map(|name| (turn, name))) {
            let mut frame = Frame::new();
            let read = Moment { age: 60_000, ..Moment::default() };
            card(&mut Canvas::new(&mut frame, turn, read), name);
            let opened = Moment { names_read: frame.names_read(), ..Moment::default() };
            let mut frame = Frame::new();
            remote(&mut Canvas::new(&mut frame, turn, opened), name);
            assert!(frame.sends(up), "{turn:?} {name}");
        }
    }

    #[test]
    fn no_letters_look_like_others() {
        let letters = ('!'..='ü').filter(|letter| quick::kind(u32::from(*letter)) == 0).collect::<Vec<_>>();
        let pairs = letters.iter().flat_map(|first| letters.iter().map(move |second| [*first, *second]));
        let texts = letters.iter().map(|letter| String::from(*letter)).chain(pairs.map(String::from_iter));
        let texts = texts.collect::<Vec<_>>();
        for weight in [Weight::Regular, Weight::Bold] {
            let mut seen = HashMap::new();
            for text in &texts {
                let mut frame = Frame::new();
                Canvas::new(&mut frame, Turn::Landscape, Moment::default()).write(text, 1, 2, Align::Left, weight);
                let picture = frame.strips().take(2).flat_map(|strip| strip[..24].to_vec()).collect::<Vec<_>>();
                if let Some(other) = seen.insert(picture, text) {
                    panic!("{text} looks like {other}");
                }
            }
        }
    }
}
