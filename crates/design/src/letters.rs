// SPDX-License-Identifier: GPL-3.0-only

//! The interface's letter, in two weights, and the lighter one with one width for all of its letters. Capitals are 7 dots
//! tall, small letters 5, and tails go 2 below the line. Accents fit in what is left, so a line of text is always
//! [`LINE`] rows, from one above the capitals. Each letter is as wide as it needs, and every digit is 4 dots wide so that
//! a number does not move as it changes.

use core::fmt::Write as _;

use crate::{
    canvas::{Area, Canvas},
    frame::{Fit, WIDTH, digest},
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
/// Beside the width of a letter that is not here, which is that of its box.
const IS_BOX: u8 = 0x80;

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

/// One bit per dot in each column. The top of the capitals is bit 1.
#[derive(Clone, Copy)]
struct Letter {
    columns: [u16; MOST_COLUMNS],
    width: u8,
}

/// Each letter of a text and its place in it, as `char_indices` gives them. A picture goes through a long text many times, and
/// nearly all of it is one byte for each letter. What `core` has is made small in the firmware, and takes four calls for each.
#[derive(Clone)]
pub(crate) struct Letters<'a> {
    text: &'a str,
    at: usize,
}

pub(crate) const fn letters(text: &str) -> Letters<'_> {
    Letters { text, at: 0 }
}

/// The same without their places.
#[derive(Clone)]
pub(crate) struct OnlyLetters<'a>(Letters<'a>);

pub(crate) const fn only_letters(text: &str) -> OnlyLetters<'_> {
    OnlyLetters(letters(text))
}

impl Iterator for OnlyLetters<'_> {
    type Item = char;

    #[inline(always)]
    fn next(&mut self) -> Option<char> {
        self.0.next().map(|(_, letter)| letter)
    }
}

impl Iterator for Letters<'_> {
    type Item = (usize, char);

    /// In the firmware each loop has it in its place, and an app has less room than time.
    #[cfg_attr(feature = "said", inline(always))]
    fn next(&mut self) -> Option<(usize, char)> {
        let at = self.at;
        let first = *self.text.as_bytes().get(at)?;
        if first.is_ascii() {
            self.at = at + 1;
            return Some((at, first.into()));
        }
        let (letter, length) = long_letter(self.text.as_bytes(), at)?;
        self.at = at + length;
        Some((at, letter))
    }
}

/// A letter of two to four bytes, and how many it has. The first byte says that, and each of the others has six bits.
#[inline(never)]
fn long_letter(text: &[u8], at: usize) -> Option<(char, usize)> {
    let first = *text.get(at)?;
    let length = first.leading_ones() as usize;
    let own = u32::from(first) & (0x7f >> length);
    let code = text.get(at + 1..at + length)?.iter().fold(own, |code, byte| code << 6 | u32::from(byte & 0x3f));
    Some((char::from_u32(code)?, length))
}

impl Weight {
    const fn table(self) -> &'static [Letter; COUNT] {
        match self {
            Self::Regular | Self::Even => &REGULAR,
            Self::Bold => &BOLD,
        }
    }

    /// How wide the place of a letter is.
    const fn place_of(self, letter: &Letter) -> u8 {
        if matches!(self, Self::Even) { CELL as u8 - 1 } else { letter.width }
    }

    /// How wide each letter is with its accent, by its code. One that is not here has [`IS_BOX`]. The even ones are the
    /// regular ones, and their places need no table.
    const fn widths(self) -> &'static [u8; LATIN] {
        match self {
            Self::Regular | Self::Even => &REGULAR_WIDTHS,
            Self::Bold => &BOLD_WIDTHS,
        }
    }

    const fn find(self, character: char) -> Option<&'static Letter> {
        let place = (character as usize).wrapping_sub(FIRST as usize);
        if place < COUNT {
            return Some(&self.table()[place]);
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

    /// Whether this alphabet has the character, which it draws as an empty box if not.
    #[inline(always)]
    pub(crate) fn has(self, character: char) -> bool {
        match self.widths().get(character as usize) {
            Some(width) => *width < IS_BOX,
            None => matches!(character, '•'..='␣') && self.find(character).is_some(),
        }
    }

    /// The same, without the signs that are only ours and look like others: "…" is like three dots.
    pub(crate) fn has_in_names(self, character: char) -> bool {
        character.is_ascii_graphic() || self.has(character) && !is_only_ours(character)
    }

    /// A picture measures each letter of a long text a few times, so for most of them this only looks in a table.
    #[inline(always)]
    pub(crate) fn width_of(self, character: char) -> i32 {
        if matches!(self, Self::Even) {
            return CELL - 1;
        }
        match self.widths().get(character as usize) {
            Some(width) => (width & !IS_BOX).into(),
            None if matches!(character, '•'..='␣') => self.width_of_sign(character),
            None => UNKNOWN.width.into(),
        }
    }

    #[inline(never)]
    fn width_of_sign(self, character: char) -> i32 {
        self.find(character).unwrap_or(&UNKNOWN).width.into()
    }

    /// The same as [`Self::find`], which nobody has to ask about the letters of another alphabet.
    #[inline]
    const fn sign(self, character: char) -> Option<&'static Letter> {
        if matches!(character, '\0'..='ÿ' | '•'..='␣') { self.find(character) } else { None }
    }

    /// See [`spelled_width`].
    const fn spelled(self) -> &'static [u8; LATIN] {
        match self {
            Self::Regular => &REGULAR_SPELLED,
            Self::Bold => &BOLD_SPELLED,
            Self::Even => &EVEN_SPELLED,
        }
    }

    const fn measure(self) -> [u8; LATIN] {
        let mut widths = [self.place_of(&UNKNOWN) | IS_BOX; LATIN];
        let mut code = 0;
        while code < LATIN {
            let (base, mark) = split(code as u8 as char);
            if let Some(letter) = self.find(base) {
                // An "i" is thinner than most of its accents.
                let mark = if let Some(mark) = mark { mark.rows(self).1 as u8 } else { 0 };
                let own = self.place_of(letter);
                widths[code] = if mark > own { mark } else { own };
            }
            code += 1;
        }
        widths
    }

    /// The same for each digit of the number of a letter that is not here: see [`spell`].
    const fn digit_widths(self) -> [u8; 16] {
        let mut widths = [0; 16];
        let mut digit = 0;
        while digit < widths.len() {
            let first = if digit < 10 { b'0' } else { b'a' - 10 };
            widths[digit] = self.place_of(&self.table()[first as usize + digit - FIRST as usize]);
            digit += 1;
        }
        widths
    }

    /// How wide the text is, without the gap after its last letter.
    pub fn width(self, text: &str) -> i32 {
        only_letters(text).map(|character| self.width_of(character) + 1).sum::<i32>().max(1) - 1
    }

    /// The same for whoever only asks whether there is room for it. One that is wider than any display may be wider still.
    pub(crate) fn width_or_more(self, text: &str) -> i32 {
        let mut width = -1;
        for character in only_letters(text) {
            width += self.width_of(character) + 1;
            if width > WIDER {
                break;
            }
        }
        width.max(0)
    }

    /// How wide the text is, when it is no wider than this. It looks at no more of a long one than it has to.
    pub(crate) fn width_within(self, text: &str, room: i32) -> Option<i32> {
        width_within(text, room, |letter| self.width_of(letter) + 1)
    }

    /// Where the text has to end to fit, on one line.
    fn end_within(self, text: &str, room: i32) -> usize {
        let mut width = -1;
        letters(text)
            .find_map(|(at, character)| {
                width += self.width_of(character) + 1;
                (width > room || character == '\n').then_some(at)
            })
            .unwrap_or(text.len())
    }
}

const fn is_only_ours(character: char) -> bool {
    matches!(character, JOINED | '•' | '…' | '−' | '␣' | '¬')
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
        if self.rule == Rule::Name && is_told_in_more(self.text, WIDER, 1, weight) {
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
        if self.rule == Rule::Name && is_told_in_more(self.text, room, most - 1, weight) {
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
#[inline(always)]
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
#[inline(always)]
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

/// Where a line ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Break {
    /// Between words, when it can.
    Words,
    /// The same, and a line has a sign when nobody could tell how it goes on: see [`Piece::sign`].
    Names,
    /// The same, and also between a number and its unit.
    Units,
    /// Wherever it is full, with the same signs.
    Letters,
}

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

/// Where one line of a text ends, and where the next one starts, if there is any. Both are counted from the start of
/// this one, and nothing before it matters. So a long text is laid out from any of its lines on.
#[derive(Clone, Copy)]
pub(crate) struct Cut {
    pub end: usize,
    pub next: Option<usize>,
}

/// The first line of a text as [`wrap`] has it. The text starts with a letter: see [`after_spaces`].
#[inline]
pub(crate) fn cut_words(text: &str, room: i32, weight: Weight) -> Cut {
    let end = line_end(text, room, weight, Break::Words);
    let next = past_spaces(text, end);
    Cut { end, next: (next < text.len()).then_some(next) }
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

    /// The line of a text that [`Exactly::cut`] found.
    pub fn cut(text: &'a str, Cut { end, next }: Cut, goes_on: bool) -> Self {
        let line = cut(text, ..end);
        // The end of a line in the text itself is between the two.
        if next != Some(end) {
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
#[derive(Clone, Copy)]
pub(crate) struct Exactly {
    pub room: i32,
    pub further: i32,
    pub weight: Weight,
    /// Whether a line ends where the text says so. In a value that is a letter like any other that is not here.
    pub has_ends: bool,
}

/// How many bytes the end of a line takes, when a text has one here.
#[inline(always)]
fn end_at(text: &str, at: usize) -> Option<usize> {
    match text.as_bytes().get(at)? {
        b'\n' => Some(1),
        b'\r' if text.as_bytes().get(at + 1) == Some(&b'\n') => Some(2),
        _ => None,
    }
}

/// The line up to here, where the text itself ends it.
fn ended(text: &str, end: usize, length: usize) -> Cut {
    Cut { end, next: Some(end + length).filter(|next| *next < text.len()) }
}

impl Exactly {
    /// The first line of this text. It goes through no more of the text than that.
    pub fn cut(self, text: &str, goes_on: bool) -> Cut {
        let Self { room, further, weight, has_ends } = self;
        let room = if goes_on { room - further } else { room };
        let widths = weight.spelled();
        // Where a sign after it still has room, and behind the last place before that where the line may end.
        let (mut width, mut with_sign, mut after_break) = (-1, None, None);
        let mut last = ' ';
        for (at, letter) in letters(text) {
            if has_ends
                && letter <= '\r'
                && let Some(length) = end_at(text, at)
            {
                return ended(text, at, length);
            }
            width += widths.get(letter as usize).map_or_else(|| spelled_width(letter, weight), |width| (*width).into());
            if at > 0 && width > room {
                // Between two words it needs no sign. The last space of a line is not between two: nothing would show it.
                let is_space = |end: usize| {
                    text.as_bytes()[end] == b' '
                        && end + 1 < text.len()
                        && !(has_ends && end_at(text, end + 1).is_some())
                };
                let end = if is_space(at) && !is_break(last) { at } else { with_sign.unwrap_or(at) };
                let end = if is_space(end) { end + 1 } else { after_break.unwrap_or(end) };
                return Cut { end, next: Some(end) };
            }
            if with_sign.is_none() {
                if at > 0 && width > room - SIGN_WIDTH {
                    with_sign = Some(at);
                } else if is_break(letter)
                    && (letter == ' ' || !is_between(last, letter, || cut(text, at + 1..).chars()))
                {
                    after_break = Some(at + 1);
                }
            }
            last = letter;
        }
        Cut { end: text.len(), next: None }
    }
}

/// How wide a text is on one line, with every letter told apart, when it is no wider than this.
pub(crate) fn exact_width_within(text: &str, room: i32, weight: Weight) -> Option<i32> {
    let widths = weight.spelled();
    width_within(text, room, |letter| {
        widths.get(letter as usize).map_or_else(|| spelled_width(letter, weight), |width| (*width).into())
    })
}

/// `width_of` says how wide a letter is with the gap after it, and after the last one there is none.
fn width_within(text: &str, room: i32, width_of: impl Fn(char) -> i32) -> Option<i32> {
    let mut width = 0;
    for letter in only_letters(text) {
        width += width_of(letter);
        if width > room + 1 {
            return None;
        }
    }
    Some(width.max(1) - 1).filter(|width| *width <= room)
}

/// What each letter takes in a text whose letters are all as wide: the widest one and its gap.
pub const CELL: i32 = 6;

/// Where the next letter goes in such a text, counted in letters. What a computer writes after each line has no place.
#[inline(always)]
const fn column_after(letter: char, column: i32) -> i32 {
    match letter {
        '\t' => (column / 4 + 1) * 4,
        '\r' => column,
        _ => column + 1,
    }
}

/// The first line of such a text, of at most this many letters. A longer one goes on after its last space, unless that
/// leaves most of the line empty.
pub(crate) fn cut_even(text: &str, most: i32) -> Cut {
    let (mut column, mut after_word) = (0, 0);
    for (at, letter) in letters(text) {
        if letter <= '\r'
            && let Some(length) = end_at(text, at)
        {
            return ended(text, at, length);
        }
        column = column_after(letter, column);
        if column > most && at > 0 {
            let end = match letter {
                ' ' => at + 1,
                _ if 2 * after_word > at => after_word,
                _ => at,
            };
            // The text may end the line right behind that space.
            return ended(text, end, end_at(text, end).unwrap_or(0));
        }
        if letter == ' ' {
            after_word = at + 1;
        }
    }
    Cut { end: text.len(), next: None }
}

/// How a letter is written where every one counts. One that is not here has its number, always as long, so that no
/// other text looks the same.
fn spell(letter: char, weight: Weight, show: &mut dyn FnMut(char)) {
    if letter == ' ' || weight.has_in_names(letter) {
        return show(letter);
    }
    let code = u32::from(letter);
    let (boxes, digits) = boxes_and_digits(code);
    (0..boxes).for_each(|_| show(char::REPLACEMENT_CHARACTER));
    (0..digits).rev().filter_map(|at| char::from_digit(code >> (4 * at) & 0xf, 16)).for_each(show);
}

/// How many of each stand for a letter that is not here.
const fn boxes_and_digits(code: u32) -> (i32, i32) {
    if code > 0xffff { (2, 6) } else { (1, 4) }
}

/// How wide that is, with the gap after it.
const fn spelled_width(letter: char, weight: Weight) -> i32 {
    if !is_only_ours(letter)
        && let Some(letter) = weight.sign(letter)
    {
        return weight.place_of(letter) as i32 + 1;
    }
    let widths = match weight {
        Weight::Regular => const { &Weight::Regular.digit_widths() },
        Weight::Bold => const { &Weight::Bold.digit_widths() },
        Weight::Even => const { &Weight::Even.digit_widths() },
    };
    let code = letter as u32;
    let (boxes, mut digits) = boxes_and_digits(code);
    let mut width = boxes * (UNKNOWN.width as i32 + 1);
    while digits > 0 {
        digits -= 1;
        width += widths[(code >> (4 * digits) & 0xf) as usize] as i32 + 1;
    }
    width
}

/// The same for most of the letters that there are, by their codes.
const fn spelled_widths(weight: Weight) -> [u8; LATIN] {
    let (own, mut widths) = (weight.measure(), [0; LATIN]);
    let mut code = 0;
    while code < LATIN {
        let (known, letter) = (own[code], code as u8 as char);
        let is_here = known < IS_BOX && !is_only_ours(letter);
        widths[code] = if is_here { known + 1 } else { spelled_width(letter, weight) as u8 };
        code += 1;
    }
    widths
}

fn lines_of(text: &str, room: i32, weight: Weight, at: Break) -> impl Iterator<Item = Piece<'_>> + Clone {
    let mut rest = after_spaces(text);
    core::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let from = text.len() - rest.len();
        let end = line_end(rest, room, weight, at);
        let sign = if at == Break::Words { "" } else { sign_at(rest, end) };
        let (line, after) = (cut(rest, ..end), cut(rest, end..));
        rest = after_spaces(after);
        Some(Piece { from, line: without_end(line), sign })
    })
}

/// The line without the space that it ends at.
fn without_end(line: &str) -> &str {
    let line = line.trim_ascii_end();
    line.strip_suffix("\u{a0}").unwrap_or(line)
}

/// The text without the spaces at its start. It is asked of each line, and a text can have thousands of them.
pub(crate) fn after_spaces(text: &str) -> &str {
    cut(text, past_spaces(text, 0)..)
}

/// Where the first letter that is no space comes, from this place on.
#[inline(always)]
fn past_spaces(text: &str, mut at: usize) -> usize {
    while matches!(text.as_bytes().get(at), Some(b' ' | b'\t'..=b'\r')) {
        at += 1;
    }
    at
}

/// The text without the spaces and the ends of lines around it.
fn without_air(text: &str) -> &str {
    let is_seen = |byte: &u8| !matches!(byte, b' ' | b'\n');
    let from = text.as_bytes().iter().position(is_seen).unwrap_or(text.len());
    let end = text.as_bytes().iter().rposition(is_seen).map_or(from, |last| last + 1);
    cut(text, from..end)
}

/// What says how a name goes on when a line of it ends here.
fn sign_at(text: &str, end: usize) -> &'static str {
    let (line, after) = (cut(text, ..end).trim_ascii_end(), after_spaces(cut(text, end..)));
    if after.is_empty() {
        return "";
    }
    let has_space = line.len() + after.len() < text.len();
    let joins =
        matches!(line.as_bytes().last(), Some(b'_' | b'-' | b'/' | b'.')) || after.as_bytes().first() == Some(&b'.');
    match (has_space, joins) {
        (true, true) => SEEN_SPACE,
        (false, false) => SPLIT,
        _ => "",
    }
}

/// Whether the space or the sign at this place joins what is around it: see [`is_between`].
#[inline(always)]
fn is_joined(text: &str, at: usize) -> bool {
    let bytes = text.as_bytes();
    let Some(before) = at.checked_sub(1).and_then(|before| bytes.get(before)) else { return false };
    // Only a digit before it can join anything, or the 2 of a year after it, so most of them are known at once.
    (before.is_ascii_digit() || bytes.get(at + 1) == Some(&b'2')) && joins(text, at, *before)
}

#[inline(never)]
fn joins(text: &str, at: usize, before: u8) -> bool {
    is_between(before.into(), text.as_bytes()[at].into(), || cut(text, at + 1..).chars())
}

/// Where the first line of a text ends when it is this wide.
fn line_end(text: &str, room: i32, weight: Weight, way: Break) -> usize {
    let bytes = text.as_bytes();
    let is_joined = |at: usize| is_joined(text, at);
    let (mut width, mut after_word, mut within_word, mut past) = (-1, None, None, None);
    for (at, letter) in letters(text) {
        if letter != '\n' {
            width += weight.width_of(letter) + 1;
        }
        if width > room || letter == '\n' {
            past = Some(at);
            break;
        }
        // A sign alone on a line would belong to nothing.
        if at == 0 {
            continue;
        }
        match letter {
            ' ' if way == Break::Units || !is_joined(at) => after_word = Some(at + 1),
            ' ' => within_word = Some(at + 1),
            // Half a date is another one.
            '-' | '/' if is_joined(at) => {}
            // In our words it is a part of one: "Sub-GHz".
            '-' | '/' | '_' if way == Break::Words => within_word = Some(at + 1),
            '-' | '/' | '_' => after_word = Some(at + 1),
            // An address or a file also breaks before a dot, and a number does not.
            '.' if bytes.get(at + 1).is_some_and(u8::is_ascii_alphabetic) => within_word = Some(at),
            JOINED if way == Break::Units => after_word = Some(at + JOINED.len_utf8()),
            JOINED => within_word = Some(at + JOINED.len_utf8()),
            _ => {}
        }
    }
    let mut end = past.unwrap_or(text.len());
    let ends_word = |at: usize| match bytes[at] {
        b'\n' => true,
        b' ' => way == Break::Units || !is_joined(at),
        _ => false,
    };
    if way != Break::Letters && past.is_some_and(|past| !ends_word(past)) {
        end = after_word.or(within_word).unwrap_or(end);
    }
    if way != Break::Words {
        let sign = sign_at(text, end);
        if !sign.is_empty() && weight.width(cut(text, ..end).trim_ascii_end()) + 1 + weight.width(sign) > room {
            // Whatever it needs there has the same width.
            end = weight.end_within(text, room - 1 - weight.width(sign));
        }
    }
    // At least one letter, or a line too narrow for any would never end.
    if end > 0 { end } else { text.chars().next().map_or(0, char::len_utf8) }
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
    let splits = |weight| splits(text, room, weight, true);
    if text.len() <= LONG && splits(Weight::Bold) && !splits(Weight::Regular) { Weight::Regular } else { Weight::Bold }
}

/// Whether a line this wide ends in the middle of a word.
pub(crate) fn splits_word(text: &str, room: i32, weight: Weight) -> bool {
    splits(text, room, weight, false)
}

/// The same, and when it is asked also in the middle of a number with its unit, or of a date in words.
fn splits(text: &str, room: i32, weight: Weight, has_units: bool) -> bool {
    let (mut width, mut spaces) = (-1, 0);
    letters(text).any(|(at, letter)| {
        let is_end = match letter {
            '\n' => true,
            JOINED => !has_units,
            ' ' if !has_units => true,
            _ => is_break(letter) && !is_joined(text, at),
        };
        if matches!(letter, ' ' | JOINED | '\t'..='\r') {
            // At the end of a word nobody sees them.
            spaces += weight.width_of(letter) + 1;
        } else {
            width += core::mem::take(&mut spaces) + weight.width_of(letter) + 1;
        }
        let is_wide = width > room;
        if is_end {
            (width, spaces) = (-1, 0);
        }
        is_wide
    })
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
const SIGN_WIDTH: i32 = if OPEN_BOX.width > NOT_SIGN.width { OPEN_BOX.width } else { NOT_SIGN.width } as i32 + 1;

/// The person waits for a longer name to go by, and nobody reads more.
const MOST_BYTES: usize = 160;

/// A name that would look like another, as it is told apart where OK acts on it. A space at its ends, or beside another
/// one, is made visible. When it has a letter that is not here, or is longer than anyone reads, a number made from all
/// of it comes last: its [`digest`].
fn tell_apart(name: &str, weight: Weight, number: u32) -> Option<Text<MOST_BYTES>> {
    let is_known = |letter| letter == ' ' || weight.has_in_names(letter);
    let mut before = ' ';
    let mut is_plain = |letter| is_known(letter) && (core::mem::replace(&mut before, letter) != ' ' || letter != ' ');
    if name.len() <= MOST_BYTES && only_letters(name).all(&mut is_plain) && is_plain(' ') {
        return None;
    }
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
        told.push_all(own);
        let Some(letter) = after.chars().next() else { break };
        rest = cut(after, letter.len_utf8()..);
        if plain > 0 {
            before = '.';
        }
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
        for character in only_letters(text) {
            let width = weight.width_of(character);
            if left < sight.end && left + width > sight.start {
                self.letter(character, left, y, weight);
            } else if character != ' ' {
                // It would lose every dot, and so would all that comes after it.
                self.worsen(Fit::Broken);
                if left >= sight.end {
                    break;
                }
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
        let from = text.len() - after_spaces(text).len();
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
            Rule::Identity => {
                count <= most && only_letters(text).all(|letter| letter == ' ' || weight.has_in_names(letter))
            }
            Rule::Ours => {
                count <= most
                    && only_letters(text).all(|letter| weight.has(letter) || letter == '\n')
                    && !splits_word(text, area.width, weight)
            }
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
                self.letter(letter, x + column * CELL, y, Weight::Even);
            }
            column = column_after(letter, column);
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
            self.letter(letter, left, y, weight);
            left += weight.width_of(letter) + 1;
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

    fn letter(&mut self, character: char, x: i32, y: i32, weight: Weight) {
        let x = match weight {
            Weight::Regular | Weight::Bold => x,
            Weight::Even => x + (CELL - 1 - Weight::Regular.width_of(character)) / 2,
        };
        let (base, mark) = split(character);
        let letter = weight.find(base).unwrap_or_else(|| {
            self.worsen(Fit::Shortened);
            &UNKNOWN
        });
        let Some(mark) = mark else {
            return self.letter_columns(x, y - ABOVE, &letter.columns[..letter.width.into()]);
        };
        let is_above = mark != Mark::Cedilla;
        let (rows, wide) = mark.rows(weight);
        let (own, wide) = (usize::from(letter.width), wide as usize);
        // An "i" is thinner than most of its accents.
        let width = own.max(wide);
        let mut columns = [0; MOST_COLUMNS];
        for (place, dots) in columns[(width - own) / 2..].iter_mut().zip(&letter.columns[..own]) {
            *place = match base {
                // The accent takes the place of the dot.
                'i' if is_above => dots & !0b111,
                // A capital gives up its third row, which repeats the second, and the accent sits on it.
                'A'..='Z' if is_above => dots & !0b1111 | (dots & 0b111) << 1,
                _ => *dots,
            };
        }
        let left = (width - wide + usize::from(mark == Mark::Acute)) / 2;
        for (place, at) in columns[left..].iter_mut().zip((0..wide).rev()) {
            let [upper, lower] = rows.map(|row| u16::from(row >> at & 1));
            let accent = (upper | lower << 1) << if is_above { 0 } else { ABOVE + 7 };
            if *place & accent != 0 {
                self.worsen(Fit::Broken);
            }
            *place |= accent;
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
    use Mark::{Acute, Cedilla, Circumflex, Diaeresis, Grave, Tilde};
    if character.is_ascii() {
        return (character, None);
    }
    let (base, mark) = match character {
        'á' => ('a', Acute),
        'é' => ('e', Acute),
        'í' => ('i', Acute),
        'ó' => ('o', Acute),
        'ú' => ('u', Acute),
        'à' => ('a', Grave),
        'è' => ('e', Grave),
        'ì' => ('i', Grave),
        'ò' => ('o', Grave),
        'ù' => ('u', Grave),
        'â' => ('a', Circumflex),
        'ê' => ('e', Circumflex),
        'î' => ('i', Circumflex),
        'ô' => ('o', Circumflex),
        'û' => ('u', Circumflex),
        'ã' => ('a', Tilde),
        'õ' => ('o', Tilde),
        'ñ' => ('n', Tilde),
        'ä' => ('a', Diaeresis),
        'ë' => ('e', Diaeresis),
        'ï' => ('i', Diaeresis),
        'ö' => ('o', Diaeresis),
        'ü' => ('u', Diaeresis),
        'ç' => ('c', Cedilla),
        'Á' => ('A', Acute),
        'É' => ('E', Acute),
        'Í' => ('I', Acute),
        'Ó' => ('O', Acute),
        'Ú' => ('U', Acute),
        'À' => ('A', Grave),
        'È' => ('E', Grave),
        'Ì' => ('I', Grave),
        'Ò' => ('O', Grave),
        'Ù' => ('U', Grave),
        'Â' => ('A', Circumflex),
        'Ê' => ('E', Circumflex),
        'Î' => ('I', Circumflex),
        'Ô' => ('O', Circumflex),
        'Û' => ('U', Circumflex),
        'Ã' => ('A', Tilde),
        'Õ' => ('O', Tilde),
        'Ñ' => ('N', Tilde),
        'Ä' => ('A', Diaeresis),
        'Ë' => ('E', Diaeresis),
        'Ï' => ('I', Diaeresis),
        'Ö' => ('O', Diaeresis),
        'Ü' => ('U', Diaeresis),
        'Ç' => ('C', Cedilla),
        other => return (other, None),
    };
    (base, Some(mark))
}

/// `top` is the first row of `rows`, counted from the top of the capitals.
const fn letter(top: i32, rows: &str) -> Letter {
    let rows = rows.as_bytes();
    let mut columns = [0; MOST_COLUMNS];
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
    Letter { columns, width: column as u8 }
}

/// Puts each letter in the place of its code, and refuses one that is missing or out of order.
const fn table(letters: &[(char, i32, &str); COUNT]) -> [Letter; COUNT] {
    let mut table = [Letter { columns: [0; _], width: 0 }; COUNT];
    let mut at = 0;
    while at < COUNT {
        let (character, top, rows) = letters[at];
        assert!(character as usize == FIRST as usize + at, "the letters follow the order of ASCII");
        table[at] = letter(top, rows);
        at += 1;
    }
    table
}

static SPACE: Letter = letter(0, "...");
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

static REGULAR_WIDTHS: [u8; LATIN] = Weight::Regular.measure();
static BOLD_WIDTHS: [u8; LATIN] = Weight::Bold.measure();
static REGULAR_SPELLED: [u8; LATIN] = spelled_widths(Weight::Regular);
static BOLD_SPELLED: [u8; LATIN] = spelled_widths(Weight::Bold);
static EVEN_SPELLED: [u8; LATIN] = spelled_widths(Weight::Even);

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
static BOLD: [Letter; COUNT] = table(&[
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
