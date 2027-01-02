// SPDX-License-Identifier: GPL-3.0-only

use core::{
    fmt::{self, Write as _},
    slice::SliceIndex,
};
use oxiflipper_quick as quick;
use oxiflipper_stays::Stays;

/// This part of a text, or nothing when the text has no such part.
///
/// Brackets do the same and panic without one. The words of that panic bring 6 KB with them, for how each letter of all
/// alphabets is written, into every app that has them once. So what an app can reach takes its parts with this.
pub fn cut(text: &str, part: impl SliceIndex<str, Output = str>) -> &str {
    text.get(part).unwrap_or_default()
}

/// How many letters there are, which is how many bytes begin one. What `core` has for this is made for long texts, and brings
/// 300 bytes into every app.
pub(crate) fn count_letters(text: &str) -> usize {
    text.bytes().filter(|byte| byte & 0xc0 != 0x80).count()
}

/// The longest text a person can type, in characters.
pub const LONGEST: usize = 64;

/// Any name that can be typed, also one from elsewhere whose letters take four bytes each, and the words and numbers
/// that are put together for a screen.
pub type Line = Text<{ 4 * LONGEST }>;

/// What is only made of numbers, such as "12/64" and "#1A2B".
pub(crate) type Number = Text<24>;

/// A text that is made while the device runs, in at most this many bytes. What does not fit is left out.
#[derive(Stays)]
pub struct Text<const BYTES: usize>(Letters<[u8; BYTES]>);

/// The same, and behind a reference it may be of any size: `Letters<[u8]>`. What is done with a text is written for that, so
/// that it is there once, and not again for each size.
#[derive(Stays)]
struct Letters<B: ?Sized> {
    length: usize,
    bytes: B,
}

/// What was taken out of one is still behind its end, and nobody can read it.
impl<const BYTES: usize> PartialEq for Text<BYTES> {
    fn eq(&self, other: &Self) -> bool {
        self.any().is(other.any())
    }
}

impl<const BYTES: usize> Eq for Text<BYTES> {}

impl<const BYTES: usize> Clone for Text<BYTES> {
    #[inline(never)]
    fn clone(&self) -> Self {
        Self(Letters { ..self.0 })
    }
}

/// The name to give to a thing when somebody wants this one: the same, or with a number when it is taken. From two
/// equal names nobody can tell which thing OK acts on. `is_taken` has to know every thing that can be there beside it,
/// in every language, and [`is_same_name`] is what it compares with.
///
/// It always comes after the whole name, and never in the place of a number that is there: "Casa 13" may be another
/// house. Only what says the type of a file comes after it, so that it still does: "gate 2.sub". When it makes the name
/// longer than [`LONGEST`], the name loses its last letters. There is none when it does not fit in a [`Line`] as it is.
pub fn free_name(wanted: &str, is_taken: impl Fn(&str) -> bool) -> Option<Line> {
    let mut name = Line::default();
    if !wanted.chars().all(|letter| name.push(letter)) {
        return None;
    }
    if !is_taken(name.as_str()) {
        return Some(name);
    }
    // "433.92" has no type.
    let is_type = |end: &str| {
        (1..=4).contains(&end.len())
            && end.bytes().all(|byte| byte.is_ascii_alphanumeric())
            && end.bytes().any(|byte| byte.is_ascii_alphabetic())
    };
    let (stem, kind) = match wanted.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() && is_type(end) => (stem, cut(wanted, stem.len()..)),
        _ => (wanted, ""),
    };
    let longest = count_letters(wanted).max(LONGEST);
    (2u32..).find_map(|number| {
        let end = Text::<24>::from_format(format_args!(" {number}{kind}"));
        let ends = stem.char_indices().map(|(at, letter)| at + letter.len_utf8()).take(longest - end.count());
        let length = ends.take_while(|length| *length <= 4 * LONGEST - end.as_bytes().len()).last().unwrap_or(0);
        let name = Line::from_format(format_args!("{}{}", cut(stem, ..length).trim_ascii_end(), end.as_str()));
        (!is_taken(name.as_str())).then_some(name)
    })
}

/// Whether a person could take one for the other: "garage" is "Garage".
pub fn is_same_name(one: &str, other: &str) -> bool {
    one.chars().flat_map(char::to_lowercase).eq(other.chars().flat_map(char::to_lowercase))
}

impl<const BYTES: usize> Default for Text<BYTES> {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl<const BYTES: usize> Text<BYTES> {
    pub const EMPTY: Self = Self(Letters { length: 0, bytes: [0; BYTES] });

    /// For numbers and names together: `Line::from_format(format_args!("{at}/{of}"))`.
    pub fn from_format(text: fmt::Arguments<'_>) -> Self {
        let mut line = Self::default();
        // The only error is that it is full, and then it keeps the beginning.
        let _ = line.any_mut().write_fmt(text);
        line
    }

    /// As much of a text as there is room for.
    pub fn of(text: &str) -> Self {
        let mut line = Self::default();
        line.any_mut().push(text);
        line
    }

    /// All of a text, or none of it when there is no room. Half of the name of a file is another file.
    pub fn whole(text: &str) -> Option<Self> {
        let mut line = Self::default();
        line.any_mut().push(text).then_some(line)
    }

    /// These one after the other, as long as there is room.
    pub(crate) fn joined(parts: &[&str]) -> Self {
        let mut line = Self::default();
        let _ = parts.iter().all(|part| line.any_mut().push(part));
        line
    }

    /// As much of it as there is room for, and whether that was all.
    pub(crate) fn push_some(&mut self, text: &str) -> bool {
        self.any_mut().push(text)
    }

    /// Whether there was room for it.
    pub fn push(&mut self, character: char) -> bool {
        self.any_mut().push_one(character)
    }

    fn any(&self) -> &Letters<[u8]> {
        &self.0
    }

    fn any_mut(&mut self) -> &mut Letters<[u8]> {
        &mut self.0
    }

    /// All of a text, or none of it when there is no room.
    pub fn push_all(&mut self, text: &str) -> bool {
        self.put(text.as_bytes())
    }

    /// The same for some of its letters.
    pub(crate) fn put(&mut self, letters: &[u8]) -> bool {
        self.any_mut().put(letters)
    }

    /// So many of the last hexadecimal digits of a number.
    pub(crate) fn put_hex(&mut self, number: u32, digits: u8) -> bool {
        let any = self.any_mut();
        (0..digits).rev().all(|at| any.put(&[quick::digit(number, at.into()).to_ascii_uppercase()]))
    }

    pub(crate) fn put_decimal(&mut self, number: u32) -> bool {
        self.any_mut().put_decimal(number)
    }

    /// Which one of so many: "3/12".
    pub(crate) fn of_all(at: usize, all: usize) -> Self {
        let mut line = Self::default();
        let any = line.any_mut();
        let _ = any.put_decimal(at as u32) && any.put(b"/") && any.put_decimal(all as u32);
        line
    }

    /// As `push_all` with the digits of a number. What `core` has for this brings 2 KB into a file of code that has nothing else
    /// to put together.
    pub fn push_number(&mut self, number: u64) -> bool {
        let (mut digits, mut left, mut from) = ([0; 20], number, 20_usize);
        while from > 0 && (left > 0 || from == 20) {
            from -= 1;
            digits[from] = b'0' + (left % 10) as u8;
            left /= 10;
        }
        self.push_all(letters(&digits[from..]))
    }

    /// Puts a character before the one at this place, counted in characters. Says whether there was room for it.
    pub fn insert(&mut self, at: usize, character: char) -> bool {
        self.any_mut().insert(at, character)
    }

    /// Takes away the character at this place.
    pub fn remove(&mut self, at: usize) {
        self.any_mut().remove(at);
    }

    /// Empties it, and leaves nothing of it in the memory.
    pub fn wipe(&mut self) {
        *self = Self::EMPTY;
        // Nobody reads the bytes any more, and the compiler may not say that so there was no need to write them.
        core::hint::black_box(&mut self.0.bytes);
    }

    /// The character at this place, counted in characters.
    pub(crate) fn letter(&self, at: usize) -> Option<char> {
        self.any().letter(at)
    }

    /// In bytes.
    pub fn room(&self) -> usize {
        BYTES - self.0.length
    }

    pub fn count(&self) -> usize {
        count_letters(self.as_str())
    }

    pub fn as_str(&self) -> &str {
        self.any().as_str()
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        self.any().as_bytes()
    }

    /// Puts another character of one byte in the place of one. Used for digits.
    pub(crate) fn replace_ascii(&mut self, at: usize, with: u8) {
        self.any_mut().replace_ascii(at, with);
    }
}

impl Letters<[u8]> {
    fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    fn as_str(&self) -> &str {
        letters(self.as_bytes())
    }

    fn is(&self, other: &Self) -> bool {
        self.as_bytes() == other.as_bytes()
    }

    fn room(&self) -> usize {
        self.bytes.len() - self.length
    }

    /// As many characters as there is room for. Says whether that was all of them.
    fn push(&mut self, text: &str) -> bool {
        let fits = text.floor_char_boundary(self.room());
        self.put(&text.as_bytes()[..fits]);
        fits == text.len()
    }

    /// All of these, or none.
    fn put(&mut self, letters: &[u8]) -> bool {
        let end = self.length + letters.len();
        let Some(room) = self.bytes.get_mut(self.length..end) else { return false };
        room.copy_from_slice(letters);
        self.length = end;
        true
    }

    #[inline(never)]
    fn put_decimal(&mut self, number: u32) -> bool {
        let (mut digits, mut left, mut from) = ([0; 10], number, 10);
        loop {
            from -= 1;
            digits[from] = b'0' + (left % 10) as u8;
            left /= 10;
            if left == 0 || from == 0 {
                return self.put(&digits[from..]);
            }
        }
    }

    /// Names are put together letter by letter while they are drawn, so this does not go through the text of one.
    fn push_one(&mut self, character: char) -> bool {
        // Nearly all of them are one byte.
        if character.is_ascii() {
            let Some(byte) = self.bytes.get_mut(self.length) else { return false };
            (*byte, self.length) = (character as u8, self.length + 1);
            return true;
        }
        self.put(character.encode_utf8(&mut [0; 4]).as_bytes())
    }

    fn insert(&mut self, at: usize, character: char) -> bool {
        let (mut bytes, start) = ([0; 4], self.byte_of(at));
        let letter = character.encode_utf8(&mut bytes).as_bytes();
        if self.room() < letter.len() {
            return false;
        }
        self.bytes.copy_within(start..self.length, start + letter.len());
        self.bytes[start..start + letter.len()].copy_from_slice(letter);
        self.length += letter.len();
        true
    }

    fn remove(&mut self, at: usize) {
        let (start, end) = (self.byte_of(at), self.byte_of(at + 1));
        self.bytes.copy_within(end..self.length, start);
        self.length -= end - start;
    }

    /// Where the character at this place starts, or the end.
    fn byte_of(&self, at: usize) -> usize {
        let mut left = at + 1;
        let is_there = |byte: &u8| {
            left -= usize::from(byte & 0xc0 != 0x80);
            left == 0
        };
        self.as_bytes().iter().position(is_there).unwrap_or(self.length)
    }

    fn letter(&self, at: usize) -> Option<char> {
        quick::code(self.as_bytes(), self.byte_of(at)).and_then(|(code, _)| char::from_u32(code))
    }

    fn replace_ascii(&mut self, at: usize, with: u8) {
        if let Some(byte) = self.bytes[..self.length].get_mut(at).filter(|byte| byte.is_ascii() && with.is_ascii()) {
            *byte = with;
        }
    }
}

impl fmt::Write for Letters<[u8]> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.push(text) { Ok(()) } else { Err(fmt::Error) }
    }
}

/// Only whole characters go in, so this is always a text.
fn letters(bytes: &[u8]) -> &str {
    str::from_utf8(bytes).unwrap_or_default()
}

impl<const BYTES: usize> fmt::Debug for Text<BYTES> {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), to)
    }
}

impl<const BYTES: usize> fmt::Write for Text<BYTES> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.any_mut().write_str(text)
    }

    fn write_fmt(&mut self, text: fmt::Arguments<'_>) -> fmt::Result {
        self.any_mut().write_fmt(text)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::string::String;

    use super::*;

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        let free = |wanted: &str, taken: &[&str]| {
            let name = free_name(wanted, |name| taken.iter().any(|other| is_same_name(other, name)));
            name.map(|name| String::from(name.as_str()))
        };
        assert_eq!(free("Garagem", &["Portão"]).as_deref(), Some("Garagem"));
        assert_eq!(free("garagem", &["Garagem", "Garagem 2"]).as_deref(), Some("garagem 3"));
        assert_eq!(free("remote_201.sub", &["remote_201.sub"]).as_deref(), Some("remote_201 2.sub"));
        assert_eq!(free("Rádio 433.92", &["Rádio 433.92"]).as_deref(), Some("Rádio 433.92 2"));
        assert_eq!(free("Casa 12", &["Casa 12", "Casa 12 2"]).as_deref(), Some("Casa 12 3"));
        // The longest that can be typed is still one that can be changed later.
        let long = "ã".repeat(LONGEST);
        assert_eq!(free(&long, &[&long]).map(|name| name.chars().count()), Some(LONGEST));
        assert_eq!(free(&"🐬".repeat(LONGEST + 1), &[]), None);
    }
}
