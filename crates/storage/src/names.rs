// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use crate::Error;

/// The longest name, in the letters of UTF-16. Both file systems have this limit.
pub const LONGEST_NAME: usize = 255;

/// The file where a change waits until all of it is on the card. It fits the short form of FAT, so that it takes one
/// entry there and making it is one write.
pub(crate) const PLAN: &str = "OXIFLIP.LOG";

/// A name as the card has it. What is not a letter, which only a damaged card has, shows as `�`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name<'a>(pub(crate) &'a [u16]);

impl Name<'_> {
    pub fn letters(&self) -> impl Iterator<Item = char> {
        char::decode_utf16(self.0.iter().copied()).map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
    }

    /// The name as text, in a buffer of the caller. `None` when it does not fit: three bytes for each letter of
    /// [`LONGEST_NAME`] always do.
    pub fn text<'t>(&self, into: &'t mut [u8]) -> Option<&'t str> {
        let mut end = 0;
        for letter in self.letters() {
            end += letter.encode_utf8(into.get_mut(end..end + letter.len_utf8())?).len();
        }
        str::from_utf8(&into[..end]).ok()
    }

    /// Whether both are the name of the same file. Large and small letters are the same, in any alphabet.
    pub fn is(&self, other: &str) -> bool {
        self.0.iter().copied().map(upper).eq(other.encode_utf16().map(upper))
    }
}

impl fmt::Display for Name<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.letters().try_for_each(|letter| fmt::Write::write_char(out, letter))
    }
}

fn is_one_of(these: &[u8], letter: char) -> bool {
    u8::try_from(letter).is_ok_and(|letter| these.contains(&letter))
}

/// Whether a file may get this name.
pub(crate) fn check(name: &str) -> Result<(), Error> {
    // Searched as bytes: to look for a letter in a text brings a kilobyte more, and the updater has no room for it.
    let refused = |letter: char| letter < ' ' || letter == '\u{7f}' || is_one_of(b"\\/:*?\"<>|", letter);
    let length = name.encode_utf16().count();
    // A computer with Windows cannot open a name that ends like this. It also covers "." and "..".
    let ends_badly = name.ends_with(['.', ' ']);
    if length == 0 || length > LONGEST_NAME || ends_badly || name.contains(refused) || is_plan(name) {
        return Err(Error::BadName);
    }
    Ok(())
}

pub(crate) fn is_plan(name: &str) -> bool {
    name.eq_ignore_ascii_case(PLAN)
}

/// The folder that a path is in, and its own name. `None` is the root, which is in nothing.
#[inline(never)]
pub fn split_path(path: &str) -> Option<(&str, &str)> {
    let path = path.trim_end_matches('/');
    (!path.is_empty()).then(|| cut(path, b'/'))
}

/// What is before and after the last of a sign. Without one, all of it is after.
// Bytes and not letters, because what looks for a letter from the end takes 400 bytes of the updater.
#[inline(never)]
fn cut(text: &str, sign: u8) -> (&str, &str) {
    let after = text.bytes().rposition(|byte| byte == sign).map_or(0, |at| at + 1);
    (text.get(..after.saturating_sub(1)).unwrap_or_default(), text.get(after..).unwrap_or_default())
}

/// The large form of a letter, as the exFAT specification recommends it and as Windows uses it for both systems.
pub(crate) fn upper(letter: u16) -> u16 {
    if letter < 0x80 {
        return if (0x61..=0x7a).contains(&letter) { letter - 0x20 } else { letter };
    }
    let after = SMALL.partition_point(|run| run.0 <= letter);
    let Some(&(first, count, apart, add)) = SMALL[..after].last() else { return letter };
    let past = letter - first;
    let is_small = past.is_multiple_of(u16::from(apart)) && past / u16::from(apart) < u16::from(count);
    if is_small { letter.wrapping_add_signed(add) } else { letter }
}

/// The up-case table of an exFAT card, as pairs of bytes: a letter for each place, and `0xffff` with a count for a
/// long stretch that stays as it is.
pub(crate) struct Table {
    letter: u32,
    skipped: Option<u16>,
}

impl Table {
    pub const LENGTH: u32 = 5836;
    pub const SUM: u32 = 0xe619_d30d;

    pub fn new() -> Self {
        Self { letter: 0, skipped: None }
    }
}

impl Iterator for Table {
    type Item = u16;

    fn next(&mut self) -> Option<u16> {
        if let Some(count) = self.skipped.take() {
            return Some(count);
        }
        let first = u16::try_from(self.letter).ok()?;
        let here = SMALL.partition_point(|run| run.0 < first);
        let same = SMALL.get(here).map_or(0x1_0000, |run| u32::from(run.0)) - self.letter;
        // The table that the specification prints leaves the shorter stretches as they are.
        if same > 512 && upper(first) == first {
            self.letter += same;
            self.skipped = Some(same as u16);
            return Some(0xffff);
        }
        self.letter += 1;
        Some(upper(first))
    }
}

/// The letters that have a large form: the first, how many, how far apart, and what leads to the large one.
const SMALL: [(u16, u8, u8, i16); 119] = [
    (0x0061, 26, 1, -32),
    (0x00e0, 23, 1, -32),
    (0x00f8, 7, 1, -32),
    (0x00ff, 1, 1, 121),
    (0x0101, 24, 2, -1),
    (0x0133, 3, 2, -1),
    (0x013a, 8, 2, -1),
    (0x014b, 23, 2, -1),
    (0x017a, 3, 2, -1),
    (0x0180, 1, 1, 195),
    (0x0183, 2, 2, -1),
    (0x0188, 1, 1, -1),
    (0x018c, 1, 1, -1),
    (0x0192, 1, 1, -1),
    (0x0195, 1, 1, 97),
    (0x0199, 1, 1, -1),
    (0x019a, 1, 1, 163),
    (0x019e, 1, 1, 130),
    (0x01a1, 3, 2, -1),
    (0x01a8, 1, 1, -1),
    (0x01ad, 1, 1, -1),
    (0x01b0, 1, 1, -1),
    (0x01b4, 2, 2, -1),
    (0x01b9, 1, 1, -1),
    (0x01bd, 1, 1, -1),
    (0x01bf, 1, 1, 56),
    (0x01c6, 1, 1, -2),
    (0x01c9, 1, 1, -2),
    (0x01cc, 1, 1, -2),
    (0x01ce, 8, 2, -1),
    (0x01dd, 1, 1, -79),
    (0x01df, 9, 2, -1),
    (0x01f3, 1, 1, -2),
    (0x01f5, 1, 1, -1),
    (0x01f9, 20, 2, -1),
    (0x0223, 9, 2, -1),
    (0x023a, 1, 1, 10795),
    (0x023c, 1, 1, -1),
    (0x023e, 1, 1, 10792),
    (0x0242, 1, 1, -1),
    (0x0247, 5, 2, -1),
    (0x0253, 1, 1, -210),
    (0x0254, 1, 1, -206),
    (0x0256, 2, 1, -205),
    (0x0259, 1, 1, -202),
    (0x025b, 1, 1, -203),
    (0x0260, 1, 1, -205),
    (0x0263, 1, 1, -207),
    (0x0268, 1, 1, -209),
    (0x0269, 1, 1, -211),
    (0x026b, 1, 1, 10743),
    (0x026f, 1, 1, -211),
    (0x0272, 1, 1, -213),
    (0x0275, 1, 1, -214),
    (0x027d, 1, 1, 10727),
    (0x0280, 1, 1, -218),
    (0x0283, 1, 1, -218),
    (0x0288, 1, 1, -218),
    (0x0289, 1, 1, -69),
    (0x028a, 2, 1, -217),
    (0x028c, 1, 1, -71),
    (0x0292, 1, 1, -219),
    (0x037b, 3, 1, 130),
    (0x03ac, 1, 1, -38),
    (0x03ad, 3, 1, -37),
    (0x03b1, 17, 1, -32),
    (0x03c2, 1, 1, -31),
    (0x03c3, 9, 1, -32),
    (0x03cc, 1, 1, -64),
    (0x03cd, 2, 1, -63),
    (0x03d9, 12, 2, -1),
    (0x03f2, 1, 1, 7),
    (0x03f8, 1, 1, -1),
    (0x03fb, 1, 1, -1),
    (0x0430, 32, 1, -32),
    (0x0450, 16, 1, -80),
    (0x0461, 17, 2, -1),
    (0x048b, 27, 2, -1),
    (0x04c2, 7, 2, -1),
    (0x04cf, 1, 1, -15),
    (0x04d1, 34, 2, -1),
    (0x0561, 38, 1, -48),
    (0x1d7d, 1, 1, 3814),
    (0x1e01, 75, 2, -1),
    (0x1ea1, 45, 2, -1),
    (0x1f00, 8, 1, 8),
    (0x1f10, 6, 1, 8),
    (0x1f20, 8, 1, 8),
    (0x1f30, 8, 1, 8),
    (0x1f40, 6, 1, 8),
    (0x1f51, 4, 2, 8),
    (0x1f60, 8, 1, 8),
    (0x1f70, 2, 1, 74),
    (0x1f72, 4, 1, 86),
    (0x1f76, 2, 1, 100),
    (0x1f78, 2, 1, 128),
    (0x1f7a, 2, 1, 112),
    (0x1f7c, 2, 1, 126),
    (0x1f80, 8, 1, 8),
    (0x1f90, 8, 1, 8),
    (0x1fa0, 8, 1, 8),
    (0x1fb0, 2, 1, 8),
    (0x1fb3, 1, 1, 9),
    (0x1fcc, 1, 1, -9),
    (0x1fd0, 2, 1, 8),
    (0x1fe0, 2, 1, 8),
    (0x1fe5, 1, 1, 7),
    (0x1ffc, 1, 1, -9),
    (0x214e, 1, 1, -28),
    (0x2170, 16, 1, -16),
    (0x2184, 1, 1, -1),
    (0x24d0, 26, 1, -26),
    (0x2c30, 47, 1, -48),
    (0x2c61, 1, 1, -1),
    (0x2c68, 3, 2, -1),
    (0x2c76, 1, 1, -1),
    (0x2c81, 50, 2, -1),
    (0x2d00, 38, 1, -7264),
    (0xff41, 26, 1, -32),
];

/// The upper half of code page 850, which is what the other firmware writes in the short names of FAT.
const CODE_PAGE: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{ad}±‗¾¶§÷¸°¨·¹³²■\u{a0}";

pub(crate) fn from_code_page(byte: u8) -> u16 {
    match byte {
        0..0x80 => u16::from(byte),
        _ => CODE_PAGE.chars().nth(usize::from(byte - 0x80)).map_or(0xfffd, |letter| letter as u16),
    }
}

pub(crate) fn to_code_page(letter: char) -> Option<u8> {
    match letter {
        ' '..='~' => Some(letter as u8),
        _ => CODE_PAGE.chars().position(|known| known == letter).map(|place| 0x80 + place as u8),
    }
}

/// The short name that every file on FAT has: eight letters and three.
#[derive(Clone, Copy)]
pub(crate) struct Short {
    pub letters: [u8; 11],
    /// Which of the two parts is in small letters.
    pub small: u8,
    /// It says everything, so that no long name is needed.
    pub whole: bool,
    seed: u16,
}

pub(crate) const SMALL_NAME: u8 = 0x08;
pub(crate) const SMALL_ENDING: u8 = 0x10;
/// How many numbers a short name tries before it takes letters from a sum of the long one.
pub(crate) const NUMBERED: u8 = 4;

impl Short {
    pub fn new(name: &str) -> Self {
        // A name that starts with a dot has no ending.
        let (stem, ending) = match cut(name, b'.') {
            ("", _) => (name, ""),
            both => both,
        };
        let mut short = Self { letters: [b' '; 11], small: 0, whole: true, seed: sum(name) };
        let (first, last) = short.letters.split_at_mut(8);
        for (part, letters, flag) in [(stem, first, SMALL_NAME), (ending, last, SMALL_ENDING)] {
            let mut at = 0;
            let (mut large, mut small) = (false, false);
            for letter in part.chars() {
                let fits = letter.is_ascii_alphanumeric() || is_one_of(b"!#$%&'()-@^_`{}~", letter);
                short.whole &= fits && at < letters.len();
                if letter == '.' || letter == ' ' || at >= letters.len() {
                    continue;
                }
                large |= letter.is_ascii_uppercase();
                small |= letter.is_ascii_lowercase();
                letters[at] = if fits { letter.to_ascii_uppercase() as u8 } else { b'_' };
                at += 1;
            }
            short.whole &= !(large && small);
            if small {
                short.small |= flag;
            }
        }
        short.whole &= short.letters[0] != b' ';
        if !short.whole {
            short.small = 0;
        }
        short
    }

    /// The short name with a number, for when it does not say everything: `REMOTE~1`, and `RE4F2A~1` once those
    /// with the lower numbers are taken.
    pub fn numbered(&self, number: u32) -> [u8; 11] {
        let mut letters = self.letters;
        let stem = letters[..8].iter().position(|&letter| letter == b' ').unwrap_or(8);
        let (at, digit) = if number < u32::from(NUMBERED) {
            (stem.min(6), b'1' + number as u8)
        } else {
            let start = stem.min(2);
            let mixed = self.seed.wrapping_add((number as u16).wrapping_mul(0x9e37));
            for place in 0..4 {
                letters[start + place] = b"0123456789ABCDEF"[usize::from(mixed >> (12 - 4 * place) & 0xf)];
            }
            (start + 4, b'1')
        };
        letters[at] = b'~';
        letters[at + 1] = digit;
        letters[at + 2..8].fill(b' ');
        letters
    }
}

fn sum(name: &str) -> u16 {
    name.encode_utf16().fold(0, |sum: u16, letter| sum.rotate_right(1).wrapping_add(letter))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::string::String;

    use super::*;

    fn short(name: &str) -> (String, bool) {
        let short = Short::new(name);
        let letters = if short.whole { short.letters } else { short.numbered(0) };
        (String::from_utf8_lossy(&letters).into_owned(), short.whole)
    }

    /// The table is written from the runs, and a card with another one would not find its own files on a computer.
    #[test]
    fn the_table_is_the_one_of_the_specification() {
        let bytes = Table::new().flat_map(u16::to_le_bytes);
        let (length, sum) =
            bytes.fold((0, 0u32), |(n, sum), byte| (n + 1, sum.rotate_right(1).wrapping_add(byte.into())));
        assert_eq!((length, sum), (Table::LENGTH, Table::SUM));
    }

    #[test]
    fn a_short_name_is_what_windows_makes() {
        assert_eq!(short("tv.ir"), ("TV      IR ".into(), true));
        assert_eq!(short("README"), ("README     ".into(), true));
        assert_eq!(short("Tv.ir"), ("TV~1    IR ".into(), false));
        assert_eq!(short("a long name.with.dots"), ("ALONGN~1DOT".into(), false));
        assert_eq!(short("portão.sub"), ("PORT_O~1SUB".into(), false));
        assert_eq!(short(".int"), ("INT~1      ".into(), false));
        assert_eq!(short("日本"), ("__~1       ".into(), false));
    }
}
