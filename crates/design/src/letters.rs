// SPDX-License-Identifier: GPL-3.0-only

//! The interface's letter, in two weights. Capitals are 7 dots tall, small letters 5, and tails go 2 below the line.
//! Accents fit in what is left, so a line of text is always [`LINE`] rows, from one above the capitals. Each letter is
//! as wide as it needs, and every digit is 4 dots wide so that a number does not move as it changes.

use core::fmt::Write as _;

use crate::{
    canvas::{Area, Canvas},
    frame::{Fit, WIDTH, digest},
    line::{Line, Text},
};

/// From the top of an accent to the end of a tail.
pub const LINE: i32 = 10;
const ABOVE: i32 = 1;
const MOST_COLUMNS: usize = 7;
const FIRST: u8 = b'!';
const COUNT: usize = 94;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Weight {
    #[default]
    Regular,
    Bold,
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

impl Weight {
    const fn table(self) -> &'static [Letter; COUNT] {
        match self {
            Self::Regular => &REGULAR,
            Self::Bold => &BOLD,
        }
    }

    fn find(self, character: char) -> Option<&'static Letter> {
        let place = u8::try_from(character).ok().and_then(|code| code.checked_sub(FIRST)).map(usize::from);
        if let Some(letter) = place.and_then(|place| self.table().get(place)) {
            return Some(letter);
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

    fn letter(self, character: char) -> &'static Letter {
        self.find(character).unwrap_or(&UNKNOWN)
    }

    /// Whether this alphabet has the character, which it draws as an empty box if not.
    pub(crate) fn has(self, character: char) -> bool {
        self.find(split(character).0).is_some()
    }

    /// The same, without the signs that are only ours and look like others: "…" is like three dots.
    pub(crate) fn has_in_names(self, character: char) -> bool {
        self.has(character) && !is_only_ours(character)
    }

    pub(crate) fn width_of(self, character: char) -> i32 {
        self.known_width(character).unwrap_or(i32::from(UNKNOWN.width))
    }

    /// The same for a character that this alphabet has. A picture measures each letter of a long text a few times.
    fn known_width(self, character: char) -> Option<i32> {
        if character.is_ascii() && character != ' ' {
            let place = (character as usize).checked_sub(FIRST.into())?;
            return self.table().get(place).map(|letter| letter.width.into());
        }
        let (base, mark) = split(character);
        let letter = self.find(base)?;
        // An "i" is thinner than most of its accents.
        Some(i32::from(letter.width).max(mark.map_or(0, |mark| mark.rows(self).1)))
    }

    /// The same for each digit of the number of a letter that is not here: see [`spell`].
    const fn digit_widths(self) -> [u8; 16] {
        let mut widths = [0; 16];
        let mut digit = 0;
        while digit < widths.len() {
            let first = if digit < 10 { b'0' } else { b'a' - 10 };
            widths[digit] = self.table()[first as usize + digit - FIRST as usize].width;
            digit += 1;
        }
        widths
    }

    /// How wide the text is, without the gap after its last letter.
    pub fn width(self, text: &str) -> i32 {
        text.chars().map(|character| self.width_of(character) + 1).sum::<i32>().max(1) - 1
    }

    /// How wide the text is, when it is no wider than this. It looks at no more of a long one than it has to.
    pub(crate) fn width_within(self, text: &str, room: i32) -> Option<i32> {
        width_within(text, room, |letter| self.width_of(letter) + 1)
    }

    /// Where the text has to end to fit, on one line.
    fn end_within(self, text: &str, room: i32) -> usize {
        let mut width = -1;
        text.char_indices()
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

    /// On one line.
    pub(crate) fn width(self, weight: Weight) -> i32 {
        let told = if self.rule == Rule::Name { tell_apart(self.text, weight) } else { None };
        weight.width(told.as_ref().map_or(self.text, Text::as_str))
    }

    /// How many lines it takes when it is this wide, up to [`TOO_MANY`].
    pub(crate) fn lines(self, room: i32, weight: Weight) -> i32 {
        self.shape(room, weight).0
    }

    /// The same, and how wide the last of them is.
    pub(crate) fn shape(self, room: i32, weight: Weight) -> (i32, i32) {
        let told = if self.rule == Rule::Name { tell_apart(self.text, weight) } else { None };
        let text = told.as_ref().map_or(self.text, Text::as_str);
        lines_of(text, room, weight, self.rule.breaks())
            .take(TOO_MANY)
            .fold((0, 0), |(count, _), piece| (count + 1, weight.width(piece.line)))
    }

    /// Whether a line this wide ends in the middle of a word of it.
    pub(crate) fn is_split(self, room: i32) -> bool {
        splits_word(self.text, room, Weight::Regular)
    }

    /// Bold, unless that is what keeps a name from fitting in this many lines.
    pub(crate) fn weight(self, room: i32, lines: i32) -> Weight {
        let is_long = self.rule != Rule::Ours && self.lines(room, Weight::Bold) > lines;
        if is_long { Weight::Regular } else { Weight::Bold }
    }
}

/// The space between a number and its unit: "0.5 A" is read as one thing, so a line ends there only when both together are
/// wider than all of it. For words that are ours: where every letter of a name counts it is a sign like any other.
const JOINED: char = '\u{a0}';
/// Where a line may end. A file often has a name without spaces.
const BREAKS: [char; 4] = [' ', '_', '-', '/'];
/// How long each line of a name that goes by stays, in milliseconds.
const LINE_TIME: u32 = 1000;

/// Where a line ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Break {
    /// Between words, when it can.
    Words,
    /// The same, and a line has a sign when nobody could tell how it goes on: see [`Piece::sign`].
    Names,
    /// Wherever it is full, with the same signs.
    Letters,
}

impl Rule {
    const fn breaks(self) -> Break {
        if matches!(self, Self::Ours) { Break::Words } else { Break::Names }
    }
}

/// One line of a text.
struct Piece<'a> {
    /// Where in the text it starts.
    from: usize,
    line: &'a str,
    /// [`SPLIT`] after a part of a word, and a space that is seen after a "-" or a dot. A name with a space there is
    /// another name than one without it, and their lines are the same.
    sign: &'static str,
}

/// The lines of a text no wider than this, broken between words when it can be.
pub fn wrap(text: &str, room: i32, weight: Weight) -> impl Iterator<Item = &str> + Clone {
    lines_of(text, room, weight, Break::Words).map(|piece| piece.line)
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
}

/// The lines of a text that a machine reads line by line. One that goes on from the line over it starts this much
/// further in, so nobody takes it for a line of its own.
pub(crate) fn exact_lines(text: &str, room: i32, further: i32) -> impl Iterator<Item = ExactLine<'_>> + Clone {
    text.lines().flat_map(move |line| exact_value(line, room, further, Weight::Regular))
}

/// The same for a value, where the end of a line is a letter like any other that is not here.
pub(crate) fn exact_value(
    text: &str,
    room: i32,
    further: i32,
    weight: Weight,
) -> impl Iterator<Item = ExactLine<'_>> + Clone {
    let mut rest = Some(text);
    let mut goes_on = false;
    core::iter::from_fn(move || {
        let text = rest.take()?;
        let room = if goes_on { room - further } else { room };
        let is_first = !core::mem::replace(&mut goes_on, true);
        let ExactEnd { end, with_sign, after_break } = exact_end(text, room, weight);
        if end == text.len() {
            return Some(ExactLine { goes_on: !is_first, ..ExactLine::of(text) });
        }
        // Between two words it needs no sign. The last space of a text is not between two: nothing would show it.
        let is_space = |end: usize| text[end..].starts_with(' ') && end + 1 < text.len();
        let is_between = is_space(end) && !text[..end].ends_with(BREAKS);
        let end = if is_between { end } else { with_sign };
        let end = if is_space(end) { end + 1 } else { after_break.unwrap_or(end) };
        let (line, after) = text.split_at(end);
        let (line, has_space) = line.strip_suffix(' ').map_or((line, false), |line| (line, true));
        rest = Some(after);
        let sign = match (has_space, line.is_empty() || line.ends_with(BREAKS)) {
            (true, true) => SEEN_SPACE,
            (false, false) => SPLIT,
            _ => "",
        };
        Some(ExactLine { line, sign, goes_on: !is_first })
    })
}

/// How wide a text is on one line, with every letter told apart, when it is no wider than this.
pub(crate) fn exact_width_within(text: &str, room: i32, weight: Weight) -> Option<i32> {
    width_within(text, room, |letter| spelled_width(letter, weight))
}

/// `width_of` says how wide a letter is with the gap after it, and after the last one there is none.
fn width_within(text: &str, room: i32, width_of: impl Fn(char) -> i32) -> Option<i32> {
    let width =
        text.chars().try_fold(0, |width, letter| Some(width + width_of(letter)).filter(|width| *width <= room + 1));
    width.map(|width| width.max(1) - 1).filter(|width| *width <= room)
}

/// What each letter takes in a text whose letters are all as wide: the widest one and its gap.
pub(crate) const CELL: i32 = 6;

/// Where the next letter goes in such a text, counted in letters. What a computer writes after each line has no place.
const fn column_after(letter: char, column: i32) -> i32 {
    match letter {
        '\t' => (column / 4 + 1) * 4,
        '\r' => column,
        _ => column + 1,
    }
}

/// The lines of such a text, of at most this many letters. A longer one goes on after its last space, unless that
/// leaves most of the line empty.
pub(crate) fn even_lines(text: &str, most: i32) -> impl Iterator<Item = &str> + Clone {
    text.lines().flat_map(move |line| {
        let mut rest = Some(line);
        core::iter::from_fn(move || {
            let text = rest.take()?;
            let mut column = 0;
            let full = text.char_indices().find_map(|(at, letter)| {
                column = column_after(letter, column);
                (column > most && at > 0).then_some(at)
            });
            let Some(full) = full else { return Some(text) };
            let after_word = text[..full].rfind(' ').map(|at| at + 1).filter(|at| 2 * at > full);
            let (line, after) =
                text.split_at(if text[full..].starts_with(' ') { full + 1 } else { after_word.unwrap_or(full) });
            rest = Some(after).filter(|after| !after.is_empty());
            Some(line)
        })
    })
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
fn spelled_width(letter: char, weight: Weight) -> i32 {
    if let Some(width) = weight.known_width(letter).filter(|_| !is_only_ours(letter)) {
        return width + 1;
    }
    let widths = match weight {
        Weight::Regular => const { &Weight::Regular.digit_widths() },
        Weight::Bold => const { &Weight::Bold.digit_widths() },
    };
    let code = u32::from(letter);
    let (boxes, digits) = boxes_and_digits(code);
    let in_boxes = boxes * (i32::from(UNKNOWN.width) + 1);
    (0..digits).fold(in_boxes, |width, at| width + i32::from(widths[(code >> (4 * at) & 0xf) as usize]) + 1)
}

/// Where such a text has to end to fit on one line, after one letter at least.
struct ExactEnd {
    end: usize,
    /// With room for a sign after it. The next one is only for this.
    with_sign: usize,
    /// Behind the last place where that line may end before it is full.
    after_break: Option<usize>,
}

/// It goes through no more of the text than one line.
fn exact_end(text: &str, room: i32, weight: Weight) -> ExactEnd {
    let (mut width, mut with_sign, mut after_break) = (-1, None, None);
    let end = text.char_indices().find_map(|(at, letter)| {
        width += spelled_width(letter, weight);
        if with_sign.is_none() {
            if at > 0 && width > room - SIGN_WIDTH {
                with_sign = Some(at);
            } else if BREAKS.contains(&letter) {
                after_break = Some(at + 1);
            }
        }
        (at > 0 && width > room).then_some(at)
    });
    let end = end.unwrap_or(text.len());
    ExactEnd { end, with_sign: with_sign.unwrap_or(end), after_break }
}

fn lines_of(text: &str, room: i32, weight: Weight, at: Break) -> impl Iterator<Item = Piece<'_>> + Clone {
    let mut rest = text.trim_ascii_start();
    core::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let from = text.len() - rest.len();
        let end = line_end(rest, room, weight, at);
        let sign = if at == Break::Words { "" } else { sign_at(rest, end) };
        let (line, after) = rest.split_at(end);
        rest = after.trim_ascii_start();
        Some(Piece { from, line: line.trim_ascii_end().trim_end_matches(JOINED), sign })
    })
}

/// What says how a name goes on when a line of it ends here.
fn sign_at(text: &str, end: usize) -> &'static str {
    let (line, after) = (text[..end].trim_ascii_end(), text[end..].trim_ascii_start());
    if after.is_empty() {
        return "";
    }
    let has_space = line.len() + after.len() < text.len();
    match (has_space, line.ends_with(['_', '-', '/', '.'])) {
        (true, true) => SEEN_SPACE,
        (false, false) => SPLIT,
        _ => "",
    }
}

/// Where the first line of a text ends when it is this wide.
fn line_end(text: &str, room: i32, weight: Weight, at: Break) -> usize {
    let (mut width, mut after_word, mut after_joined, mut after_dot, mut last) = (-1, None, None, None, ' ');
    let past = text.char_indices().find_map(|(at, letter)| {
        // An address also breaks after a dot, and a number does not.
        if last == '.' && at > 1 && letter.is_ascii_alphabetic() {
            after_dot = Some(at);
        }
        last = letter;
        width += weight.width_of(letter) + 1;
        if width > room || letter == '\n' {
            return Some(at);
        }
        // A sign alone on a line would belong to nothing.
        if at > 0 && BREAKS.contains(&letter) {
            after_word = Some(at + 1);
        } else if at > 0 && letter == JOINED {
            after_joined = Some(at + JOINED.len_utf8());
        }
        None
    });
    let mut end = past.unwrap_or(text.len());
    if at != Break::Letters && past.is_some() && !matches!(last, ' ' | '\n') {
        end = after_word.or(after_joined).or(after_dot).unwrap_or(end);
    }
    if at != Break::Words {
        let sign = sign_at(text, end);
        if !sign.is_empty() && weight.width(text[..end].trim_ascii_end()) + 1 + weight.width(sign) > room {
            // Whatever it needs there has the same width.
            end = weight.end_within(text, room - 1 - weight.width(sign));
        }
    }
    // At least one letter, or a line too narrow for any would never end.
    end.max(text.chars().next().map_or(0, char::len_utf8))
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

/// Whether a line this wide ends in the middle of a word.
pub(crate) fn splits_word(text: &str, room: i32, weight: Weight) -> bool {
    let mut words =
        text.lines().flat_map(|line| line.split_inclusive(BREAKS)).flat_map(|word| word.split_inclusive(JOINED));
    words.any(|word| weight.width(word.trim_end()) > room)
}

/// The longest end of a text that fits in this many lines.
fn longest_end(text: &str, room: i32, lines: i32, weight: Weight) -> &str {
    let mut width = -1;
    let longest = text.char_indices().rev().map_while(|(at, letter)| {
        width += weight.width_of(letter) + 1;
        (width <= room * lines).then_some(at)
    });
    let from = longest.last().unwrap_or(text.len());
    let mut ends = text[from..].char_indices().map(|(at, _)| &text[from + at..]);
    ends.find(|end| count_lines(end, room, weight) <= lines).unwrap_or_default()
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
/// of it comes last.
fn tell_apart(name: &str, weight: Weight) -> Option<Text<MOST_BYTES>> {
    const NUMBER: usize = " #0000".len();
    let is_known = |letter| letter == ' ' || weight.has_in_names(letter);
    if name.len() <= MOST_BYTES && name.chars().all(is_known) && !name.split(' ').any(str::is_empty) {
        return None;
    }
    let mut told = Text::default();
    let mut is_whole = true;
    let mut before = ' ';
    for (at, letter) in name.char_indices() {
        let is_lone = before != ' ' && !matches!(name[at + letter.len_utf8()..].chars().next(), None | Some(' '));
        let shown = match letter {
            ' ' if !is_lone => '␣',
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
        let _ = write!(told, " #{:04X}", number_of(name));
    }
    Some(told)
}

/// Tells a name from another one that would look the same.
pub(crate) fn number_of(name: &str) -> u32 {
    let number = digest(0, name);
    (number >> 16) ^ (number & 0xffff)
}

/// What the dots take from a line.
pub(crate) fn more(weight: Weight) -> i32 {
    weight.width(MORE) + 1
}

/// As much of the beginning as fits, with dots after it.
pub(crate) fn started(text: &str, room: i32, weight: Weight) -> Line {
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
    text[..weight.end_within(text, room)].trim_ascii_end()
}

/// The end of a name that has only this line. It gets more than half, because it may be a number and what kind of file
/// it is. It starts with a word, when there is one that fits.
fn end_of(text: &str, room: i32, weight: Weight) -> &str {
    let end = longest_end(text, room * 3 / 5, 1, weight);
    let word_in = |part: &'_ str| part.find(BREAKS).map(|at| part.len() - at - 1).filter(|length| *length > 0);
    let last_word = text.rfind(BREAKS).map(|at| &text[at + 1..]);
    let is_whole = text[..text.len() - end.len()].ends_with(BREAKS);
    match word_in(end) {
        _ if is_whole => end,
        Some(length) => &text[text.len() - length..],
        None => last_word.filter(|word| !word.is_empty() && weight.width(word) <= room * 3 / 4).unwrap_or(end),
    }
}

impl Canvas<'_> {
    /// Writes with the top of the capitals at `y`.
    pub fn write(&mut self, text: &str, x: i32, y: i32, align: Align, weight: Weight) {
        let mut left = align.left(x, weight.width(text));
        let sight = self.columns_in_sight();
        for character in text.chars() {
            let width = weight.width_of(character);
            if left < sight.end && left + width > sight.start {
                self.letter(character, left, y, weight);
            } else if character != ' ' {
                // It would lose every dot, and so would all that comes after it.
                self.worsen(Fit::Broken);
                if left >= sight.end {
                    return;
                }
            }
            left += width + 1;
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
        let told = if rule == Rule::Name { tell_apart(text, weight) } else { None };
        let name = text;
        if rule == Rule::Name {
            self.add_name(name);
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
        // On one line, the end alone would not say which one it is.
        if most == 1 && age / LINE_TIME > over as u32 {
            return self.write_label(label, area, align, weight);
        }
        let first = (age / LINE_TIME).min(over as u32) as i32;
        for (Piece { from, line, sign }, row) in lines().skip(first as usize).zip(0..most) {
            let place = Area { y: area.y + row * LINE, height: LINE, ..area };
            if row + 1 == most && first < over {
                let cut = [start_of(&text[from..], area.width - more(weight), weight), MORE, ""];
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
        // Between words, unless that is what keeps a name from fitting.
        let count_of = |at| lines_of(text, area.width, weight, at).take(TOO_MANY).count() as i32;
        let is_tight = rule == Rule::Name && count_of(Break::Names) > most;
        let at = if is_tight { Break::Letters } else { rule.breaks() };
        let count = count_of(at);
        let is_whole = match rule {
            Rule::Name => true,
            Rule::Identity => count <= most && text.chars().all(|letter| letter == ' ' || weight.has_in_names(letter)),
            Rule::Ours => {
                count <= most
                    && !splits_word(text, area.width, weight)
                    && text.chars().all(|letter| weight.has(letter) || letter == '\n')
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
            lines_of(text, area.width, weight, at).for_each(|piece| write(self, [piece.line, piece.sign, ""]));
            return count;
        }
        self.worsen(Fit::Shortened);
        let room = area.width - more(weight);
        // The lines before the one with the dots, and after it. Our own words lose their end.
        let (before, after) = match (rule, most) {
            (_, ..=0) => return 0,
            (Rule::Name, 1) => {
                let end = end_of(text, room, weight);
                let start = start_of(text, room - weight.width(end) - 1, weight);
                // At the end of a word, when that does not cost much.
                let word =
                    start.rfind(BREAKS).filter(|at| 2 * at >= start.len() && !text[start.len()..].starts_with(BREAKS));
                write(self, [word.map_or(start, |at| &start[..at]), MORE, end]);
                return 1;
            }
            (Rule::Name, _) => (most - most / 2 - 1, most / 2),
            _ => (most - 1, 0),
        };
        let mut rest = text;
        for (Piece { from, line, .. }, at) in lines_of(text, area.width, weight, Break::Words).zip(0..=before) {
            if at < before {
                write(self, ["", line, ""]);
            } else {
                let line = start_of(&text[from..], room, weight);
                write(self, [line, MORE, ""]);
                rest = &text[from + line.len()..];
            }
        }
        let end = longest_end(rest, area.width, after, weight);
        wrap(end, area.width, weight).for_each(|line| write(self, ["", line, ""]));
        most
    }

    /// Up to three parts of one line, with the gap of a letter between them.
    fn write_row(&mut self, parts: [&str; 3], area: Area, align: Align, weight: Weight) {
        let widths = parts.map(|part| if part.is_empty() { 0 } else { weight.width(part) + 1 });
        let mut left = align.left(align.point(area), widths.iter().sum::<i32>() - 1);
        for (part, width) in parts.into_iter().zip(widths) {
            self.write(part, left, area.y + ABOVE, Align::Left, weight);
            left += width;
        }
    }

    /// One of [`even_lines`].
    pub(crate) fn write_even(&mut self, line: &str, x: i32, y: i32) {
        let mut column = 0;
        for letter in line.chars() {
            if !matches!(letter, ' ' | '\t' | '\r') {
                let middle = (CELL - 1 - Weight::Regular.width_of(letter)) / 2;
                self.letter(letter, x + column * CELL + middle, y, Weight::Regular);
            }
            column = column_after(letter, column);
        }
    }

    /// Every space that could be missed is made visible.
    pub(crate) fn write_exactly(&mut self, line: &ExactLine<'_>, x: i32, y: i32, weight: Weight) {
        let mut left = x;
        let mut write = |letter| {
            self.letter(letter, left, y, weight);
            left += weight.width_of(letter) + 1;
        };
        let mut before = ' ';
        for (at, letter) in line.line.char_indices() {
            let after = line.line[at + letter.len_utf8()..].chars().next().unwrap_or(' ');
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
        let (base, mark) = split(character);
        if !weight.has(character) {
            self.worsen(Fit::Shortened);
        }
        let letter = weight.letter(base);
        let above = mark.filter(|mark| *mark != Mark::Cedilla);
        let width = weight.width_of(character);
        let base_left = x + (width - i32::from(letter.width)) / 2;
        for (column, bits) in letter.columns.iter().enumerate() {
            for row in (0..16).filter(|row| bits & 1 << row != 0).map(|row| row - ABOVE) {
                let row = match (above, base) {
                    // The accent takes the place of the dot.
                    (Some(_), 'i') if row < 2 => continue,
                    // A capital gives up its third row, which repeats the second, and the accent sits on it.
                    (Some(_), 'A'..='Z') if row == 2 => continue,
                    (Some(_), 'A'..='Z') if row < 2 => row + 1,
                    _ => row,
                };
                self.letter_dot(base_left + column as i32, y + row);
            }
        }
        if let Some(mark) = mark {
            let (rows, columns) = mark.rows(weight);
            let left = x + (width - columns + i32::from(mark == Mark::Acute)) / 2;
            let top = y + if above.is_some() { -ABOVE } else { 7 };
            for (row, bits) in rows.into_iter().enumerate() {
                for column in (0..columns).filter(|column| bits >> (columns - 1 - column) & 1 != 0) {
                    self.letter_dot(left + column, top + row as i32);
                }
            }
        }
    }
}

impl Align {
    const fn point(self, area: Area) -> i32 {
        match self {
            Self::Left => area.x,
            Self::Center => area.x + area.width / 2,
            Self::Right => area.right(),
        }
    }

    const fn left(self, x: i32, width: i32) -> i32 {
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
