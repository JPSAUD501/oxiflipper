// SPDX-License-Identifier: GPL-3.0-only

//! Along a text, letter for letter. A text is its bytes here: to take a part of one asks nothing then, and all of what comes in
//! is text.

use core::num::NonZeroUsize;

use crate::sheet::{self, BOX, COUNT, FIRST, Letter, OTHERS, WIDEST};

/// Which letters a text is in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Regular,
    Bold,
    /// The regular ones, each in a place as wide for all of them.
    Even,
    /// Where no two letters may look the same. One that is not here, or that is only ours, is a box with its number.
    Apart,
    BoldApart,
}

/// The widest place of a letter that is [`Hand::Even`], without the gap after it.
pub const EVEN: i32 = 5;

impl Hand {
    #[inline(always)]
    const fn is_bold(self) -> bool {
        matches!(self, Self::Bold | Self::BoldApart)
    }

    /// Where its alphabet is on the sheet.
    #[inline(always)]
    const fn alphabet(self) -> usize {
        if self.is_bold() { COUNT } else { 0 }
    }
}

/// What there is to say of a letter, and of a whole text.
pub mod look {
    /// A letter that is not here. In a whole text the end of a line is none.
    pub const UNKNOWN: u8 = 1;
    /// A sign that only our own words have, and that looks like others: "…" is like three dots.
    pub const OURS: u8 = 2;
    pub const ENDS: u8 = 4;
    /// Nobody would see one of its spaces, because it is at an end of a line or of the text, or beside another one.
    pub const LOOSE: u8 = 8;
    /// It has nothing but spaces.
    pub const BLANK: u8 = 16;
}
use look::{BLANK, ENDS, LOOSE, OURS, UNKNOWN};

/// The signs, in the order of the sheet, and whether only our own words have them. The last one joins two words, and looks like
/// a space.
static SIGNS: [(u16, u8); 8] = [
    ('°' as u16, 0),
    ('·' as u16, 0),
    ('•' as u16, OURS),
    ('…' as u16, OURS),
    ('−' as u16, OURS),
    ('␣' as u16, OURS),
    ('¬' as u16, OURS),
    (0xa0, OURS),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Accent {
    None,
    Grave,
    Acute,
    Circumflex,
    Tilde,
    Diaeresis,
    Cedilla,
}

impl Accent {
    const ALL: [Self; 7] =
        [Self::None, Self::Grave, Self::Acute, Self::Circumflex, Self::Tilde, Self::Diaeresis, Self::Cedilla];

    /// Its two rows, with the last column in the lowest bit, and how wide it is. The thin ones have two dots in a bold letter.
    fn rows(self, is_bold: bool) -> (u32, u32, i32) {
        static ROWS: [[u8; 3]; 7] = [
            [0; 3],
            [0b10, 0b01, 2],
            [0b01, 0b10, 2],
            [0b010, 0b101, 3],
            [0b0101, 0b1010, 4],
            [0b101, 0, 3],
            [0b01, 0b10, 2],
        ];
        let [upper, lower, wide] = ROWS[self as usize].map(u32::from);
        if is_bold && wide == 2 { (upper << 1 | upper, lower << 1 | lower, 3) } else { (upper, lower, wide as i32) }
    }
}

/// The capitals from "À" on, in the order of their codes: the letter in the lower five bits, and its accent. The small
/// letters come after them in the same order, each as far from its capital as without an accent.
static ACCENTED: [u8; 32] = {
    use Accent::{Acute, Cedilla, Circumflex, Diaeresis, Grave, None, Tilde};
    const LETTERS: &[u8; 32] = b"AAAAA\0\0CEEEEIIII\0NOOOOO\0\0UUUU\0\0\0";
    const ACCENTS: [Accent; 32] = [
        Grave, Acute, Circumflex, Tilde, Diaeresis, None, None, Cedilla, Grave, Acute, Circumflex, Diaeresis, Grave,
        Acute, Circumflex, Diaeresis, None, Tilde, Grave, Acute, Circumflex, Tilde, Diaeresis, None, None, Grave,
        Acute, Circumflex, Diaeresis, None, None, None,
    ];
    let (mut all, mut at) = ([0; 32], 0);
    while at < all.len() {
        all[at] = LETTERS[at] & 0x1f | (ACCENTS[at] as u8) << 5;
        at += 1;
    }
    all
};

/// A letter on the sheet.
struct Found {
    number: u8,
    accent: Accent,
    wide: u8,
    /// [`UNKNOWN`], [`OURS`] or neither.
    kind: u8,
}

impl Found {
    #[inline(always)]
    const fn new(number: usize, accent: Accent, kind: u8) -> Self {
        Self { number: number as u8, accent, wide: sheet::wide(number) as u8, kind }
    }
}

#[inline(always)]
fn find(code: u32, is_bold: bool) -> Found {
    let (alphabet, plain) = (if is_bold { COUNT } else { 0 }, code.wrapping_sub(FIRST.into()) as usize);
    if plain < COUNT { Found::new(alphabet + plain, Accent::None, 0) } else { find_other(code, is_bold, alphabet) }
}

/// The signs, and the letters with an accent.
#[inline(never)]
fn find_other(code: u32, is_bold: bool, alphabet: usize) -> Found {
    if let Some(sign) = SIGNS.iter().position(|sign| u32::from(sign.0) == code) {
        let number = if code == JOINED.into() { 0 } else { OTHERS + sign };
        return Found::new(number, Accent::None, SIGNS[sign].1);
    }
    let accented = if code & !0x3f == 0xc0 { ACCENTED[code as usize % 32] } else { 0 };
    if accented == 0 {
        return Found::new(BOX, Accent::None, UNKNOWN);
    }
    let accent = Accent::ALL[usize::from(accented >> 5) % 7];
    let letter =
        Found::new(alphabet + usize::from((accented & 0x1f | b'@') - FIRST) + (code & 0x20) as usize, accent, 0);
    // An "i" is thinner than most of its accents.
    Found { wide: letter.wide.max(accent.rows(is_bold).2 as u8), ..letter }
}

/// [`UNKNOWN`], [`OURS`] or neither.
pub fn kind(code: u32) -> u8 {
    find(code, false).kind
}

/// How wide the letter with this code is, without the gap after it.
#[inline(never)]
pub fn wide(code: u32, hand: Hand) -> i32 {
    let Found { wide, kind, .. } = find(code, hand.is_bold());
    match hand {
        Hand::Even => EVEN,
        Hand::Apart | Hand::BoldApart if kind != 0 => {
            let (boxes, digits) = boxes_and_digits(code);
            let digits = (0..digits).map(|at| sheet::wide(hand.alphabet() + usize::from(digit(code, at) - FIRST)) + 1);
            boxes * (sheet::wide(BOX) + 1) + digits.sum::<i32>() - 1
        }
        _ => wide.into(),
    }
}

/// How many boxes and how many digits stand for a letter that is not here. That is always as many, so that no other text looks
/// the same.
pub const fn boxes_and_digits(code: u32) -> (i32, u32) {
    if code > 0xffff { (2, 6) } else { (1, 4) }
}

/// This digit of the number of a letter, counted from the last one.
pub const fn digit(code: u32, at: u32) -> u8 {
    let digit = (code >> (4 * at) & 0xf) as u8;
    digit + if digit < 10 { b'0' } else { b'a' - 10 }
}

/// A letter as it is drawn.
pub struct Drawn {
    /// From one row over the capitals on, with the top dot in the lowest bit.
    pub columns: [u16; WIDEST + 1],
    pub wide: usize,
    pub is_unknown: bool,
}

#[inline(never)]
pub fn draw(code: u32, is_bold: bool) -> Drawn {
    let found = find(code, is_bold);
    let shift = u32::from(!sheet::starts_higher(code));
    let mut columns = [0; WIDEST + 1];
    for (to, dots) in columns.iter_mut().zip(sheet::columns(found.number.into())) {
        *to = dots << shift;
    }
    if found.accent != Accent::None {
        put_accent(&mut columns, &found, code, is_bold);
    }
    Drawn { columns, wide: found.wide.into(), is_unknown: found.kind & UNKNOWN != 0 }
}

/// An accent takes the place of the dot of an "i", and that has room beside it then. A capital gives up its third row, which
/// repeats the second, and the accent sits on it.
#[inline(never)]
fn put_accent(columns: &mut [u16; WIDEST + 1], found: &Found, code: u32, is_bold: bool) {
    let (upper, lower, mark) = found.accent.rows(is_bold);
    let wide = i32::from(found.wide);
    let before = (wide - sheet::wide(found.number.into())) / 2;
    let left = (wide - mark + i32::from(found.accent == Accent::Acute)) / 2;
    let (letter, is_above) = (*columns, found.accent != Accent::Cedilla);
    for (at, to) in (0..).zip(columns) {
        let dots = letter.get((at - before) as usize).copied().unwrap_or(0);
        let bit = mark - 1 - (at - left);
        let over = if (0..mark).contains(&bit) { (upper >> bit & 1 | (lower >> bit & 1) << 1) as u16 } else { 0 };
        *to = match code {
            0xec..=0xef => dots & !0b111,
            0xc0..0xe0 if is_above => dots & !0b1111 | (dots & 0b111) << 1,
            _ => dots,
        } | if is_above { over } else { over << 8 };
    }
}

/// The code of the letter that starts there, and where the next one does.
#[inline(always)]
pub fn code(text: &[u8], at: usize) -> Option<(u32, usize)> {
    if let Some(byte) = text.get(at)
        && byte.is_ascii()
    {
        return Some(((*byte).into(), at + 1));
    }
    code_at(text, at).map(|(code, next)| (code, next.get()))
}

/// The same, in no more than two registers: the next one is never at the start.
#[inline(never)]
fn code_at(text: &[u8], at: usize) -> Option<(u32, NonZeroUsize)> {
    let first = u32::from(*text.get(at)?);
    let more = match first {
        ..0xc0 => return Some((first, NonZeroUsize::new(at + 1)?)),
        0xc0..0xe0 => 1,
        0xe0..0xf0 => 2,
        _ => 3,
    };
    let rest = text.get(at + 1..=at + more)?;
    let code = rest.iter().fold(first & (0x3f >> more), |code, byte| code << 6 | u32::from(byte & 0x3f));
    Some((code, NonZeroUsize::new(at + more + 1)?))
}

/// Goes along a text, letter for letter.
struct Walk<'t> {
    text: &'t [u8],
    hand: Hand,
    /// Those that are as wide as the sheet says, from a space on.
    plain: &'static [Letter],
    /// Where this letter starts, and the next one. At the end both are there.
    at: usize,
    next: usize,
    code: u32,
    /// How wide all is up to the end of this letter.
    width: i32,
    /// Whether a line may end at it. None does at most of the others, which are seldom.
    may_end: bool,
}

impl<'t> Walk<'t> {
    #[inline(always)]
    fn new(text: &'t [u8], from: usize, hand: Hand) -> Self {
        let plain = if hand == Hand::Even { &[] } else { sheet::alphabet(hand.is_bold()) };
        Self { text, hand, plain, at: from, next: from, code: 0, width: -1, may_end: false }
    }

    #[inline(always)]
    fn step(&mut self) -> bool {
        self.at = self.next;
        let Some(byte) = self.text.get(self.at) else { return false };
        if let Some(letter) = self.plain.get(usize::from(byte.wrapping_sub(FIRST))) {
            (self.code, self.next, self.may_end) = (u32::from(*byte), self.at + 1, letter.may_end());
            self.width += letter.wide() + 1;
            return true;
        }
        let Some((code, next)) = code(self.text, self.at) else { return false };
        (self.code, self.next, self.may_end) = (code, next, code < 0x100);
        self.width += wide(code, self.hand) + 1;
        true
    }

    /// Goes on to a letter that a line may end at, or that has no room in this. All others are inside of a word.
    #[inline(always)]
    fn step_to_end(&mut self, room: i32) -> bool {
        while self.step() {
            if self.may_end || self.width > room {
                return true;
            }
        }
        false
    }

    /// Its only byte, or one that no line ends at.
    #[inline(always)]
    const fn byte(&self) -> u8 {
        if self.code < 0x100 { self.code as u8 } else { u8::MAX }
    }
}

/// How wide the text is, without the gap after its last letter.
#[inline(never)]
pub fn width(text: &[u8], hand: Hand) -> i32 {
    let mut walk = Walk::new(text, 0, hand);
    while walk.step() {}
    walk.width.max(0)
}

/// What is in a text, of what [`mod@look`] has.
#[inline(never)]
pub fn look(text: &[u8]) -> u8 {
    let (mut at, mut found, mut was_space) = (0, BLANK, true);
    while let Some((code, next)) = code(text, at) {
        let is_space = code == u32::from(b' ') || code == u32::from(b'\n');
        if is_space {
            found |= if was_space { LOOSE } else { 0 } | if code == u32::from(b'\n') { ENDS } else { 0 };
        } else {
            found &= !BLANK;
            if code.wrapping_sub(FIRST.into()) >= COUNT as u32 {
                found |= find(code, false).kind;
            }
        }
        (at, was_space) = (next, is_space);
    }
    if was_space && !text.is_empty() { found | LOOSE } else { found }
}

/// Where a line ends.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Break {
    /// Between words, when it can.
    Words,
    /// The same, and a line has a sign when nobody could tell how it goes on.
    Names,
    /// The same, and also between a number and its unit.
    Units,
    /// Wherever it is full, with the same signs.
    Letters,
}

/// The space between a number and its unit: "0.5 A" is read as one thing, so a line ends there only when both together are
/// wider than all of it. For words that are ours: where every letter of a name counts it is a sign like any other.
pub const JOINED: u8 = 0xa0;

/// What a word is made of. It knows no letter that the display does not have: the table with all that there are would take
/// 3 KB, and the updater has no room for it.
const fn is_in_word(code: u32) -> bool {
    matches!(code, 0x30..=0x39 | 0x41..=0x5a | 0x61..=0x7a | 0x25 | 0xb0 | 0xc0..=0x24f)
}

/// The units and the months in both languages, which are one thing with the number before them: those of one byte, of two, and
/// so on.
static UNITS_AND_MONTHS: [&str; 5] = [
    "%ABVghms",
    "°GBHzKBMBcmdBkBmAmmmsmVus",
    "°C°FGHzMHzbpmdBmkHzminJanFebMarAprMayJunJulAugSepOctNovDecjanfevmarabrmaijunjulagosetoutnovdez",
    "baudbits",
    "bytes",
];

/// Whether the space, the "-" or the "/" at this place is inside of something that is read as one: a date, "25/12/2026" or
/// "25 Dec 2026", or a number and its unit, "433.92 MHz".
#[inline(never)]
pub fn is_joined(text: &[u8], at: usize) -> bool {
    let byte = |at: usize| text.get(at).copied().unwrap_or(0);
    let Some(before) = at.checked_sub(1).map(byte) else { return false };
    let is_digit = |after: usize| byte(at + after).is_ascii_digit();
    if byte(at) != b' ' {
        return before.is_ascii_digit() && is_digit(1);
    }
    if before.is_ascii_alphabetic() {
        // The year after its month.
        return byte(at + 1) == b'2' && byte(at + 2) == b'0' && is_digit(3) && is_digit(4) && !is_digit(5);
    }
    if !before.is_ascii_digit() {
        return false;
    }
    let mut end = at + 1;
    while let Some((code, next)) = code(text, end)
        && is_in_word(code)
    {
        end = next;
    }
    let word = part(text, at + 1, end);
    let alike = word.len().checked_sub(1).and_then(|before| UNITS_AND_MONTHS.get(before));
    alike.is_some_and(|alike| alike.as_bytes().chunks(word.len()).any(|one| one[0] == word[0] && one == word))
}

/// Where a text has to end that starts here, to be no wider than this. Its lines count as one, up to the end of the first.
#[inline(never)]
pub fn end_within(text: &[u8], from: usize, room: i32, hand: Hand) -> usize {
    let mut walk = Walk::new(text, from, hand);
    while walk.step() && walk.width <= room && walk.code != u32::from(b'\n') {}
    walk.at
}

/// Where the line of a text ends that starts here, when it is this wide. That is here when it has no room for one letter.
#[inline(never)]
pub fn line_end(text: &[u8], from: usize, room: i32, hand: Hand, way: Break) -> usize {
    let mut walk = Walk::new(text, from, hand);
    // Behind the last letter where it could end. At the start it cannot: a sign alone on a line would belong to nothing.
    let (mut after_word, mut within_word) = (from, from);
    let is_joined = |at: usize| at > from && is_joined(text, at);
    let ends_word = |at: usize| way == Break::Units || !is_joined(at);
    while walk.step_to_end(room) {
        let (at, next, byte) = (walk.at, walk.next, walk.byte());
        if byte == b'\n' {
            return at;
        }
        if walk.width > room {
            return if way == Break::Letters || byte == b' ' && ends_word(at) {
                at
            } else if after_word > from {
                after_word
            } else if within_word > from {
                within_word
            } else {
                at
            };
        }
        if at == from || way == Break::Letters {
            continue;
        }
        match byte {
            b' ' if ends_word(at) => after_word = next,
            b' ' => within_word = next,
            b'-' | b'/' if is_joined(at) => {}
            // In our words it is a part of one: "Sub-GHz".
            b'-' | b'/' | b'_' if way == Break::Words => within_word = next,
            b'-' | b'/' | b'_' => after_word = next,
            // An address or a file also breaks before a dot, and a number does not.
            b'.' if text.get(next).is_some_and(u8::is_ascii_alphabetic) => within_word = at,
            JOINED if way == Break::Units => after_word = next,
            JOINED => within_word = next,
            _ => {}
        }
    }
    walk.at
}

/// Whether a line this wide ends in the middle of a word, and when it is asked also in the middle of a number with its unit,
/// or of a date in words.
#[inline(never)]
pub fn splits(text: &[u8], room: i32, hand: Hand, has_units: bool) -> bool {
    let (mut walk, mut before) = (Walk::new(text, 0, hand), 0);
    while walk.step_to_end(before + room) {
        let byte = walk.byte();
        // At the end of a word nobody sees a space.
        if walk.width > before + room && !is_space(byte) && byte != JOINED {
            return true;
        }
        let is_end = match byte {
            b'\n' | b'_' => true,
            b' ' | JOINED if !has_units => true,
            b' ' | b'-' | b'/' => !is_joined(text, walk.at),
            _ => false,
        };
        if is_end {
            before = walk.width + 1;
        }
    }
    false
}

pub const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

/// Where a line may end. A file often has a name without spaces.
pub const fn is_break(byte: u8) -> bool {
    matches!(byte, b' ' | b'_' | b'-' | b'/')
}

/// Where the first letter that is no space comes, from this place on.
#[inline(never)]
pub fn past_spaces(text: &[u8], mut at: usize) -> usize {
    while text.get(at).is_some_and(|byte| is_space(*byte)) {
        at += 1;
    }
    at
}

/// A part of a text, or nothing where it has none.
#[inline(never)]
pub fn part(text: &[u8], from: usize, end: usize) -> &[u8] {
    text.get(from..end).unwrap_or_default()
}

/// Where one line of a text ends, and where the next one starts. That is the end of the text when there is none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cut {
    pub end: usize,
    pub next: usize,
}

/// The line of a text that starts here, and where the first letter of the next one is. It has at least one letter, or a line
/// too narrow for any would never end.
pub fn cut_words(text: &[u8], from: usize, room: i32, hand: Hand) -> Cut {
    let end = at_least_one(text, from, line_end(text, from, room, hand, Break::Words));
    Cut { end, next: past_spaces(text, end) }
}

/// This end of the line that starts at `from`, or the one behind its first letter.
pub fn at_least_one(text: &[u8], from: usize, end: usize) -> usize {
    if end > from { end } else { code(text, from).map_or(from, |(_, next)| next) }
}

/// What large digits take, which stay in line however many there are.
#[derive(Clone, Copy)]
pub struct Sums {
    pub whole: i32,
    /// The text ends its parts at a [`PART`].
    pub widest: i32,
    pub parts: i32,
    pub has_unknown: bool,
}

/// Beside the width of what parts a text in two.
pub const PART: u8 = 0x80;

/// Adds up what the letters take, each by its code. One that takes nothing is not here.
#[inline(never)]
pub fn sums(text: &[u8], widths: &[u8]) -> Sums {
    let (mut at, mut before) = (0, 0);
    let mut sums = Sums { whole: 0, widest: 0, parts: 1, has_unknown: false };
    while let Some((code, next)) = code(text, at) {
        let width = widths.get(code as usize).copied().unwrap_or(0);
        sums.has_unknown |= width == 0;
        let is_part = width & PART != 0;
        sums.whole += i32::from(width & !PART);
        if is_part {
            (before, sums.parts) = (sums.whole, sums.parts + 1);
        } else {
            sums.widest = sums.widest.max(sums.whole - before);
        }
        at = next;
    }
    sums
}

/// How many bytes the end of a line takes, when a text has one here.
#[inline]
fn end_at(text: &[u8], at: usize) -> Option<usize> {
    match text.get(at)? {
        b'\n' => Some(1),
        b'\r' if text.get(at + 1) == Some(&b'\n') => Some(2),
        _ => None,
    }
}

/// Whether the line that starts here goes on from the one over it, and is none of the text itself.
#[inline]
pub fn goes_on(text: &[u8], from: usize) -> bool {
    from.checked_sub(1).and_then(|before| text.get(before)).is_some_and(|before| *before != b'\n')
}

/// How a text that a machine reads is laid out.
#[derive(Clone, Copy)]
pub struct Exact {
    /// One where no two letters look the same.
    pub hand: Hand,
    pub room: i32,
    /// How much further in a line starts that goes on from the one over it.
    pub further: i32,
    /// Whether a line ends where the text says so. In a value that is a letter like any other that is not here.
    pub has_ends: bool,
}

/// What the sign takes that says how such a line goes on, with its gap. "␣" and "¬" are as wide.
const SIGN: i32 = 4;

/// The line of such a text that starts here.
#[inline(never)]
pub fn cut_exactly(text: &[u8], from: usize, exact: &Exact) -> Cut {
    let Exact { hand, room, further, has_ends } = *exact;
    let room = if goes_on(text, from) { room - further } else { room };
    let is_digit = |at: usize| text.get(at).is_some_and(u8::is_ascii_digit);
    let mut walk = Walk::new(text, from, hand);
    // Where a sign after it still has room, and behind the last place before that where the line may end. The start is for
    // none.
    let (mut with_sign, mut after_break) = (from, from);
    while walk.step() {
        let (at, next, byte) = (walk.at, walk.next, walk.byte());
        if has_ends
            && is_space(byte)
            && let Some(length) = end_at(text, at)
        {
            return Cut { end: at, next: at + length };
        }
        if at > from {
            if walk.width > room {
                // Between two words it needs no sign. The last space of a line is not between two: nothing would show it.
                let is_space = |at: usize| {
                    text.get(at) == Some(&b' ') && at + 1 < text.len() && !(has_ends && end_at(text, at + 1).is_some())
                };
                let is_after_break = text.get(at - 1).is_some_and(|before| is_break(*before));
                let end = if with_sign == from || is_space(at) && !is_after_break { at } else { with_sign };
                let end = match end {
                    end if is_space(end) => end + 1,
                    _ if after_break > from => after_break,
                    end => end,
                };
                return Cut { end, next: end };
            }
            if with_sign == from && walk.width > room - SIGN {
                with_sign = at;
            }
        }
        let is_in_number = || matches!(byte, b'-' | b'/') && at > from && is_digit(at - 1) && is_digit(next);
        if with_sign == from && is_break(byte) && !is_in_number() {
            after_break = next;
        }
    }
    Cut { end: text.len(), next: text.len() }
}

/// Where the next letter goes in a text whose letters are all as wide, counted in letters. What a computer writes after each
/// line has no place.
#[inline]
pub const fn column_after(code: u32, column: i32) -> i32 {
    match code {
        0x09 => (column / 4 + 1) * 4,
        0x0d => column,
        _ => column + 1,
    }
}

/// The line of such a text that starts here, of at most this many letters, or one less when it [`goes_on`]. A longer one goes
/// on after its last space, unless that leaves most of the line empty.
#[inline(never)]
pub fn cut_even(text: &[u8], from: usize, most: i32) -> Cut {
    let most = most - i32::from(goes_on(text, from));
    let (mut at, mut column, mut after_word) = (from, 0, from);
    while let Some(letter) = text.get(at) {
        // Only the first byte of a letter counts.
        if letter & 0xc0 != 0x80 {
            if *letter <= b'\r'
                && let Some(length) = end_at(text, at)
            {
                return Cut { end: at, next: at + length };
            }
            column = column_after((*letter).into(), column);
            if column > most && at > from {
                let end = match letter {
                    b' ' => at + 1,
                    _ if 2 * (after_word - from) > at - from => after_word,
                    _ => at,
                };
                // The text may end the line right behind that space.
                return Cut { end, next: end + end_at(text, end).unwrap_or(0) };
            }
            if *letter == b' ' {
                after_word = at + 1;
            }
        }
        at += 1;
    }
    Cut { end: text.len(), next: text.len() }
}

/// A number that is almost never the same for two texts (FNV-1a).
#[inline(never)]
pub fn digest(before: u32, text: &[u8]) -> u32 {
    text.iter().fold(before ^ 0x811c_9dc5, |sum, byte| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193))
}
