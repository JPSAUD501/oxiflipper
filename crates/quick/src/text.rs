// SPDX-License-Identifier: GPL-3.0-only

//! Along a text, letter for letter. A text is its bytes here: to take a part of one asks nothing then, and all of what comes in
//! is text.

use core::num::NonZeroUsize;

use crate::sheet::{self, BOX, COUNT, FIRST, OTHERS, WIDEST};

/// Which letters a text is in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Regular,
    Bold,
    /// Where no two letters may look the same. One that is not here, or that is only ours, is a box with its number.
    Apart,
    BoldApart,
    /// The regular ones, each in a place as wide for all of them.
    Even,
}

/// The widest place of a letter that is [`Hand::Even`], without the gap after it.
pub const EVEN: i32 = 5;

impl Hand {
    const ALL: [Self; 5] = [Self::Regular, Self::Bold, Self::Apart, Self::BoldApart, Self::Even];

    #[inline(always)]
    const fn is_bold(self) -> bool {
        matches!(self, Self::Bold | Self::BoldApart)
    }

    #[inline(always)]
    const fn is_apart(self) -> bool {
        matches!(self, Self::Apart | Self::BoldApart)
    }

    /// How wide the letter with this code is, without the gap after it. [`WIDTHS`] has most of them.
    #[inline(never)]
    const fn wide(self, code: u32) -> i32 {
        match self {
            Self::Even => EVEN,
            Self::Apart | Self::BoldApart if code >= 0x100 || kind(code) != 0 => spelled(code, self.is_bold()),
            _ => find(code, self.is_bold()).wide as i32,
        }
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

/// Where a sign is after the alphabets on the sheet, and whether only our own words have it.
const fn sign(code: u32) -> Option<(usize, u8)> {
    Some(match code {
        0xb0 => (0, 0),
        0xb7 => (1, 0),
        0x2022 => (2, OURS),
        0x2026 => (3, OURS),
        0x2212 => (4, OURS),
        0x2423 => (5, OURS),
        0xac => (6, OURS),
        _ => return None,
    })
}

/// Every sign from 0x100 on is between these.
const OUR_SIGNS: core::ops::RangeInclusive<u32> = 0x2022..=0x2423;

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
    const fn rows(self, is_bold: bool) -> (u32, u32, i32) {
        const ROWS: [[u32; 3]; 7] = [
            [0; 3],
            [0b10, 0b01, 2],
            [0b01, 0b10, 2],
            [0b010, 0b101, 3],
            [0b0101, 0b1010, 4],
            [0b101, 0, 3],
            [0b01, 0b10, 2],
        ];
        let [upper, lower, wide] = ROWS[self as usize];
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

/// The letter on the sheet that one from "À" on is made of, and its accent.
const fn parts_of(code: u32, alphabet: usize) -> Option<(usize, Accent)> {
    let accented = ACCENTED[code as usize % 32];
    if accented == 0 {
        return None;
    }
    let letter = (accented & 0x1f | b'@') - FIRST + (code & 0x20) as u8;
    Some((alphabet + letter as usize, Accent::ALL[accented as usize >> 5]))
}

/// The first letter with an accent. All of them are under 0x100.
const LATIN: u32 = 0xc0;
/// After those up to 0x100 comes the box of a letter that is not here, or nothing where its number is behind it.
const BOXED: usize = 0x100;
/// And "…", which names have too.
const DOTS: usize = BOXED + 1;
type Widths = [u8; DOTS + 1];
/// Beside the width of what a line may end at. Some that are seldom have it too.
const MAY_END: u8 = 0x80;

/// How wide each letter is for each [`Hand`], by its code. A text is measured many times for a picture.
static WIDTHS: [Widths; 5] = {
    let (mut all, mut left) = ([[0; DOTS + 1]; 5], Hand::ALL.as_slice());
    while let [hand, rest @ ..] = left {
        let (widths, mut code) = (&mut all[*hand as usize], 0);
        while code < BOXED {
            let may_end = matches!(code as u8, 0..=b' ' | b'-' | b'.' | b'/' | b'_' | 0x7f..0xc0);
            widths[code] = hand.wide(code as u32) as u8 | if may_end { MAY_END } else { 0 };
            code += 1;
        }
        if !hand.is_apart() {
            (widths[BOXED], widths[DOTS]) = (hand.wide(0xffff) as u8, hand.wide('…' as u32) as u8);
        }
        left = rest;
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
const fn find(code: u32, is_bold: bool) -> Found {
    let (alphabet, plain) = (if is_bold { COUNT } else { 0 }, code.wrapping_sub(FIRST as u32) as usize);
    if plain < COUNT { Found::new(alphabet + plain, Accent::None, 0) } else { find_other(code, is_bold) }
}

/// The signs, and the letters with an accent.
#[inline(never)]
const fn find_other(code: u32, is_bold: bool) -> Found {
    if code & !0x3f == LATIN
        && let Some((number, accent)) = parts_of(code, if is_bold { COUNT } else { 0 })
    {
        // An "i" is thinner than most of its accents.
        let (letter, mark) = (sheet::wide(number), accent.rows(is_bold).2);
        let wide = if letter > mark { letter } else { mark } as u8;
        return Found { wide, ..Found::new(number, accent, 0) };
    }
    match sign(code) {
        Some((sign, kind)) => Found::new(OTHERS + sign, Accent::None, kind),
        None if code == JOINED as u32 => Found::new(0, Accent::None, OURS),
        None => Found::new(BOX, Accent::None, UNKNOWN),
    }
}

/// [`UNKNOWN`], [`OURS`] or neither.
pub const fn kind(code: u32) -> u8 {
    match code {
        0x20..0x7f => 0,
        ..0x20 => UNKNOWN,
        LATIN..0x100 if ACCENTED[code as usize % 32] != 0 => 0,
        _ if code == JOINED as u32 => OURS,
        _ => match sign(code) {
            Some((_, kind)) => kind,
            None => UNKNOWN,
        },
    }
}

/// How wide the letter with this code is, without the gap after it.
#[inline(never)]
pub fn wide(code: u32, hand: Hand) -> i32 {
    (look_up(code, hand) & !MAY_END).into()
}

/// The same, with [`MAY_END`].
#[inline(always)]
fn look_up(code: u32, hand: Hand) -> u8 {
    let widths = &WIDTHS[hand as usize];
    let at = match code {
        ..0x100 => code as usize,
        0x2026 => DOTS,
        _ => BOXED,
    };
    match widths[at] {
        // Nobody writes one of our other signs in a long text.
        wide @ 1.. if at != BOXED || !OUR_SIGNS.contains(&code) => wide,
        _ => hand.wide(code) as u8,
    }
}

/// How wide each digit of such a number is with the gap after it, in regular letters and in bold ones.
static DIGITS_WIDE: [[u8; 16]; 2] = {
    let (mut all, mut at) = ([[0; 16]; 2], 0);
    while at < 32 {
        let letter = (digit(at % 16, 0) - FIRST) as usize;
        all[at as usize / 16][at as usize % 16] = sheet::wide(at as usize / 16 * COUNT + letter) as u8 + 1;
        at += 1;
    }
    all
};

/// How wide a box is with the number of a letter behind it.
#[inline(never)]
const fn spelled(code: u32, is_bold: bool) -> i32 {
    let (boxes, mut digits) = boxes_and_digits(code);
    let mut wide = boxes * (sheet::wide(BOX) + 1) - 1;
    while digits > 0 {
        digits -= 1;
        wide += DIGITS_WIDE[is_bold as usize][(code >> (4 * digits)) as usize % 16] as i32;
    }
    wide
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
    if before > 0 {
        columns.rotate_right(before as usize);
    }
    let is_above = found.accent != Accent::Cedilla;
    match code {
        0xec..=0xef => columns.iter_mut().for_each(|dots| *dots &= !0b111),
        0xc0..0xe0 if is_above => columns.iter_mut().for_each(|dots| *dots = *dots & !0b1111 | (*dots & 0b111) << 1),
        _ => {}
    }
    let left = (wide - mark + i32::from(found.accent == Accent::Acute)) / 2;
    for (dots, bit) in columns.iter_mut().skip(left as usize).zip((0..mark).rev()) {
        let over = (upper >> bit & 1 | (lower >> bit & 1) << 1) as u16;
        *dots |= if is_above { over } else { over << 8 };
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
    let (code, next) = decode(text, at, *text.get(at)?);
    Some((code, NonZeroUsize::new(next)?))
}

/// The same when its first byte is at hand. That says how many there are, and each of the others has six bits.
#[inline(always)]
fn decode(text: &[u8], at: usize, first: u8) -> (u32, usize) {
    let bits = |after: usize| text.get(at + after).map_or(0, |byte| u32::from(byte & 0x3f));
    let start = |mask: u8| u32::from(first & mask);
    match first {
        ..0xc0 => (first.into(), at + 1),
        0xc0..0xe0 => (start(0x1f) << 6 | bits(1), at + 2),
        0xe0..0xf0 => (start(0x0f) << 12 | bits(1) << 6 | bits(2), at + 3),
        _ => (start(0x07) << 18 | bits(1) << 12 | bits(2) << 6 | bits(3), at + 4),
    }
}

/// Goes along a text, letter for letter.
struct Walk<'t> {
    text: &'t [u8],
    hand: Hand,
    widths: &'static Widths,
    /// Where this letter starts, and the next one. At the end both are there.
    at: usize,
    next: usize,
    code: u32,
    /// How wide all is up to the end of this letter.
    width: i32,
    /// Whether a line may end at it.
    may_end: bool,
}

impl<'t> Walk<'t> {
    #[inline(always)]
    fn new(text: &'t [u8], from: usize, hand: Hand) -> Self {
        Self { text, hand, widths: &WIDTHS[hand as usize], at: from, next: from, code: 0, width: -1, may_end: false }
    }

    #[inline(always)]
    fn step(&mut self) -> bool {
        self.at = self.next;
        let Some(byte) = self.text.get(self.at) else { return false };
        let wide = if byte.is_ascii() {
            (self.code, self.next) = ((*byte).into(), self.at + 1);
            self.widths[usize::from(*byte)]
        } else {
            (self.code, self.next) = decode(self.text, self.at, *byte);
            look_up(self.code, self.hand)
        };
        self.may_end = wide & MAY_END != 0;
        self.width += i32::from(wide & !MAY_END) + 1;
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

/// How wide the text is, without the gap after its last letter. It stops as soon as that is more than `enough`.
#[inline(never)]
pub fn width(text: &[u8], hand: Hand, enough: i32) -> i32 {
    let mut walk = Walk::new(text, 0, hand);
    while walk.width <= enough && walk.step() {}
    walk.width.max(0)
}

/// The first letter of a text that does not end within so many dots, and how far from the start it is. All of them before it can
/// be left out in one step.
#[inline(never)]
pub fn first_behind(text: &[u8], room: i32, hand: Hand) -> (usize, i32) {
    let (mut walk, mut before) = (Walk::new(text, 0, hand), 0);
    while walk.step() && walk.width <= room {
        before = walk.width + 1;
    }
    (walk.at, before)
}

/// The letter that starts here, where the next one does, and how wide it is. What is inside of a word goes on up to where the word
/// ends or this much room does, because no line ends at it: that is one step then.
#[inline(never)]
pub fn run(text: &[u8], at: usize, room: i32, hand: Hand) -> Option<(u32, usize, i32)> {
    let mut walk = Walk::new(text, at, hand);
    if !walk.step() {
        return None;
    }
    let code = walk.code;
    let (mut next, mut width) = (walk.next, walk.width);
    if !walk.may_end {
        while walk.step() && !walk.may_end && walk.width <= room {
            (next, width) = (walk.next, walk.width);
        }
    }
    Some((code, next, width))
}

/// Where the longest end of a text starts that is no wider than this, and not before `from`.
#[inline(never)]
pub fn start_within(text: &[u8], from: usize, room: i32, hand: Hand) -> usize {
    let (mut start, mut at, mut width) = (text.len(), text.len(), -1);
    while at > from {
        at -= 1;
        // Only the first byte of a letter counts.
        if text[at] & 0xc0 != 0x80 {
            width += wide(decode(text, at, text[at]).0, hand) + 1;
            if width > room {
                break;
            }
            start = at;
        }
    }
    start
}

/// What is in a text, of what [`mod@look`] has.
#[inline(never)]
pub fn look(text: &[u8]) -> u8 {
    let (mut at, mut found, mut was_space) = (0, BLANK, true);
    while let Some(first) = text.get(at) {
        // Nearly all are these, and there is nothing to say of them.
        if first.is_ascii_graphic() {
            (at, found, was_space) = (at + 1, found & !BLANK, false);
            continue;
        }
        let (code, next) = decode(text, at, *first);
        let is_space = code == u32::from(b' ') || code == u32::from(b'\n');
        if is_space {
            found |= if was_space { LOOSE } else { 0 } | if code == u32::from(b'\n') { ENDS } else { 0 };
        } else {
            found &= !BLANK;
            found |= kind(code);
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
#[inline(always)]
fn is_joined(text: &[u8], at: usize) -> bool {
    // Only a digit before it can join anything, or the 2 of a year after it, so most of them are known at once.
    let is_after_digit = at.checked_sub(1).and_then(|before| text.get(before)).is_some_and(u8::is_ascii_digit);
    (is_after_digit || text.get(at + 1) == Some(&b'2')) && joins(text, at)
}

/// The same for one that has a digit before it, or a 2 after it.
#[inline(never)]
pub fn joins(text: &[u8], at: usize) -> bool {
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
    while let Some(space) = text.get(at)
        && is_space(*space)
    {
        at += 1;
        // Most of the time there is one, and many of them are mostly alike.
        while text.get(at) == Some(space) && text.get(at..at + 4).is_some_and(|four| *four == [*space; 4]) {
            at += 4;
        }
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
        if width & PART != 0 {
            sums.widest = sums.widest.max(sums.whole - before);
            before = sums.whole + i32::from(width & !PART);
            sums.parts += 1;
        }
        sums.whole += i32::from(width & !PART);
        at = next;
    }
    sums.widest = sums.widest.max(sums.whole - before);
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
#[inline(always)]
pub fn cut_even(text: &[u8], from: usize, most: i32) -> Cut {
    // A text can be thousands of these.
    if text.get(from) == Some(&b'\n') { Cut { end: from, next: from + 1 } } else { cut_letters(text, from, most) }
}

#[inline(never)]
fn cut_letters(text: &[u8], from: usize, most: i32) -> Cut {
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

/// A number that is almost never the same for two texts (FNV-1a). Four bytes go in one step, because a picture has this of each
/// name in it, however long that is.
#[inline(never)]
pub fn digest(before: u32, text: &[u8]) -> u32 {
    let add = |sum: u32, byte: &u8| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193);
    let (fours, rest) = text.as_chunks();
    let whole = fours.iter().fold(before ^ 0x811c_9dc5, |sum, [a, b, c, d]| add(add(add(add(sum, a), b), c), d));
    rest.iter().fold(whole, add)
}
