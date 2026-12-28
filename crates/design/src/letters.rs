// SPDX-License-Identifier: GPL-3.0-only

//! The interface's letter, in two weights, and the lighter one with one width for all of its letters. Capitals are 7 dots
//! tall, small letters 5, and tails go 2 below the line. Accents fit in what is left, so a line of text is always
//! [`LINE`] rows, from one above the capitals. Each letter is as wide as it needs, and every digit is 4 dots wide so that
//! a number does not move as it changes.

use core::fmt::Write as _;

use oxiflipper_quick::{self as quick, Accent, Break, Cut, Exact, Look, Widths, digest, past_spaces};

use crate::{
    canvas::{Area, Canvas},
    frame::{Fit, WIDTH},
    line::{Line, Text, cut},
    motion::STEP,
    theme::{Face, Room},
};

/// From the top of an accent to the end of a tail.
pub const LINE: i32 = 10;
/// The row of a line that the capitals start on.
pub(crate) const ABOVE: i32 = 1;
const MOST_COLUMNS: usize = 7;
const FIRST: u8 = b'!';
const COUNT: usize = 94;
/// Up to "ÿ", which is all that most texts have.
const LATIN: usize = 256;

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

/// One bit per dot in each column. The top of the capitals is bit 1. Behind the last one that has a dot there is nothing of
/// the letter. Only bold ones have more than five.
type Letter<const COLUMNS: usize = 5> = [u16; COLUMNS];

/// No dot of it says this.
const SPACE_WIDTH: u8 = 3;

const fn own_width(letter: &[u16]) -> u8 {
    let mut width = letter.len();
    while width > 0 && letter[width - 1] == 0 {
        width -= 1;
    }
    if width == 0 { SPACE_WIDTH } else { width as u8 }
}

/// Each letter of a text and its place in it, as `char_indices` gives them. What `core` has is made small in the firmware, and
/// takes four calls for each.
#[derive(Clone)]
pub(crate) struct Letters<'a> {
    text: &'a str,
    at: usize,
}

pub(crate) const fn letters(text: &str) -> Letters<'_> {
    letters_from(text, 0)
}

pub(crate) const fn letters_from(text: &str, at: usize) -> Letters<'_> {
    Letters { text, at }
}

/// The same without their places.
#[derive(Clone)]
pub(crate) struct OnlyLetters<'a>(Letters<'a>);

pub(crate) const fn only_letters(text: &str) -> OnlyLetters<'_> {
    OnlyLetters(letters(text))
}

impl Iterator for OnlyLetters<'_> {
    type Item = char;

    fn next(&mut self) -> Option<char> {
        self.0.next().map(|(_, letter)| letter)
    }
}

impl Iterator for Letters<'_> {
    type Item = (usize, char);

    fn next(&mut self) -> Option<(usize, char)> {
        let at = self.at;
        let first = *self.text.as_bytes().get(at)?;
        let letter = if first.is_ascii() { first.into() } else { quick::letter(self.text, at)? };
        self.at += letter.len_utf8();
        Some((at, letter))
    }
}

impl Weight {
    /// How wide the place of a letter is.
    const fn place_of(self, letter: &[u16]) -> u8 {
        if matches!(self, Self::Even) { CELL as u8 - 1 } else { own_width(letter) }
    }

    /// How wide each letter is with its accent.
    const fn widths(self) -> &'static Widths {
        match self {
            Self::Regular => &REGULAR_WIDTHS,
            Self::Bold => &BOLD_WIDTHS,
            Self::Even => &EVEN_WIDTHS,
        }
    }

    /// The same where no two letters may look the same. Nothing of that kind is in columns.
    const fn told_apart(self) -> &'static Widths {
        match self {
            Self::Regular | Self::Even => &REGULAR_APART,
            Self::Bold => &BOLD_APART,
        }
    }

    const fn find(self, character: char) -> Option<&'static [u16]> {
        let place = (character as usize).wrapping_sub(FIRST as usize);
        if place < COUNT {
            return Some(if matches!(self, Self::Bold) { &BOLD[place] } else { &REGULAR[place] });
        }
        Some(match character {
            ' ' | JOINED => &SPACE,
            '°' => &DEGREE,
            '·' => &MIDDLE_DOT,
            '•' => &BULLET,
            '…' => &ELLIPSIS,
            '−' => &MINUS,
            '␣' => &OPEN_BOX,
            '¬' => &NOT_SIGN,
            _ => return None,
        })
    }

    /// Whether this alphabet has the character, which it draws as an empty box if not, and it is none of the signs that are
    /// only ours and look like others: "…" is like three dots.
    pub(crate) fn has_in_names(self, character: char) -> bool {
        self.widths().has_in_names(character)
    }

    pub(crate) fn look(self, text: &str) -> Look {
        quick::look(text, self.widths())
    }

    pub(crate) fn width_of(self, character: char) -> i32 {
        self.widths().of(character)
    }

    /// The same, and whether a line may end at it.
    pub(crate) fn width_in_word(self, character: char) -> (i32, bool) {
        self.widths().of_word(character)
    }

    const fn measure(self) -> Widths {
        let mut widths = [None; LATIN];
        let mut code = 0;
        while code < LATIN {
            let (base, mark) = split(code as u8 as char);
            if let Some(letter) = self.find(base) {
                // An "i" is thinner than most of its accents.
                let mark = if let Some(mark) = mark { mark.rows(self).1 as u8 } else { 0 };
                let own = self.place_of(letter);
                widths[code] = Some(if mark > own { mark } else { own });
            }
            code += 1;
        }
        let mut signs = [0; quick::SIGNS.len()];
        let mut at = 0;
        while at < signs.len() {
            signs[at] = self.place_of(self.find(quick::SIGNS[at]).expect("each of our signs has its letter"));
            at += 1;
        }
        Widths::new(widths, signs, self.place_of(&UNKNOWN))
    }

    /// The same for each digit of the number of a letter that is not here: see [`spell`].
    const fn digit_widths(self) -> [u8; 16] {
        let mut widths = [0; 16];
        let mut digit = 0;
        while digit < widths.len() {
            let first = if digit < 10 { b'0' } else { b'a' - 10 };
            let letter = self.find((first + digit as u8) as char);
            widths[digit] = self.place_of(letter.expect("the digits are among the letters"));
            digit += 1;
        }
        widths
    }

    /// How wide the text is, without the gap after its last letter.
    pub fn width(self, text: &str) -> i32 {
        quick::width(text, self.widths(), i32::MAX)
    }

    /// The same for whoever only asks whether there is room for it. One that is wider than any display may be wider still.
    pub(crate) fn width_or_more(self, text: &str) -> i32 {
        quick::width(text, self.widths(), WIDER)
    }

    /// How wide the text is, when it is no wider than this. It looks at no more of a long one than it has to.
    pub(crate) fn width_within(self, text: &str, room: i32) -> Option<i32> {
        width_within(text, room, self.widths())
    }

    /// Where the text has to end to fit, on one line.
    fn end_within(self, text: &str, room: i32) -> usize {
        quick::end_within(text, 0, room, self.widths())
    }
}

/// Nobody asks how much wider than this a text is.
const WIDER: i32 = 2 * WIDTH as i32;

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

    /// On one line, as in [`Weight::width_or_more`].
    pub(crate) fn width(self, weight: Weight) -> i32 {
        if self.rule == Rule::Name && !is_plain(self.text, weight) && is_told_in_more(self.text, WIDER, 1, weight) {
            return WIDER + 1;
        }
        let told = self.told(weight);
        weight.width_or_more(told.as_ref().map_or(self.text, Text::as_str))
    }

    /// As [`tell_apart`] does it, for whoever only measures it. The digits of the number are all as wide.
    fn told(self, weight: Weight) -> Option<Text<MOST_BYTES>> {
        if self.rule == Rule::Name { tell_apart(self.text, weight, 0) } else { None }
    }

    /// How many lines it takes when it is this wide, up to [`TOO_MANY`].
    pub(crate) fn lines(self, room: i32, weight: Weight) -> i32 {
        self.lines_up_to(TOO_MANY as i32, room, weight)
    }

    /// The same for whoever has room for this many. It lays out no more of them.
    pub(crate) fn lines_up_to(self, most: i32, room: i32, weight: Weight) -> i32 {
        if self.rule == Rule::Name && !is_plain(self.text, weight) && is_told_in_more(self.text, room, most - 1, weight)
        {
            return most.max(0);
        }
        let told = self.told(weight);
        let pieces = self.pieces(told.as_ref(), room, weight);
        (pieces.take(most.max(0) as usize).count() as i32).min(most)
    }

    /// The lines themselves, of what [`Self::told`] gave.
    fn pieces<'t>(
        &'t self,
        told: Option<&'t Text<MOST_BYTES>>,
        room: i32,
        weight: Weight,
    ) -> impl Iterator<Item = Piece<'t>> {
        lines_of(told.map_or(self.text, Text::as_str), room, weight, self.rule.breaks()).take(TOO_MANY)
    }

    /// How many lines it takes, and how wide the last of them is.
    pub(crate) fn shape(self, room: i32, weight: Weight) -> (i32, i32) {
        let told = self.told(weight);
        let pieces = self.pieces(told.as_ref(), room, weight);
        let (count, last) = pieces.fold((0, ""), |(count, _), piece| (count + 1, piece.line));
        (count, weight.width(last))
    }

    /// Whether a line this wide ends in the middle of a word of it.
    pub(crate) fn is_split(self, room: i32) -> bool {
        splits_word(self.text, room, Weight::Regular)
    }

    /// Bold, unless that is what keeps a name from fitting in this many lines, or a word of it from being whole.
    pub(crate) fn weight(self, room: i32, lines: i32) -> Weight {
        let is_long = self.rule != Rule::Ours && self.lines_up_to(lines + 1, room, Weight::Bold) > lines;
        if is_long { Weight::Regular } else { whole_weight(self.text, room) }
    }

    /// A name with its middle cut, when it is longer than this.
    pub(crate) fn shortened_to(self, room: i32) -> Option<Line> {
        let is_long = self.is_from_outside() && Weight::Regular.width_within(self.text, room).is_none();
        is_long.then(|| shortened(self.text, room, Weight::Regular))
    }
}

/// The space between a number and its unit: "0.5 A" is read as one thing, so a line ends there only when both together are
/// wider than all of it. For words that are ours: where every letter of a name counts it is a sign like any other.
pub(crate) const JOINED: char = '\u{a0}';
/// Where a line may end. A file often has a name without spaces.
const fn is_break(letter: char) -> bool {
    matches!(letter, ' ' | '_' | '-' | '/')
}

/// What a word is made of. It knows no letter that the display does not have: the table with all that there are would take
/// 3 KB, and the updater has no room for it.
const fn is_in_word(letter: char) -> bool {
    matches!(letter, '0'..='9' | 'A'..='Z' | 'a'..='z' | '%' | '°' | '\u{c0}'..='\u{24f}')
}

/// Those that have none, one, two, and so on up to five letters, each without anything between them.
static UNITS_AND_MONTHS: [&[u8]; 6] = [
    b"",
    b"%ABVghms\xB0",
    b"GBHzKBMBcmdBkBmAmmmsmVus\xB0C\xB0F",
    b"GHzMHzbpmdBmkHzminJanFebMarAprMayJunJulAugSepOctNovDecjanfevmarabrmaijunjulagosetoutnovdez",
    b"baudbits",
    b"bytes",
];

/// Whether a unit or a month in either language comes next, which are one thing with the number before them.
fn is_unit_or_month(after: impl Iterator<Item = char>) -> bool {
    let (mut word, mut count) = ([0; 5], 0);
    for letter in after.take_while(|letter| is_in_word(*letter)) {
        let (Some(place), Ok(letter)) = (word.get_mut(count), u8::try_from(letter)) else { return false };
        *place = letter;
        count += 1;
    }
    let mut alike = UNITS_AND_MONTHS[count];
    while let Some((one, others)) = alike.split_at_checked(count.max(1)) {
        if one == &word[..count] {
            return true;
        }
        alike = others;
    }
    false
}

/// Whether this place is inside of something that is read as one: a date, "25/12/2026" or "25 Dec 2026", or a number and
/// its unit, "433.92 MHz". It takes the letter before the place, a space where there is none, and those after it.
pub(crate) fn is_between<I: Iterator<Item = char>>(before: char, at: char, after: impl Fn() -> I) -> bool {
    match at {
        '-' | '/' => before.is_ascii_digit() && after().next().is_some_and(|next| next.is_ascii_digit()),
        ' ' if before.is_ascii_digit() => is_unit_or_month(after()),
        // The year after its month.
        ' ' if before.is_ascii_alphabetic() => {
            let mut after = after();
            after.next() == Some('2')
                && after.next() == Some('0')
                && after.take_while(char::is_ascii_digit).count() == 2
        }
        _ => false,
    }
}

/// How long each line of a name that goes by stays, in milliseconds.
const LINE_TIME: u32 = 1000;

impl Rule {
    const fn breaks(self) -> Break {
        if matches!(self, Self::Ours) { Break::Words } else { Break::Names }
    }
}

/// One line of a text.
#[derive(Clone, Copy, Default)]
struct Piece<'a> {
    /// Where in the text it starts.
    from: usize,
    line: &'a str,
    /// [`SPLIT`] after a part of a word, and a space that is seen after a "-" or a dot. A name with a space there is
    /// another name than one without it, and their lines are the same.
    sign: &'static str,
}

impl<'a> Piece<'a> {
    fn letters(&self) -> impl Iterator<Item = char> + Clone + use<'a> {
        only_letters(self.line).chain(only_letters(self.sign))
    }
}

/// The lines of a text no wider than this, broken between words when it can be.
pub fn wrap(text: &str, room: i32, weight: Weight) -> impl Iterator<Item = &str> + Clone {
    lines_of(text, room, weight, Break::Words).map(|piece| piece.line)
}

/// The line of a text that starts here, as [`wrap`] has it. It starts with a letter: see [`past_spaces`]. So a long text is laid
/// out from any of its lines on, and nothing before it matters.
pub(crate) fn cut_words(text: &str, from: usize, room: i32, weight: Weight) -> Cut {
    quick::cut_words(text, from, room, weight.widths(), joins)
}

/// One line of a text that a machine reads, where every letter and every space counts.
#[derive(Clone, Copy)]
pub(crate) struct ExactLine<'a> {
    pub line: &'a str,
    /// What says how it goes on in the next one. Nothing is one space, or no space after a "-", "_" or "/".
    sign: &'static str,
    /// Whether it goes on from the one over it.
    pub goes_on: bool,
}

impl<'a> ExactLine<'a> {
    /// All of a text, which has room.
    pub const fn of(line: &'a str) -> Self {
        Self { line, sign: "", goes_on: false }
    }

    /// The line of a text that starts here, as [`quick::cut_exactly`] found it.
    pub fn cut(text: &'a str, from: usize, Cut { end, next }: Cut) -> Self {
        let (line, goes_on) = (cut(text, from..end), quick::goes_on(text, from));
        // The end of a line in the text itself is between the two.
        if next != end || end == text.len() {
            return Self { goes_on, ..Self::of(line) };
        }
        let (line, has_space) = line.strip_suffix(' ').map_or((line, false), |line| (line, true));
        let sign = match (has_space, line.is_empty() || ends_with_break(line)) {
            (true, true) => SEEN_SPACE,
            (false, false) => SPLIT,
            _ => "",
        };
        Self { line, sign, goes_on }
    }
}

/// Each of them is one byte, and no part of a longer letter is like one.
const fn is_break_byte(byte: u8) -> bool {
    is_break(byte as char)
}

fn ends_with_break(text: &str) -> bool {
    text.bytes().next_back().is_some_and(is_break_byte)
}

/// How a text that a machine reads is laid out. A line that goes on from the one over it starts this much further in, so
/// nobody takes it for a line of its own.
pub(crate) const fn exactly(weight: Weight, room: i32, further: i32, has_ends: bool) -> Exact {
    Exact { widths: weight.told_apart(), room, further, sign: SIGN_WIDTH, has_ends }
}

/// How wide a text is on one line, with every letter told apart, when it is no wider than this.
pub(crate) fn exact_width_within(text: &str, room: i32, weight: Weight) -> Option<i32> {
    width_within(text, room, weight.told_apart())
}

fn width_within(text: &str, room: i32, widths: &Widths) -> Option<i32> {
    Some(quick::width(text, widths, room)).filter(|width| *width <= room)
}

/// What each letter takes in a text whose letters are all as wide: the widest one and its gap.
pub const CELL: i32 = 6;

/// How a letter is written where every one counts. One that is not here has its number, always as long, so that no
/// other text looks the same.
fn spell(letter: char, weight: Weight, show: &mut dyn FnMut(char)) {
    if letter == ' ' || weight.has_in_names(letter) {
        return show(letter);
    }
    let code = u32::from(letter);
    let (boxes, digits) = quick::boxes_and_digits(code);
    (0..boxes).for_each(|_| show(char::REPLACEMENT_CHARACTER));
    (0..digits).rev().filter_map(|at| char::from_digit(code >> (4 * at) & 0xf, 16)).for_each(show);
}

fn lines_of(text: &str, room: i32, weight: Weight, at: Break) -> impl Iterator<Item = Piece<'_>> + Clone {
    let mut next = past_spaces(text, 0);
    core::iter::from_fn(move || {
        if next >= text.len() {
            return None;
        }
        let (from, end) = (next, line_end(text, next, room, weight, at));
        next = past_spaces(text, end);
        let sign = if at == Break::Words { "" } else { sign_at(text, from, end) };
        Some(Piece { from, line: without_end(cut(text, from..end)), sign })
    })
}

/// The line without the space that it ends at.
fn without_end(line: &str) -> &str {
    let line = line.trim_ascii_end();
    line.strip_suffix("\u{a0}").unwrap_or(line)
}

/// The text without the spaces and the ends of lines around it.
fn without_air(text: &str) -> &str {
    let is_seen = |byte: &u8| !matches!(byte, b' ' | b'\n');
    let from = text.as_bytes().iter().position(is_seen).unwrap_or(text.len());
    let end = text.as_bytes().iter().rposition(is_seen).map_or(from, |last| last + 1);
    cut(text, from..end)
}

/// What says how a name goes on when the line that starts at `from` ends here.
fn sign_at(text: &str, from: usize, end: usize) -> &'static str {
    let after = past_spaces(text, end);
    let Some(first) = text.as_bytes().get(after) else { return "" };
    let line = cut(text, from..end).trim_ascii_end();
    let has_space = from + line.len() < after;
    let joins = *first == b'.' || matches!(line.as_bytes().last(), Some(b'_' | b'-' | b'/' | b'.'));
    match (has_space, joins) {
        (true, true) => SEEN_SPACE,
        (false, false) => SPLIT,
        _ => "",
    }
}

/// See [`quick::Joins`].
fn joins(text: &str, at: usize) -> bool {
    let before = at.checked_sub(1).and_then(|before| text.as_bytes().get(before));
    before.is_some_and(|before| is_between((*before).into(), ' ', || cut(text, at + 1..).chars()))
}

/// Where the line of a text ends that starts here, when it is this wide.
fn line_end(text: &str, from: usize, room: i32, weight: Weight, way: Break) -> usize {
    let widths = weight.widths();
    let mut end = quick::line_end(text, from, room, widths, way, joins);
    if way != Break::Words {
        let sign = sign_at(text, from, end);
        if !sign.is_empty() && weight.width(cut(text, from..end).trim_ascii_end()) + 1 + weight.width(sign) > room {
            // Whatever it needs there has the same width.
            end = quick::end_within(text, from, room - 1 - weight.width(sign), widths);
        }
    }
    // At least one letter, or a line too narrow for any would never end.
    if end > from { end } else { from + quick::letter(text, from).map_or(0, char::len_utf8) }
}

/// More lines than any display has. Who only asks whether a text fits needs to know no more, and to lay out all of a text
/// that does not would take the time that everything else needs.
const TOO_MANY: usize = WIDTH / LINE as usize + 1;

/// How many lines a text takes, up to [`TOO_MANY`].
pub(crate) fn count_lines(text: &str, room: i32, weight: Weight) -> i32 {
    wrap(text, room, weight).take(TOO_MANY).count() as i32
}

/// Whether all of it can be read in this many lines, wherever they break.
pub(crate) fn fits(label: Label<'_>, room: i32, lines: i32, weight: Weight) -> bool {
    lines_of(label.text, room, weight, Break::Letters).nth(lines.max(0) as usize).is_none()
}

/// Whether its letters alone would have room there. When they do not, no way to break its lines helps, and that is known
/// sooner than from laying them out.
fn has_room(text: &str, room: i32, lines: i32, weight: Weight) -> bool {
    let mut left = lines.max(0) * (room + 1);
    only_letters(text).all(|letter| {
        // At the end of a line a space takes nothing, and a letter that is wider than the line is a line of its own.
        left -= if matches!(letter, ' ' | JOINED | '\t'..='\r') { 0 } else { weight.width_of(letter).min(room) + 1 };
        left >= 0
    })
}

/// Bold, unless only regular letters keep every word, date and number with its unit whole on lines this wide.
pub(crate) fn whole_weight(text: &str, room: i32) -> Weight {
    // In a text so long nobody looks for one thing, and to go through it takes time.
    const LONG: usize = 48;
    // Nor a number and its unit apart, or a date in words.
    let splits = |weight: Weight| quick::splits(text, room, weight.widths(), true, joins);
    if text.len() <= LONG && splits(Weight::Bold) && !splits(Weight::Regular) { Weight::Regular } else { Weight::Bold }
}

/// Whether a line this wide ends in the middle of a word.
pub(crate) fn splits_word(text: &str, room: i32, weight: Weight) -> bool {
    quick::splits(text, room, weight.widths(), false, joins)
}

/// The longest end of a text that fits in this many lines.
fn longest_end(text: &str, room: i32, lines: i32, weight: Weight) -> &str {
    let mut width = -1;
    let longest = text.char_indices().rev().map_while(|(at, letter)| {
        width += weight.width_of(letter) + 1;
        (width <= room * lines).then_some(at)
    });
    let from = longest.last().unwrap_or(text.len());
    let mut ends = cut(text, from..).char_indices().map(|(at, _)| cut(text, from + at..));
    ends.find(|end| wrap(end, room, weight).nth(lines as usize).is_none()).unwrap_or_default()
}

pub(crate) const MORE: &str = "…";
/// In the place of a space that nobody would see.
const SEEN_SPACE: &str = "␣";
/// After a part of a word.
const SPLIT: &str = "¬";
/// The room that either of them takes in a line, in both weights.
const SIGN_WIDTH: i32 = {
    let (space, split) = (own_width(&OPEN_BOX), own_width(&NOT_SIGN));
    if space > split { space } else { split }
} as i32
    + 1;

/// The person waits for a longer name to go by, and nobody reads more.
const MOST_BYTES: usize = 160;

/// Whether no other name looks like this one as it is. Then there is nothing to tell apart.
fn is_plain(name: &str, weight: Weight) -> bool {
    name.len() <= MOST_BYTES && {
        let look = weight.look(name);
        !look.has_unknown && !look.has_ours && !look.has_ends && !look.has_loose_space
    }
}

/// A name that would look like another, as it is told apart where OK acts on it. A space at its ends, or beside another
/// one, is made visible. When it has a letter that is not here, or is longer than anyone reads, a number made from all
/// of it comes last: its [`digest`].
fn tell_apart(name: &str, weight: Weight, number: u32) -> Option<Text<MOST_BYTES>> {
    if is_plain(name, weight) {
        return None;
    }
    let is_known = |letter| letter == ' ' || weight.has_in_names(letter);
    let mut told = Text::default();
    let mut is_whole = true;
    let mut before = ' ';
    let mut rest = name;
    loop {
        // Most of a name is letters that stay as they are.
        let room = told.room() - NUMBER;
        let mut plain = 0;
        for letter in only_letters(rest) {
            let end = plain + letter.len_utf8();
            if end > room || letter == ' ' || !weight.has_in_names(letter) {
                break;
            }
            plain = end;
        }
        let (own, after) = rest.split_at(plain);
        if plain > 0 {
            told.push_all(own);
            before = '.';
        }
        let Some(letter) = only_letters(after).next() else { break };
        rest = cut(after, letter.len_utf8()..);
        let is_lone = || before != ' ' && !matches!(rest.as_bytes().first(), None | Some(b' '));
        let shown = match letter {
            ' ' if !is_lone() => '␣',
            letter if is_known(letter) => letter,
            _ => char::REPLACEMENT_CHARACTER,
        };
        is_whole &= shown != char::REPLACEMENT_CHARACTER;
        if told.room() < shown.len_utf8() + NUMBER {
            is_whole = false;
            break;
        }
        told.push(shown);
        before = letter;
    }
    if !is_whole {
        // It cannot be full: its room was kept.
        let _ = write!(told, " #{:04X}", short_of(number));
    }
    Some(told)
}

/// What that number takes.
const NUMBER: usize = " #0000".len();

/// Whether that takes more lines than this for sure, by its letters alone. Whoever only measures a long name mostly needs
/// to know no more, and to tell it apart first takes longer.
fn is_told_in_more(name: &str, room: i32, lines: i32, weight: Weight) -> bool {
    let (mut kept, mut left) = (MOST_BYTES - NUMBER, lines.max(0) * (room + 1));
    for letter in only_letters(name) {
        let shown = match letter {
            ' ' => '␣',
            letter if weight.has_in_names(letter) => letter,
            _ => char::REPLACEMENT_CHARACTER,
        };
        let Some(rest) = kept.checked_sub(shown.len_utf8()) else { return false };
        kept = rest;
        // Most spaces stay one, and at the end of a line that takes nothing.
        left -= if letter == ' ' { 0 } else { weight.width_of(shown).min(room) + 1 };
        if left < 0 {
            return true;
        }
    }
    false
}

/// Tells a name from another one that would look the same.
pub(crate) fn number_of(name: &str) -> u32 {
    short_of(digest(0, name))
}

const fn short_of(number: u32) -> u32 {
    (number >> 16) ^ (number & 0xffff)
}

/// What the dots take from a line.
pub(crate) fn more(weight: Weight) -> i32 {
    weight.width(MORE) + 1
}

/// As much of the beginning as fits, with dots after it.
pub fn started(text: &str, room: i32, weight: Weight) -> Line {
    Line::from_format(format_args!("{}{MORE}", start_of(text, room - more(weight), weight)))
}

/// As much of both ends as fits, with dots between them. What is alike differs at the end.
pub(crate) fn shortened(text: &str, room: i32, weight: Weight) -> Line {
    let room = room - more(weight);
    let end = end_of(text, room, weight);
    let start = start_of(text, room - weight.width(end) - 1, weight);
    Line::from_format(format_args!("{start}{MORE}{end}"))
}

/// As much of the beginning as fits in one line.
fn start_of(text: &str, room: i32, weight: Weight) -> &str {
    cut(text, ..weight.end_within(text, room)).trim_ascii_end()
}

/// The end of a name that has only this line. It gets more than half, because it may be a number and what kind of file
/// it is. It starts with a word, when there is one that fits.
fn end_of(text: &str, room: i32, weight: Weight) -> &str {
    let end = longest_end(text, room * 3 / 5, 1, weight);
    let word_in =
        |part: &'_ str| part.bytes().position(is_break_byte).map(|at| part.len() - at - 1).filter(|length| *length > 0);
    // No letter takes less than two dots, so a word that fits is no longer than this.
    let near = text.char_indices().rev().take(room.max(0) as usize);
    let last_word = near.take_while(|(_, letter)| !is_break(*letter)).last();
    let last_word = last_word.map(|(at, _)| at).filter(|at| ends_with_break(cut(text, ..*at)));
    let last_word = last_word.map(|at| cut(text, at..));
    let is_whole = ends_with_break(cut(text, ..text.len() - end.len()));
    match word_in(end) {
        _ if is_whole => end,
        Some(length) => cut(text, text.len() - length..),
        None => last_word.filter(|word| !word.is_empty() && weight.width(word) <= room * 3 / 4).unwrap_or(end),
    }
}

impl Canvas<'_> {
    /// As [`Canvas::write`], in our own letters.
    pub(crate) fn write_ours(&mut self, text: &str, x: i32, y: i32, align: Align, weight: Weight) {
        let left = if align == Align::Left { x } else { align.left(x, weight.width(text)) };
        self.write_from(text, left, y, weight);
    }

    /// Says where the next letter would go. That is only sure to be out of sight when some of this text is.
    fn write_from(&mut self, text: &str, mut left: i32, y: i32, weight: Weight) -> i32 {
        if !self.is_line_in_sight(y) {
            self.lose(text);
            return left;
        }
        let sight = self.columns_in_sight();
        // Those before the edge are left out in one go, as most of a long text is.
        let before = cut(text, ..if left < sight.start { weight.end_within(text, sight.start - left) } else { 0 });
        if !before.is_empty() {
            self.lose(before);
            left += weight.width(before) + 1;
        }
        for (at, character) in letters_from(text, before.len()) {
            if left >= sight.end {
                // All that comes after it is lost as well.
                self.lose(cut(text, at..));
                break;
            }
            let width = weight.width_of(character);
            if left + width > sight.start {
                self.letter(character, width, left, y, weight);
            } else if character != ' ' {
                self.worsen(Fit::Broken);
            }
            left += width + 1;
        }
        left
    }

    /// Whether any row is in sight of a line with the top of its capitals here.
    const fn is_line_in_sight(&self, y: i32) -> bool {
        let sight = self.rows_in_sight();
        y - ABOVE < sight.end && y - ABOVE + LINE > sight.start
    }

    /// What is written where nobody sees it.
    fn lose(&mut self, text: &str) {
        if text.bytes().any(|byte| byte != b' ') {
            self.worsen(Fit::Broken);
        }
    }

    /// Writes on as many lines as it takes, and says how many. What happens when the area is too small for it depends
    /// on whose words they are: see [`Label`].
    pub fn write_lines<'a>(&mut self, label: impl Into<Label<'a>>, area: Area, align: Align, weight: Weight) -> i32 {
        self.write_label(label.into(), area, align, weight)
    }

    /// Writes what OK acts on. A name that is longer than its lines goes by, one line after the other, and stays at its
    /// end. On a single line both of its ends stay. Until then nothing that takes a held key is offered. With no line
    /// at all for it the picture is broken.
    pub(crate) fn write_target(&mut self, label: Label<'_>, area: Area, align: Align, weight: Weight) -> i32 {
        let Label { text, rule } = label;
        let name = if rule == Rule::Name { digest(0, text) } else { 0 };
        let told = if rule == Rule::Name { tell_apart(text, weight, name) } else { None };
        if rule == Rule::Name {
            self.add_name(text);
        }
        let text = told.as_ref().map_or(text, |told| told.as_str());
        let label = Label { text, rule };
        let most = area.height / LINE;
        // Nobody can tell what a thing with no name is.
        if rule == Rule::Name && text.is_empty() {
            self.worsen(Fit::Broken);
        }
        if most <= 0 && !text.is_empty() {
            self.worsen(Fit::Broken);
        }
        if rule != Rule::Name || most <= 0 || fits(label, area.width, most, weight) {
            if rule == Rule::Name {
                self.finish_name(name);
            }
            return self.write_label(label, area, align, weight);
        }
        // What the dots take from the last line comes whole on the line over it. With one line there is none over it,
        // so it is whole beside them.
        let room = if most == 1 { area.width - more(weight) } else { area.width };
        let lines = || lines_of(text, room, weight, Break::Letters);
        let over = lines().count() as i32 - most;
        let crate::Moment { age, name_late, .. } = self.moment();
        let age = if self.is_name_read(name) { u32::MAX } else { age.saturating_sub(name_late) };
        if age / LINE_TIME >= over as u32 {
            self.finish_name(name);
        }
        // The mark of what waits for it fills meanwhile.
        if age / LINE_TIME < over as u32 {
            self.moves(STEP);
        } else if most == 1 && age / LINE_TIME == over as u32 {
            self.moves(LINE_TIME - age % LINE_TIME);
        }
        // On one line, the end alone would not say which one it is.
        if most == 1 && age / LINE_TIME > over as u32 {
            return self.write_label(label, area, align, weight);
        }
        let first = (age / LINE_TIME).min(over as u32) as i32;
        for (Piece { from, line, sign }, row) in lines().skip(first as usize).zip(0..most) {
            let place = Area { y: area.y + row * LINE, height: LINE, ..area };
            if row + 1 == most && first < over {
                let cut = [start_of(cut(text, from..), area.width - more(weight), weight), MORE, ""];
                self.write_row(if most == 1 { [line, sign, MORE] } else { cut }, place, align, weight);
                self.worsen(Fit::Shortened);
                // `first` is not there yet, so this is under 100.
                self.pass_name((age * 100 / (over as u32 * LINE_TIME)) as u8);
            } else {
                self.write_row([line, sign, ""], place, align, weight);
            }
        }
        most
    }

    fn write_label(&mut self, Label { text, rule }: Label<'_>, area: Area, align: Align, weight: Weight) -> i32 {
        // An area can be taller than the display when what is over it had no room.
        let most = (area.height / LINE).min(TOO_MANY as i32 - 1);
        // Nobody sees the spaces around our words.
        let text = if rule == Rule::Ours { without_air(text) } else { text };
        // Between words, unless that is what keeps a name from fitting.
        let from = past_spaces(text, 0);
        // The same lines are counted and then written, so they are laid out once for both. One more than there is room for
        // says that they are too many.
        let mut pieces = [Piece::default(); TOO_MANY];
        let mut lay_out = |at| {
            let lines = lines_of(cut(text, from..), area.width, weight, at);
            pieces[..=most.max(0) as usize].iter_mut().zip(lines).map(|(place, piece)| *place = piece).count() as i32
        };
        let mut count = lay_out(rule.breaks());
        if rule == Rule::Name && count > most && has_room(text, area.width, most, weight) {
            count = lay_out(Break::Units);
            if count > most {
                count = lay_out(Break::Letters);
            }
            if count > most {
                lay_out(rule.breaks());
            }
        }
        let is_whole = match rule {
            _ if !cfg!(feature = "said") => true,
            Rule::Name => true,
            _ if count > most => false,
            Rule::Identity => {
                let look = weight.look(text);
                !look.has_unknown && !look.has_ours && !look.has_ends
            }
            Rule::Ours => !weight.look(text).has_unknown && !splits_word(text, area.width, weight),
        };
        if !is_whole {
            self.worsen(Fit::Broken);
        }
        let mut row = 0;
        let mut write = |canvas: &mut Self, parts| {
            canvas.write_row(parts, Area { y: area.y + row * LINE, height: LINE, ..area }, align, weight);
            row += 1;
        };
        if count <= most {
            let pieces = &pieces[..count as usize];
            // All of a text is in the same letters.
            let face = weight.face().filter(|face| {
                let fits = |piece: &Piece<'_>| self.fits_in_theme(piece.letters(), *face, area.width);
                self.theme().is_some() && is_whole && pieces.iter().all(fits)
            });
            if let Some(face) = face {
                for (piece, row) in pieces.iter().zip(0..) {
                    let place = Area { y: area.y + row * LINE, height: LINE, ..area };
                    self.write_piece(piece, place, align, weight, face);
                }
            } else {
                pieces.iter().for_each(|piece| write(self, [piece.line, piece.sign, ""]));
            }
            return count;
        }
        self.worsen(Fit::Shortened);
        let room = area.width - more(weight);
        // The lines before the one with the dots, which is the last one. Our own words lose their end.
        let before = match (rule, most) {
            (_, ..=0) => return 0,
            (Rule::Name, 1) => {
                let end = end_of(text, room, weight);
                let start = start_of(text, room - weight.width(end) - 1, weight);
                // At the end of a word, when that does not cost much.
                let word = start.bytes().rposition(is_break_byte).filter(|at| {
                    2 * at >= start.len() && !cut(text, start.len()..).bytes().next().is_some_and(is_break_byte)
                });
                write(self, [word.map_or(start, |at| cut(start, ..at)), MORE, end]);
                return 1;
            }
            (Rule::Name, _) => {
                // Its first words whole, and then as much of its end as there is room for.
                let mut from = 0;
                for piece in &pieces[..(most - most / 2) as usize] {
                    write(self, [piece.line, piece.sign, ""]);
                    from = piece.from + piece.line.len();
                }
                let end = longest_end(cut(text, from..), room, most / 2, weight);
                let dots = |at| if at == 0 { MORE } else { "" };
                wrap(end, room, weight).zip(0..).for_each(|(line, at)| write(self, [dots(at), line, ""]));
                return most;
            }
            _ => most - 1,
        };
        for (Piece { from, line, .. }, at) in lines_of(text, area.width, weight, Break::Words).zip(0..=before) {
            if at < before {
                write(self, ["", line, ""]);
            } else {
                write(self, [start_of(cut(text, from..), room, weight), MORE, ""]);
            }
        }
        most
    }

    /// One line of a text, in the letters of the theme.
    fn write_piece(&mut self, piece: &Piece<'_>, area: Area, align: Align, weight: Weight, face: Face) {
        let own = piece.letters().map(|letter| weight.width_of(letter) + 1).sum::<i32>().max(1) - 1;
        let room = Room { x: align.point(area), align, top: area.y, own, most: area.width };
        if !self.write_in_theme(piece.letters(), face, room) {
            self.write_row([piece.line, piece.sign, ""], area, align, weight);
        }
    }

    /// Up to three parts of one line, with the gap of a letter between them.
    fn write_row(&mut self, parts: [&str; 3], area: Area, align: Align, weight: Weight) {
        let width =
            || parts.map(|part| if part.is_empty() { 0 } else { weight.width(part) + 1 }).iter().sum::<i32>() - 1;
        let mut left = if align == Align::Left { area.x } else { align.left(align.point(area), width()) };
        for part in parts {
            left = self.write_from(part, left, area.y + ABOVE, weight);
        }
    }

    /// One line in which each letter has [`CELL`] dots, so that what is in columns stays in them.
    pub fn write_even(&mut self, line: &str, x: i32, y: i32) {
        let mut column = 0;
        for letter in line.chars() {
            if !matches!(letter, ' ' | '\t' | '\r') {
                self.letter(letter, CELL - 1, x + column * CELL, y, Weight::Even);
            }
            column = quick::column_after(letter, column);
        }
    }

    /// Every space that could be missed is made visible.
    pub(crate) fn write_exactly(&mut self, line: &ExactLine<'_>, x: i32, y: i32, weight: Weight) {
        if !self.is_line_in_sight(y) {
            // Here a space has dots as well.
            return if line.line.is_empty() { self.lose(line.sign) } else { self.worsen(Fit::Broken) };
        }
        let mut left = x;
        let mut write = |letter| {
            let width = weight.width_of(letter);
            self.letter(letter, width, left, y, weight);
            left += width + 1;
        };
        let mut before = ' ';
        for (at, letter) in letters(line.line) {
            let after = cut(line.line, at + letter.len_utf8()..).chars().next().unwrap_or(' ');
            if letter == ' ' && (before == ' ' || after == ' ') {
                write('␣');
            } else {
                spell(letter, weight, &mut write);
            }
            before = letter;
        }
        line.sign.chars().for_each(write);
    }

    /// A letter with the width that it has in this weight.
    fn letter(&mut self, character: char, width: i32, x: i32, y: i32, weight: Weight) {
        let (x, width, weight) = if weight == Weight::Even {
            let own = Weight::Regular.width_of(character);
            (x + (width - own) / 2, own, Weight::Regular)
        } else {
            (x, width, weight)
        };
        let (base, mark) = split(character);
        let letter = weight.find(base).unwrap_or_else(|| {
            self.worsen(Fit::Shortened);
            &UNKNOWN
        });
        let Some(mark) = mark else { return self.letter_columns(x, y - ABOVE, &letter[..width as usize]) };
        let is_above = mark != Mark::Cedilla;
        let (rows, wide) = mark.rows(weight);
        let (own, wide) = (weight.width_of(base) as usize, wide as usize);
        let width = width as usize;
        // The accent takes the place of the dot. A capital gives up its third row, which repeats the second, and the accent sits
        // on it.
        let (kept, raised) = match base {
            'i' if is_above => (!0b111, 0),
            'A'..='Z' if is_above => (!0b1111, 0b111),
            _ => (!0, 0),
        };
        let accent = Accent {
            rows,
            wide: wide as u32,
            top: if is_above { 0 } else { ABOVE as u32 + 7 },
            kept,
            raised,
            places: [(width - own) / 2, (width - wide + usize::from(mark == Mark::Acute)) / 2],
        };
        let mut columns = [0; MOST_COLUMNS];
        if !quick::put_on(&accent, &letter[..own], &mut columns) {
            self.worsen(Fit::Broken);
        }
        self.letter_columns(x, y - ABOVE, &columns[..width]);
    }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Acute,
    Grave,
    Circumflex,
    Tilde,
    Diaeresis,
    Cedilla,
}

impl Mark {
    /// Its two rows and its width.
    const fn rows(self, weight: Weight) -> ([u8; 2], i32) {
        let (rows, width) = match self {
            Self::Acute | Self::Cedilla => ([0b01, 0b10], 2),
            Self::Grave => ([0b10, 0b01], 2),
            Self::Circumflex => ([0b010, 0b101], 3),
            Self::Tilde => ([0b0101, 0b1010], 4),
            Self::Diaeresis => ([0b101, 0b000], 3),
        };
        match (weight, self) {
            (Weight::Bold, Self::Acute | Self::Cedilla | Self::Grave) => {
                ([rows[0] << 1 | rows[0], rows[1] << 1 | rows[1]], width + 1)
            }
            _ => (rows, width),
        }
    }
}

/// An accented letter as the letter and its mark, so that each needs drawing only once.
const fn split(character: char) -> (char, Option<Mark>) {
    if let 'À'..='ÿ' = character
        && let Some((capital, mark)) = ACCENTED[character as usize % ACCENTED.len()]
    {
        // A small letter is as far from its capital with an accent as without one.
        return ((capital | character as u8 & 0x20) as char, Some(mark));
    }
    (character, None)
}

/// The capitals from "À" on, in the order of their codes. The small letters come after them, in the same order.
#[rustfmt::skip]
static ACCENTED: [Option<(u8, Mark)>; 32] = {
    use Mark::{Acute, Cedilla, Circumflex, Diaeresis, Grave, Tilde};
    [
        Some((b'A', Grave)), Some((b'A', Acute)), Some((b'A', Circumflex)), Some((b'A', Tilde)),
        Some((b'A', Diaeresis)), None, None, Some((b'C', Cedilla)),
        Some((b'E', Grave)), Some((b'E', Acute)), Some((b'E', Circumflex)), Some((b'E', Diaeresis)),
        Some((b'I', Grave)), Some((b'I', Acute)), Some((b'I', Circumflex)), Some((b'I', Diaeresis)),
        None, Some((b'N', Tilde)), Some((b'O', Grave)), Some((b'O', Acute)),
        Some((b'O', Circumflex)), Some((b'O', Tilde)), Some((b'O', Diaeresis)), None,
        None, Some((b'U', Grave)), Some((b'U', Acute)), Some((b'U', Circumflex)),
        Some((b'U', Diaeresis)), None, None, None,
    ]
};

/// `top` is the first row of `rows`, counted from the top of the capitals.
const fn letter<const COLUMNS: usize>(top: i32, rows: &str) -> Letter<COLUMNS> {
    let rows = rows.as_bytes();
    let mut columns = [0; COLUMNS];
    let (mut at, mut row, mut column, mut width) = (0, top + ABOVE, 0, 0);
    while at < rows.len() {
        match rows[at] {
            b'/' => {
                assert!(width == 0 || column == width, "every row of a letter has the same width");
                row += 1;
                width = column;
                column = 0;
            }
            dot => {
                if dot == b'#' {
                    columns[column] |= 1 << row;
                }
                column += 1;
            }
        }
        at += 1;
    }
    assert!(width == 0 || column == width, "every row of a letter has the same width");
    assert!(columns[column - 1] != 0, "the last column of a letter has a dot");
    columns
}

/// Puts each letter in the place of its code, and refuses one that is missing or out of order.
const fn table<const COLUMNS: usize>(letters: &[(char, i32, &str); COUNT]) -> [Letter<COLUMNS>; COUNT] {
    let mut table = [[0; _]; COUNT];
    let mut at = 0;
    while at < COUNT {
        let (character, top, rows) = letters[at];
        assert!(character as usize == FIRST as usize + at, "the letters follow the order of ASCII");
        table[at] = letter(top, rows);
        at += 1;
    }
    table
}

static SPACE: Letter = [0; _];
static DEGREE: Letter = letter(0, ".#./#.#/.#.");
static MIDDLE_DOT: Letter = letter(4, "#");
static BULLET: Letter = letter(2, ".##./####/####/.##.");
static ELLIPSIS: Letter = letter(6, "#.#.#");
/// A space that would not be seen.
static OPEN_BOX: Letter = letter(5, "#.#/###");
/// A word goes on in the next line.
static NOT_SIGN: Letter = letter(4, "###/..#");
static MINUS: Letter = letter(4, "#####");
/// A letter this alphabet does not have. An empty box says so. A question mark would be a different text.
static UNKNOWN: Letter = letter(0, "#####/#...#/#...#/#...#/#...#/#...#/#####");

static REGULAR_WIDTHS: Widths = Weight::Regular.measure();
static BOLD_WIDTHS: Widths = Weight::Bold.measure();
static EVEN_WIDTHS: Widths = Weight::Even.measure();
static REGULAR_APART: Widths = Weight::Regular.measure().told_apart(&const { Weight::Regular.digit_widths() });
static BOLD_APART: Widths = Weight::Bold.measure().told_apart(&const { Weight::Bold.digit_widths() });

#[rustfmt::skip]
static REGULAR: [Letter; COUNT] = table(&[
    ('!', 0, "#/#/#/#/#/./#"),
    ('"', 0, "#.#/#.#"),
    ('#', 0, ".#.#./.#.#./#####/.#.#./#####/.#.#./.#.#."),
    ('$', 0, "..#../.####/#.#../.###./..#.#/####./..#.."),
    ('%', 0, "#..#/#..#/..#./.##./.#../#..#/#..#"),
    ('&', 0, ".##../#..#./#.#../.#.../#.#.#/#..#./.##.#"),
    ('\'', 0, ".#/.#/#."),
    ('(', 0, ".#/#./#./#./#./#./.#"),
    (')', 0, "#./.#/.#/.#/.#/.#/#."),
    ('*', 1, "#.#/.#./#.#"),
    ('+', 2, "..#../..#../#####/..#../..#.."),
    (',', 6, ".#/.#/#."),
    ('-', 4, "###"),
    ('.', 6, "#"),
    ('/', 0, "..#/..#/.#./.#./.#./#../#.."),
    ('0', 0, ".##./#..#/#..#/#..#/#..#/#..#/.##."),
    ('1', 0, "..#./.##./..#./..#./..#./..#./.###"),
    ('2', 0, ".##./#..#/...#/..#./.#../#.../####"),
    ('3', 0, ".##./#..#/...#/.##./...#/#..#/.##."),
    ('4', 0, "...#/..##/.#.#/#..#/####/...#/...#"),
    ('5', 0, "####/#.../###./...#/...#/#..#/.##."),
    ('6', 0, ".##./#.../#.../###./#..#/#..#/.##."),
    ('7', 0, "####/...#/...#/..#./..#./.#../.#.."),
    ('8', 0, ".##./#..#/#..#/.##./#..#/#..#/.##."),
    ('9', 0, ".##./#..#/#..#/.###/...#/...#/.##."),
    (':', 3, "#/././#"),
    (';', 2, ".#/../../.#/.#/#."),
    ('<', 1, "..#/.#./#../.#./..#"),
    ('=', 3, "###/.../###"),
    ('>', 1, "#../.#./..#/.#./#.."),
    ('?', 0, ".##./#..#/...#/..#./.#../..../.#.."),
    ('@', 0, ".###./#...#/#.###/#.#.#/#.###/#..../.###."),
    ('A', 0, ".##./#..#/#..#/####/#..#/#..#/#..#"),
    ('B', 0, "###./#..#/#..#/###./#..#/#..#/###."),
    ('C', 0, ".##./#..#/#.../#.../#.../#..#/.##."),
    ('D', 0, "###./#..#/#..#/#..#/#..#/#..#/###."),
    ('E', 0, "####/#.../#.../###./#.../#.../####"),
    ('F', 0, "####/#.../#.../###./#.../#.../#..."),
    ('G', 0, ".##./#..#/#.../#.##/#..#/#..#/.###"),
    ('H', 0, "#..#/#..#/#..#/####/#..#/#..#/#..#"),
    ('I', 0, "###/.#./.#./.#./.#./.#./###"),
    ('J', 0, "...#/...#/...#/...#/...#/#..#/.##."),
    ('K', 0, "#..#/#..#/#.#./##../#.#./#..#/#..#"),
    ('L', 0, "#.../#.../#.../#.../#.../#.../####"),
    ('M', 0, "#...#/##.##/#.#.#/#.#.#/#...#/#...#/#...#"),
    ('N', 0, "#...#/##..#/##..#/#.#.#/#..##/#..##/#...#"),
    ('O', 0, ".###./#...#/#...#/#...#/#...#/#...#/.###."),
    ('P', 0, "###./#..#/#..#/###./#.../#.../#..."),
    ('Q', 0, ".###./#...#/#...#/#...#/#.#.#/#..#./.##.#"),
    ('R', 0, "###./#..#/#..#/###./#.#./#..#/#..#"),
    ('S', 0, ".###/#.../#.../.##./...#/...#/###."),
    ('T', 0, "#####/..#../..#../..#../..#../..#../..#.."),
    ('U', 0, "#..#/#..#/#..#/#..#/#..#/#..#/.##."),
    ('V', 0, "#...#/#...#/#...#/#...#/.#.#./.#.#./..#.."),
    ('W', 0, "#...#/#...#/#...#/#.#.#/#.#.#/##.##/#...#"),
    ('X', 0, "#...#/#...#/.#.#./..#../.#.#./#...#/#...#"),
    ('Y', 0, "#...#/#...#/.#.#./..#../..#../..#../..#.."),
    ('Z', 0, "####/...#/...#/..#./.#../#.../####"),
    ('[', 0, "##/#./#./#./#./#./##"),
    ('\\', 0, "#../#../.#./.#./.#./..#/..#"),
    (']', 0, "##/.#/.#/.#/.#/.#/##"),
    ('^', 0, ".#./#.#"),
    ('_', 7, "####"),
    ('`', 0, "#./.#"),
    ('a', 2, ".##./...#/.###/#..#/.###"),
    ('b', 0, "#.../#.../###./#..#/#..#/#..#/###."),
    ('c', 2, ".##/#../#../#../.##"),
    ('d', 0, "...#/...#/.###/#..#/#..#/#..#/.###"),
    ('e', 2, ".##./#..#/####/#.../.###"),
    ('f', 0, ".##/#../###/#../#../#../#.."),
    ('g', 2, ".###/#..#/#..#/#..#/.###/...#/.##."),
    ('h', 0, "#.../#.../###./#..#/#..#/#..#/#..#"),
    ('i', 0, "#/./#/#/#/#/#"),
    ('j', 0, ".#/../.#/.#/.#/.#/.#/.#/#."),
    ('k', 0, "#.../#.../#..#/#.#./##../#.#./#..#"),
    ('l', 0, "#./#./#./#./#./#./.#"),
    ('m', 2, "##.#./#.#.#/#.#.#/#.#.#/#.#.#"),
    ('n', 2, "###./#..#/#..#/#..#/#..#"),
    ('o', 2, ".##./#..#/#..#/#..#/.##."),
    ('p', 2, "###./#..#/#..#/#..#/###./#.../#..."),
    ('q', 2, ".###/#..#/#..#/#..#/.###/...#/...#"),
    ('r', 2, "#.#/##./#../#../#.."),
    ('s', 2, ".###/#.../.##./...#/###."),
    ('t', 0, ".#./.#./###/.#./.#./.#./.##"),
    ('u', 2, "#..#/#..#/#..#/#..#/.###"),
    ('v', 2, "#...#/#...#/.#.#./.#.#./..#.."),
    ('w', 2, "#...#/#.#.#/#.#.#/#.#.#/.#.#."),
    ('x', 2, "#...#/.#.#./..#../.#.#./#...#"),
    ('y', 2, "#..#/#..#/#..#/#..#/.###/...#/.##."),
    ('z', 2, "####/..#./.#../#.../####"),
    ('{', 0, ".##/.#./.#./#../.#./.#./.##"),
    ('|', -1, "#/#/#/#/#/#/#/#/#"),
    ('}', 0, "##./.#./.#./..#/.#./.#./##."),
    ('~', 3, ".#.#/#.#."),
]);

#[rustfmt::skip]
static BOLD: [Letter<MOST_COLUMNS>; COUNT] = table(&[
    ('!', 0, "##/##/##/##/##/../##"),
    ('"', 0, "##.##/##.##"),
    ('#', 0, ".##.##./.##.##./#######/.##.##./#######/.##.##./.##.##."),
    ('$', 0, "..##../.#####/##.#../.####./..#.##/#####./..##.."),
    ('%', 0, "##.##/##.##/..##./.###./.##../##.##/##.##"),
    ('&', 0, ".###../##.##./##.##./.###../##.###/##.##./.###.#"),
    ('\'', 0, ".##/.##/##."),
    ('(', 0, ".##/##./##./##./##./##./.##"),
    (')', 0, "##./.##/.##/.##/.##/.##/##."),
    ('*', 1, "#.##.#/.####./#.##.#"),
    ('+', 2, "..##../..##../######/..##../..##.."),
    (',', 6, ".##/.##/##."),
    ('-', 4, "####"),
    ('.', 6, "##"),
    ('/', 0, "..##/..##/.##./.##./.##./##../##.."),
    ('0', 0, ".###./##.##/##.##/##.##/##.##/##.##/.###."),
    ('1', 0, "..##./.###./..##./..##./..##./..##./.####"),
    ('2', 0, ".###./##.##/...##/..##./.##../##.../#####"),
    ('3', 0, ".###./##.##/...##/.###./...##/##.##/.###."),
    ('4', 0, "...##/..###/.####/##.##/#####/...##/...##"),
    ('5', 0, "#####/##.../####./...##/...##/##.##/.###."),
    ('6', 0, ".###./##.../##.../####./##.##/##.##/.###."),
    ('7', 0, "#####/...##/...##/..##./..##./.##../.##.."),
    ('8', 0, ".###./##.##/##.##/.###./##.##/##.##/.###."),
    ('9', 0, ".###./##.##/##.##/.####/...##/...##/.###."),
    (':', 3, "##/../../##"),
    (';', 2, ".##/.../.../.##/.##/##."),
    ('<', 1, "..##/.##./##../.##./..##"),
    ('=', 3, "####/..../####"),
    ('>', 1, "##../.##./..##/.##./##.."),
    ('?', 0, ".###./##.##/...##/..##./.##../...../.##.."),
    ('@', 0, ".####./##..##/##.###/##.###/##.###/##..../.####."),
    ('A', 0, ".###./##.##/##.##/#####/##.##/##.##/##.##"),
    ('B', 0, "####./##.##/##.##/####./##.##/##.##/####."),
    ('C', 0, ".###./##.##/##.../##.../##.../##.##/.###."),
    ('D', 0, "####./##.##/##.##/##.##/##.##/##.##/####."),
    ('E', 0, "#####/##.../##.../####./##.../##.../#####"),
    ('F', 0, "#####/##.../##.../####./##.../##.../##..."),
    ('G', 0, ".####/##.../##.../##.##/##.##/##.##/.####"),
    ('H', 0, "##.##/##.##/##.##/#####/##.##/##.##/##.##"),
    ('I', 0, "####/.##./.##./.##./.##./.##./####"),
    ('J', 0, "...##/...##/...##/...##/...##/##.##/.###."),
    ('K', 0, "##.##/##.##/####./###../####./##.##/##.##"),
    ('L', 0, "##.../##.../##.../##.../##.../##.../#####"),
    ('M', 0, "##...##/###.###/#######/##.#.##/##...##/##...##/##...##"),
    ('N', 0, "##...##/###..##/####.##/##.####/##..###/##...##/##...##"),
    ('O', 0, ".####./##..##/##..##/##..##/##..##/##..##/.####."),
    ('P', 0, "####./##.##/##.##/####./##.../##.../##..."),
    ('Q', 0, ".####./##..##/##..##/##..##/##..##/##.##./.##.##"),
    ('R', 0, "####./##.##/##.##/####./####./##.##/##.##"),
    ('S', 0, ".####/##.../##.../.###./...##/...##/####."),
    ('T', 0, "######/..##../..##../..##../..##../..##../..##.."),
    ('U', 0, "##.##/##.##/##.##/##.##/##.##/##.##/.###."),
    ('V', 0, "##..##/##..##/##..##/##..##/##..##/.####./..##.."),
    ('W', 0, "##...##/##...##/##...##/##.#.##/##.#.##/#######/.##.##."),
    ('X', 0, "##..##/##..##/.####./..##../.####./##..##/##..##"),
    ('Y', 0, "##..##/##..##/.####./..##../..##../..##../..##.."),
    ('Z', 0, "#####/...##/..##./..##./.##../##.../#####"),
    ('[', 0, "###/##./##./##./##./##./###"),
    ('\\', 0, "##../##../.##./.##./.##./..##/..##"),
    (']', 0, "###/.##/.##/.##/.##/.##/###"),
    ('^', 0, ".##./#..#"),
    ('_', 7, "#####"),
    ('`', 0, "##./.##"),
    ('a', 2, ".###./...##/.####/##.##/.####"),
    ('b', 0, "##.../##.../####./##.##/##.##/##.##/####."),
    ('c', 2, ".###/##../##../##../.###"),
    ('d', 0, "...##/...##/.####/##.##/##.##/##.##/.####"),
    ('e', 2, ".###./##.##/#####/##.../.####"),
    ('f', 0, "..##/.##./####/.##./.##./.##./.##."),
    ('g', 2, ".####/##.##/##.##/##.##/.####/...##/.###."),
    ('h', 0, "##.../##.../####./##.##/##.##/##.##/##.##"),
    ('i', 0, "##/../##/##/##/##/##"),
    ('j', 0, ".##/.../.##/.##/.##/.##/.##/.##/##."),
    ('k', 0, "##.../##.../##.##/####./###../####./##.##"),
    ('l', 0, "##./##./##./##./##./##./.##"),
    ('m', 2, "######./##.#.##/##.#.##/##.#.##/##.#.##"),
    ('n', 2, "####./##.##/##.##/##.##/##.##"),
    ('o', 2, ".###./##.##/##.##/##.##/.###."),
    ('p', 2, "####./##.##/##.##/##.##/####./##.../##..."),
    ('q', 2, ".####/##.##/##.##/##.##/.####/...##/...##"),
    ('r', 2, "##.#/####/##../##../##.."),
    ('s', 2, ".####/##.../.###./...##/####."),
    ('t', 0, ".##./.##./####/.##./.##./.##./..##"),
    ('u', 2, "##.##/##.##/##.##/##.##/.####"),
    ('v', 2, "##.##/##.##/##.##/.###./..#.."),
    ('w', 2, "##...##/##.#.##/##.#.##/.#####./.##.##."),
    ('x', 2, "##.##/.###./..#../.###./##.##"),
    ('y', 2, "##.##/##.##/##.##/##.##/.####/...##/.###."),
    ('z', 2, "#####/...##/.###./##.../#####"),
    ('{', 0, "..##/.##./.##./##../.##./.##./..##"),
    ('|', -1, "##/##/##/##/##/##/##/##/##"),
    ('}', 0, "##../.##./.##./..##/.##./.##./##.."),
    ('~', 3, ".##.#/#.##."),
]);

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
        let letters = ('!'..='ü').filter(|letter| Weight::Regular.has_in_names(*letter)).collect::<Vec<_>>();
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
