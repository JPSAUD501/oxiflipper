// SPDX-License-Identifier: GPL-3.0-only

/// Beside the width of a letter that is not here, which is that of its box.
const BOX: u8 = 0x80;
/// Beside that of a sign that only our own words have.
const OURS: u8 = 0x40;
/// Beside that of a letter that a line may end at, and of a space of any kind.
const MAY_END: u8 = 0x20;
const WIDTH: u8 = 0x1f;
/// The signs of our own that come after "ÿ".
pub const SIGNS: [char; 4] = ['•', '…', '−', '␣'];

/// How wide each letter is, without the gap after it.
pub struct Widths {
    /// By its code, for nearly all that a text has, with what [`OURS`] and [`MAY_END`] say.
    pub latin: [u8; 256],
    /// In the order of [`SIGNS`].
    pub signs: [u8; SIGNS.len()],
    /// The box in the place of any other.
    pub unknown: u8,
    /// Where every letter counts, a box is followed by the number of the letter, and this is how wide its digits are.
    pub digits: Option<&'static [u8; 16]>,
}

impl Widths {
    /// From how wide those are that are here.
    pub const fn new(latin: [Option<u8>; 256], signs: [u8; SIGNS.len()], unknown: u8) -> Self {
        let mut widths = Self { latin: [unknown | BOX; 256], signs, unknown, digits: None };
        let mut code = 0;
        while code < latin.len() {
            if let Some(width) = latin[code] {
                widths.latin[code] = width;
            }
            widths.latin[code] |= match code as u8 {
                0xa0 => OURS | MAY_END,
                0xac => OURS,
                b' ' | b'\t'..=b'\r' | b'-' | b'/' | b'_' | b'.' => MAY_END,
                _ => 0,
            };
            code += 1;
        }
        widths
    }

    /// For a text in which no two letters look the same. One that is not here, or that is only ours, has its number.
    pub const fn told_apart(self, digits: &'static [u8; 16]) -> Self {
        let mut widths = Self { digits: Some(digits), ..self };
        let mut code = 0;
        while code < widths.latin.len() {
            if widths.latin[code] & (BOX | OURS) != 0 {
                let ends = widths.latin[code] & MAY_END;
                widths.latin[code] = spelled(code as u32, widths.unknown, digits) as u8 | ends;
            }
            code += 1;
        }
        widths
    }

    #[inline]
    pub const fn of(&self, letter: char) -> i32 {
        self.measure(letter as u32).0
    }

    /// The same, and whether a line may end at it. At most letters none does.
    #[inline]
    pub const fn of_word(&self, letter: char) -> (i32, bool) {
        let (width, may_end) = self.measure(letter as u32);
        (width, may_end != 0)
    }

    /// Whether the letter is here, and none of the signs that are only ours and look like others: "…" is like three dots.
    pub const fn has_in_names(&self, letter: char) -> bool {
        self.kind(letter as u32) & (BOX | OURS) == 0
    }

    /// How wide the letter with this code is, and whether a line [`MAY_END`] at it.
    #[inline(always)]
    const fn measure(&self, code: u32) -> (i32, u8) {
        if code < 256 {
            let letter = self.latin[code as usize];
            return ((letter & WIDTH) as i32, letter & MAY_END);
        }
        (self.measure_other(code), 0)
    }

    #[inline(never)]
    const fn measure_other(&self, code: u32) -> i32 {
        if let Some(digits) = self.digits {
            return spelled(code, self.unknown, digits);
        }
        if let Some(sign) = sign(code) { self.signs[sign] as i32 } else { self.unknown as i32 }
    }

    /// Whether the letter with this code is a [`BOX`], or one of [`OURS`].
    #[inline(always)]
    const fn kind(&self, code: u32) -> u8 {
        if code < 256 {
            self.latin[code as usize]
        } else if sign(code).is_some() {
            OURS
        } else {
            BOX
        }
    }
}

/// Where a letter is among the [`SIGNS`].
const fn sign(code: u32) -> Option<usize> {
    let mut at = 0;
    while at < SIGNS.len() {
        if SIGNS[at] as u32 == code {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// How many boxes and how many digits stand for a letter that is not here.
pub const fn boxes_and_digits(code: u32) -> (i32, i32) {
    if code > 0xffff { (2, 6) } else { (1, 4) }
}

/// How wide that is.
const fn spelled(code: u32, unknown: u8, digits: &[u8; 16]) -> i32 {
    let (boxes, mut count) = boxes_and_digits(code);
    let mut width = boxes * (unknown as i32 + 1) - 1;
    while count > 0 {
        count -= 1;
        width += digits[(code >> (4 * count) & 0xf) as usize] as i32 + 1;
    }
    width
}

/// The letter that starts here.
#[inline(never)]
pub fn letter(text: &str, at: usize) -> Option<char> {
    code(text.as_bytes(), at).and_then(|(code, _)| char::from_u32(code))
}

/// The code of the letter that starts here, and where the next one does. All of what comes in is text, so nothing looks
/// whether the bytes belong together.
#[inline(always)]
fn code(text: &[u8], at: usize) -> Option<(u32, usize)> {
    let first = u32::from(*text.get(at)?);
    if first < 0x80 { Some((first, at + 1)) } else { Some(long_code(text, at, first)) }
}

/// The same for one of two to four bytes. The first one says how many, and each of the others has six bits.
#[inline]
fn long_code(text: &[u8], at: usize, first: u32) -> (u32, usize) {
    let next = |after: usize| text.get(at + after).map_or(0, |byte| u32::from(byte & 0x3f));
    match first {
        ..0xe0 => ((first & 0x1f) << 6 | next(1), at + 2),
        0xe0..0xf0 => ((first & 0x0f) << 12 | next(1) << 6 | next(2), at + 3),
        _ => ((first & 0x07) << 18 | next(1) << 12 | next(2) << 6 | next(3), at + 4),
    }
}

/// How wide the text is, without the gap after its last letter. It stops as soon as that is more than `enough`.
#[inline(never)]
pub fn width(text: &str, widths: &Widths, enough: i32) -> i32 {
    let (text, mut at, mut width) = (text.as_bytes(), 0, -1);
    while width <= enough
        && let Some((code, next)) = code(text, at)
    {
        width += widths.measure(code).0 + 1;
        at = next;
    }
    width.max(0)
}

/// What there is to say of the letters of a text.
#[derive(Clone, Copy, Default)]
pub struct Look {
    /// A letter that is not here. The end of a line is none.
    pub has_unknown: bool,
    /// A sign that only our own words have.
    pub has_ours: bool,
    pub has_ends: bool,
    /// Nobody would see one of its spaces, because it is at an end of a line or of the text, or beside another one.
    pub has_loose_space: bool,
    /// It has nothing but spaces.
    pub is_blank: bool,
}

#[inline(never)]
pub fn look(text: &str, widths: &Widths) -> Look {
    /// Beside the kinds of the letters.
    const LETTER: u32 = 0x100;
    let (text, mut at, mut kinds) = (text.as_bytes(), 0, 0);
    let (mut has_ends, mut has_loose_space, mut was_space) = (false, false, true);
    while let Some(first) = text.get(at) {
        if matches!(first, b' ' | b'\n') {
            has_ends |= *first == b'\n';
            has_loose_space |= was_space;
            was_space = true;
            at += 1;
            continue;
        }
        was_space = false;
        let kind = if first.is_ascii() {
            at += 1;
            widths.latin[usize::from(*first)]
        } else {
            let (code, next) = long_code(text, at, u32::from(*first));
            at = next;
            widths.kind(code)
        };
        kinds |= u32::from(kind) | LETTER;
    }
    Look {
        has_unknown: kinds & u32::from(BOX) != 0,
        has_ours: kinds & u32::from(OURS) != 0,
        has_ends,
        has_loose_space: has_loose_space || was_space && !text.is_empty(),
        is_blank: kinds == 0,
    }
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

/// Whether the space at this place, which has a digit before it or a 2 after it, is inside of something that is read as
/// one, such as a date or a number with its unit.
pub type Joins = fn(&str, usize) -> bool;

/// Whether the space or the sign at this place joins what is around it, in the line that starts at `from`.
#[inline]
fn is_joined(text: &str, from: usize, at: usize, joins: Joins) -> bool {
    if at <= from {
        return false;
    }
    let is_digit = |at: usize| text.as_bytes().get(at).is_some_and(u8::is_ascii_digit);
    let is_after_digit = is_digit(at - 1);
    // Half a date is another one.
    if text.as_bytes().get(at) != Some(&b' ') {
        return is_after_digit && is_digit(at + 1);
    }
    // Only a digit before it can join anything, or the 2 of a year after it, so most of them are known at once.
    (is_after_digit || text.as_bytes().get(at + 1) == Some(&b'2')) && joins(text, at)
}

/// Where a text has to end that starts here, to be no wider than this. Its lines count as one, up to the end of the first.
#[inline(never)]
pub fn end_within(text: &str, from: usize, room: i32, widths: &Widths) -> usize {
    let (bytes, mut at, mut width) = (text.as_bytes(), from, -1);
    while let Some((code, next)) = code(bytes, at) {
        width += widths.measure(code).0 + 1;
        if width > room || code == u32::from(b'\n') {
            break;
        }
        at = next;
    }
    at
}

/// Where the line of a text ends that starts here, when it is this wide. That is here when it has no room for one letter.
#[inline(never)]
pub fn line_end(text: &str, from: usize, room: i32, widths: &Widths, way: Break, joins: Joins) -> usize {
    if way == Break::Letters {
        return end_within(text, from, room, widths);
    }
    let bytes = text.as_bytes();
    // Behind the last letter where it could end. At the start it cannot.
    let (mut at, mut width, mut after_word, mut within_word) = (from, -1, from, from);
    let past = loop {
        let Some((code, next)) = code(bytes, at) else { return bytes.len() };
        let (own, may_end) = widths.measure(code);
        width += own + 1;
        if may_end != 0 {
            if code == u32::from(b'\n') || width > room {
                break at;
            }
            // A sign alone on a line would belong to nothing.
            if at > from {
                match code as u8 {
                    b' ' if way == Break::Units || !is_joined(text, from, at, joins) => after_word = next,
                    b' ' => within_word = next,
                    b'-' | b'/' if is_joined(text, from, at, joins) => {}
                    // In our words it is a part of one: "Sub-GHz".
                    b'-' | b'/' | b'_' if way == Break::Words => within_word = next,
                    b'-' | b'/' | b'_' => after_word = next,
                    // An address or a file also breaks before a dot, and a number does not.
                    b'.' if bytes.get(next).is_some_and(u8::is_ascii_alphabetic) => within_word = at,
                    0xa0 if way == Break::Units => after_word = next,
                    0xa0 => within_word = next,
                    _ => {}
                }
            }
        } else if width > room {
            break at;
        }
        at = next;
    };
    let ends_word = match bytes.get(past) {
        Some(b'\n') => true,
        Some(b' ') => way == Break::Units || !is_joined(text, from, past, joins),
        _ => false,
    };
    match (ends_word, after_word > from, within_word > from) {
        (false, true, _) => after_word,
        (false, _, true) => within_word,
        _ => past,
    }
}

/// Where the first letter that is no space comes, from this place on.
#[inline(never)]
pub fn past_spaces(text: &str, mut at: usize) -> usize {
    let bytes = text.as_bytes();
    while let Some(space @ (b' ' | b'\t'..=b'\r')) = bytes.get(at) {
        at += 1;
        // Many of them are mostly alike.
        while bytes.get(at..at + 4).is_some_and(|four| *four == [*space; 4]) {
            at += 4;
        }
    }
    at
}

/// The line of a text that starts here, and where the first letter of the next one is. It has at least one letter, or a line
/// too narrow for any would never end.
#[inline(never)]
pub fn cut_words(text: &str, from: usize, room: i32, widths: &Widths, joins: Joins) -> Cut {
    let end = line_end(text, from, room, widths, Break::Words, joins);
    let end = if end > from { end } else { code(text.as_bytes(), from).map_or(from, |(_, next)| next) };
    Cut { end, next: past_spaces(text, end) }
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
pub fn sums(text: &str, widths: &[u8]) -> Sums {
    let (text, mut at) = (text.as_bytes(), 0);
    let (mut whole, mut before, mut widest, mut parts, mut has_unknown) = (0, 0, 0, 1, false);
    while let Some((code, next)) = code(text, at) {
        let width = widths.get(code as usize).copied().unwrap_or(0);
        has_unknown |= width == 0;
        if width & PART != 0 {
            widest = widest.max(whole - before);
            whole += i32::from(width & !PART);
            (before, parts) = (whole, parts + 1);
        } else {
            whole += i32::from(width);
        }
        at = next;
    }
    Sums { whole, widest: widest.max(whole - before), parts, has_unknown }
}

/// Whether a line this wide ends in the middle of a word, and when it is asked also in the middle of a number with its unit,
/// or of a date in words.
#[inline(never)]
pub fn splits(text: &str, room: i32, widths: &Widths, has_units: bool, joins: Joins) -> bool {
    let (bytes, mut at, mut width, mut spaces) = (text.as_bytes(), 0, -1, 0);
    while let Some((code, next)) = code(bytes, at) {
        let (own, may_end) = widths.measure(code);
        if may_end != 0 && matches!(code as u8, b' ' | 0xa0 | b'\t'..=b'\r') {
            // At the end of a word nobody sees them.
            spaces += own + 1;
        } else {
            width += spaces + own + 1;
            spaces = 0;
        }
        if width > room {
            return true;
        }
        let is_end = may_end != 0
            && match code as u8 {
                b'\n' => true,
                0xa0 => !has_units,
                b' ' if !has_units => true,
                b'_' => true,
                b' ' | b'-' | b'/' => !is_joined(text, 0, at, joins),
                _ => false,
            };
        if is_end {
            (width, spaces) = (-1, 0);
        }
        at = next;
    }
    false
}

/// Where one line of a text ends, and where the next one starts. That is the end of the text when there is none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cut {
    pub end: usize,
    pub next: usize,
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
pub fn goes_on(text: &str, from: usize) -> bool {
    from.checked_sub(1).and_then(|before| text.as_bytes().get(before)).is_some_and(|before| *before != b'\n')
}

/// How a text that a machine reads is laid out.
#[derive(Clone, Copy)]
pub struct Exact {
    /// They have to be [`Widths::told_apart`].
    pub widths: &'static Widths,
    pub room: i32,
    /// How much further in a line starts that goes on from the one over it.
    pub further: i32,
    /// What the sign takes that says how a line goes on, with its gap.
    pub sign: i32,
    /// Whether a line ends where the text says so. In a value that is a letter like any other that is not here.
    pub has_ends: bool,
}

/// The line of such a text that starts here.
#[inline(never)]
pub fn cut_exactly(text: &str, from: usize, exact: &Exact) -> Cut {
    let Exact { widths, room, further, sign, has_ends } = *exact;
    let bytes = text.as_bytes();
    let room = if goes_on(text, from) { room - further } else { room };
    let is_digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    // Where a sign after it still has room, and behind the last place before that where the line may end. The start is for
    // none.
    let (mut at, mut width, mut with_sign, mut after_break) = (from, -1, from, from);
    while let Some((code, next)) = code(bytes, at) {
        let (own, may_end) = widths.measure(code);
        if has_ends
            && may_end != 0
            && let Some(length) = end_at(bytes, at)
        {
            return Cut { end: at, next: at + length };
        }
        width += own + 1;
        if at > from {
            if width > room {
                // Between two words it needs no sign. The last space of a line is not between two: nothing would show it.
                let is_space = |at: usize| {
                    bytes.get(at) == Some(&b' ')
                        && at + 1 < bytes.len()
                        && !(has_ends && end_at(bytes, at + 1).is_some())
                };
                let is_after_break = matches!(bytes.get(at - 1), Some(b' ' | b'_' | b'-' | b'/'));
                let end = if with_sign == from || is_space(at) && !is_after_break { at } else { with_sign };
                let end = match end {
                    end if is_space(end) => end + 1,
                    _ if after_break > from => after_break,
                    end => end,
                };
                return Cut { end, next: end };
            }
            if with_sign == from && width > room - sign {
                with_sign = at;
            }
        }
        if may_end != 0 && with_sign == from {
            let is_break = match code as u8 {
                b' ' | b'_' => true,
                b'-' | b'/' => !(at > from && is_digit(at - 1) && is_digit(next)),
                _ => false,
            };
            if is_break {
                after_break = next;
            }
        }
        at = next;
    }
    Cut { end: bytes.len(), next: bytes.len() }
}

/// Where the next letter goes in a text whose letters are all as wide, counted in letters. What a computer writes after each
/// line has no place.
#[inline]
pub const fn column_after(letter: char, column: i32) -> i32 {
    match letter {
        '\t' => (column / 4 + 1) * 4,
        '\r' => column,
        _ => column + 1,
    }
}

/// The line of such a text that starts here, of at most this many letters, or one less when it [`goes_on`]. A longer one goes
/// on after its last space, unless that leaves most of the line empty.
#[inline(never)]
pub fn cut_even(text: &str, from: usize, most: i32) -> Cut {
    let bytes = text.as_bytes();
    // A file has many lines with nothing in them.
    if bytes.get(from) == Some(&b'\n') {
        return Cut { end: from, next: from + 1 };
    }
    let most = most - i32::from(goes_on(text, from));
    let (mut at, mut column, mut after_word) = (from, 0, from);
    while let Some(letter) = bytes.get(at) {
        // Only the first byte of a letter counts.
        if letter & 0xc0 != 0x80 {
            if *letter <= b'\r'
                && let Some(length) = end_at(bytes, at)
            {
                return Cut { end: at, next: at + length };
            }
            column = column_after(*letter as char, column);
            if column > most && at > from {
                let end = match letter {
                    b' ' => at + 1,
                    _ if 2 * (after_word - from) > at - from => after_word,
                    _ => at,
                };
                // The text may end the line right behind that space.
                return Cut { end, next: end + end_at(bytes, end).unwrap_or(0) };
            }
            if *letter == b' ' {
                after_word = at + 1;
            }
        }
        at += 1;
    }
    Cut { end: bytes.len(), next: bytes.len() }
}

/// A number that is almost never the same for two texts (FNV-1a). Four bytes go in one step, because a picture has this of
/// each name in it, however long that is.
#[inline(never)]
pub fn digest(before: u32, text: &str) -> u32 {
    let add = |sum: u32, byte: &u8| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193);
    let (fours, rest) = text.as_bytes().as_chunks();
    let whole = fours.iter().fold(before ^ 0x811c_9dc5, |sum, [a, b, c, d]| add(add(add(add(sum, a), b), c), d));
    rest.iter().fold(whole, add)
}
