// SPDX-License-Identifier: GPL-3.0-only

//! Texts. A script counts the letters of a text in units of 16 bits, and one from outside can be nothing but bytes. So
//! there are two kinds, and [`Letters`] says which one a text is.
//!
//! Where a unit is in a text with letters outside of ASCII takes going through it. The machine [remembers](Mark) the last
//! place that it found, so a loop over all of them does not begin from the start each time.

use core::cmp::Ordering;
use core::ops::Range;

use crate::code::{NOWHERE, Step, TEXT_HEAD, name_value};
use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::Shape;
use crate::number::{self, Digits};
use crate::state::Words;
use crate::value::{Kind, Tag, Value};
use crate::word::Word;

/// How the bytes of a text are letters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Letters {
    /// Each byte is one of ASCII.
    Ascii,
    /// UTF-8. Half of a letter that takes two units is three bytes, as if it was a letter.
    Wide,
    /// Each byte is a unit from 0 to 255.
    Raw,
}

impl Letters {
    /// What bytes are that nobody says anything about.
    pub fn of(bytes: &[u8]) -> Self {
        let mut found = Self::Ascii;
        let mut at = 0;
        while let Some(&first) = bytes.get(at) {
            let size = size_of(first);
            if size > 1 {
                let after = bytes.get(at + 1..at + size).unwrap_or_default();
                let is_letter = match first {
                    0xc2..=0xdf | 0xe1..=0xef | 0xf1..=0xf3 => true,
                    0xe0 => after.first() >= Some(&0xa0),
                    0xf0 => after.first() >= Some(&0x90),
                    0xf4 => after.first() < Some(&0x90),
                    _ => false,
                };
                if !is_letter || after.is_empty() || !after.iter().all(|byte| is_inside(*byte)) {
                    return Self::Raw;
                }
                found = Self::Wide;
            }
            at += size;
        }
        found
    }

    pub fn step(self) -> Step {
        match self {
            Self::Ascii => Step::Text,
            Self::Wide => Step::WideText,
            Self::Raw => Step::RawText,
        }
    }
}

/// The bytes of a letter in UTF-8, by its first one.
pub(crate) fn size_of(first: u8) -> usize {
    match first {
        0xf0.. => 4,
        0xe0.. => 3,
        0x80.. => 2,
        _ => 1,
    }
}

/// Whether a byte is one of a letter behind its first.
pub(crate) fn is_inside(byte: u8) -> bool {
    byte & 0xc0 == 0x80
}

/// The letter that starts at a place, and nothing at the end.
pub(crate) fn letter_at(bytes: &[u8], at: usize) -> u32 {
    let first = bytes.get(at).copied().unwrap_or(0);
    let size = size_of(first);
    let after = bytes.get(at + 1..at + size).unwrap_or_default();
    let head = if size == 1 { first } else { first & (0x7f >> size) };
    after.iter().fold(head as u32, |letter, byte| letter << 6 | (byte & 0x3f) as u32)
}

/// The two units of a letter that takes two, and else the one and nothing.
pub(crate) fn halves(letter: u32) -> (u16, Option<u16>) {
    match letter.checked_sub(0x1_0000) {
        Some(rest) => (0xd800 + (rest >> 10) as u16, Some(0xdc00 + (rest & 0x3ff) as u16)),
        None => (letter as u16, None),
    }
}

/// A unit as a letter: its bytes, and how many there are.
pub(crate) fn bytes_of(unit: u16) -> ([u8; 3], usize) {
    let [low, middle, high] = [unit as u8 & 0x3f, (unit >> 6) as u8 & 0x3f, (unit >> 12) as u8];
    match unit {
        0..0x80 => ([low | (unit as u8 & 0x40), 0, 0], 1),
        0x80..0x800 => ([0xc0 | (unit >> 6) as u8, 0x80 | low, 0], 2),
        _ => ([0xe0 | high, 0x80 | middle, 0x80 | low], 3),
    }
}

/// Whether these are the two halves of one letter, which are one letter from here on.
fn is_split(before: &[u8], after: &[u8]) -> bool {
    matches!(before, [.., 0xed, 0xa0..0xb0, _]) && matches!(after, [0xed, 0xb0..=0xff, _, ..])
}

/// Whether a letter is a space or ends a line.
fn is_space(letter: u32) -> bool {
    matches!(
        letter,
        9..=13 | 32 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff
    )
}

/// The last place that was found in a text with letters outside of ASCII: a letter starts at this byte, with this unit.
#[derive(Clone, Copy)]
pub(crate) struct Mark {
    text: Value,
    byte: usize,
    unit: usize,
    /// The units of the whole text, or 0 when nobody asked yet.
    length: usize,
}

impl Mark {
    pub const NONE: Self = Self { text: Value::EMPTY, byte: 0, unit: 0, length: 0 };

    pub fn carry(&mut self, words: &mut Words) {
        words.value(&mut self.text);
        words.size(&mut self.byte);
        words.size(&mut self.unit);
        words.size(&mut self.length);
    }
}

/// Where the bytes of a text are.
enum Place {
    Fixed(&'static [u8]),
    Memory(Range<usize>),
}

/// Every byte, for the texts that are only one.
static BYTES: [u8; 256] = {
    let mut bytes = [0; 256];
    let mut index = 0;
    while index < 256 {
        bytes[index] = index as u8;
        index += 1;
    }
    bytes
};

/// How many bytes of two texts are compared in the time of one [`add_work`](crate::memory::Memory::add_work).
pub(crate) const COMPARED: usize = 8;
/// The bytes of two texts that are compared in one piece, and how many are so few that they are never cut.
const TEXT_PIECE: usize = 1024;
const SHORT: usize = 64;
/// The bytes that are looked at one by one in a piece, and the letters that are.
const SOUGHT: usize = 256;
const COUNTED: usize = 64;
/// A text that is read as a number has at most so many letters behind its zeros.
const LONGEST_NUMBER: usize = 1024;
/// How deep [`Machine::show`] looks into lists, and how many elements it shows: a list can have itself in it twice.
const MOST_DEEP: usize = 16;
const MOST_SHOWN: usize = 4096;
/// A function as a text. Its code is not kept as it was written.
const BEFORE_NAME: &[u8] = b"function ";
const BEHIND_NAME: &[u8] = b"() { [code] }";
/// An object as a text, up to what it is.
pub(crate) const OBJECT: &[u8] = b"[object ";
const SYMBOL: &[u8] = b"Symbol(";
/// Where the name of a function is in its [`Step::Body`].
const FUNCTION_NAME: usize = 5;

fn show_object(kind: Word, write: &mut dyn FnMut(&[u8])) {
    write(OBJECT);
    write(kind.text().as_bytes());
    write(b"]");
}

impl Machine<'_> {
    fn text_place(&self, value: Value) -> Option<Place> {
        match value.tag() {
            Tag::Known(word) => Some(Place::Fixed(word.text().as_bytes())),
            Tag::Byte(byte) => Some(Place::Fixed(core::slice::from_ref(&BYTES[byte as usize]))),
            Tag::Text(spot) => {
                let at = self.memory.unit_start(spot.unit) + spot.at as usize;
                let &[a, b] = self.memory.at(at + 3..at + TEXT_HEAD) else { return None };
                let start = at + TEXT_HEAD;
                Some(Place::Memory(start..start + u16::from_le_bytes([a, b]) as usize))
            }
            Tag::Block(block) if self.memory.shape(block) == Shape::Text => {
                Some(Place::Memory(self.memory.span(block)))
            }
            _ => None,
        }
    }

    /// The bytes of a text. How long it is says nothing about the time that this takes.
    pub fn text(&self, value: Value) -> Option<&[u8]> {
        match self.text_place(value)? {
            Place::Fixed(text) => Some(text),
            Place::Memory(span) => Some(self.memory.at(span)),
        }
    }

    /// The bytes of a text that is no part of the memory.
    pub fn fixed_text(&self, value: Value) -> Option<&'static [u8]> {
        if let Some(Place::Fixed(text)) = self.text_place(value) { Some(text) } else { None }
    }

    pub fn letters(&self, value: Value) -> Letters {
        match value.tag() {
            Tag::Byte(0x80..) => Letters::Raw,
            Tag::Block(block) => self.memory.letters(block),
            Tag::Text(spot) => {
                let at = self.memory.unit_start(spot.unit) + spot.at as usize;
                match self.memory.at(at..at + 1).first().map(|step| Step::from_byte(*step)) {
                    Some(Step::WideText) => Letters::Wide,
                    Some(Step::RawText) => Letters::Raw,
                    _ => Letters::Ascii,
                }
            }
            _ => Letters::Ascii,
        }
    }

    /// The bytes of a text, which are fewer than its letters or more.
    pub fn text_size(&self, value: Value) -> usize {
        self.text(value).map_or(0, <[u8]>::len)
    }

    /// Where the bytes of a text in the memory are.
    pub fn text_span(&self, value: Value) -> Range<usize> {
        match self.text_place(value) {
            Some(Place::Memory(span)) => span,
            _ => 0..0,
        }
    }

    /// Copies a part of a text to a place in the memory.
    pub fn put_text(&mut self, value: Value, part: Range<usize>, to: usize) -> Result<(), Raised> {
        match self.text_place(value) {
            Some(Place::Fixed(text)) => self.memory.write(to, text.get(part).unwrap_or_default()),
            Some(Place::Memory(span)) => self.memory.copy(span.start + part.start..span.start + part.end, to)?,
            None => {}
        }
        Ok(())
    }

    /// Bytes from the engine or from outside. They are letters if they can be.
    pub fn new_text(&mut self, text: &[u8]) -> Result<Value, Raised> {
        match text {
            [] => Ok(Value::known(Word::Empty)),
            [byte] => Ok(Value::byte(*byte)),
            _ => {
                let block = self.new_letters(Letters::of(text), text.len())?;
                self.memory.write_block(block, text);
                Ok(Value::block(block))
            }
        }
    }

    /// Room for a text of two bytes or more.
    pub fn new_letters(&mut self, letters: Letters, bytes: usize) -> Result<u16, Raised> {
        let block = self.memory.allocate(Shape::Text, bytes)?;
        self.memory.set_letters(block, letters);
        Ok(block)
    }

    // Units.

    /// How many units a text has.
    pub fn text_length(&self, value: Value) -> Result<usize, Raised> {
        self.unit_of(value, self.text_size(value))
    }

    /// Where a unit is, which byte, and whether it is the second one of the letter there.
    pub fn unit_place(&self, value: Value, unit: usize) -> Result<(usize, bool), Raised> {
        if self.letters(value) != Letters::Wide {
            return Ok((unit.min(self.text_size(value)), false));
        }
        let found = self.find_in(value, unit, true)?;
        Ok((found >> 1, found & 1 == 1))
    }

    /// Which unit a byte is, at the start of a letter.
    fn unit_of(&self, value: Value, byte: usize) -> Result<usize, Raised> {
        if self.letters(value) == Letters::Wide { self.find_in(value, byte, false) } else { Ok(byte) }
    }

    /// Goes to a unit or to a byte of a text from the place that was found last, or from the start if that is nearer. It
    /// gives the unit of a byte, and for a unit twice the byte, and one more for the second one of a letter.
    fn find_in(&self, value: Value, wanted: usize, is_unit: bool) -> Result<usize, Raised> {
        let task = &self.memory.task;
        let found = task.once(|| {
            let bytes = self.text(value).unwrap_or_default();
            let mut mark = self.mark.get();
            if mark.text != value {
                mark = Mark { text: value, ..Mark::NONE };
            }
            let is_all = !is_unit && wanted == bytes.len();
            if is_all && mark.length > 0 {
                return Ok(Value::int(mark.length as i32));
            }
            loop {
                for _ in 0..COUNTED {
                    let here = if is_unit { mark.unit } else { mark.byte };
                    if here > wanted && here > 2 * wanted {
                        (mark.byte, mark.unit) = (0, 0);
                    } else if here > wanted {
                        mark.byte -= 1;
                        while mark.byte > 0 && bytes.get(mark.byte).is_some_and(|byte| is_inside(*byte)) {
                            mark.byte -= 1;
                        }
                        mark.unit -= 1 + (bytes.get(mark.byte) >= Some(&0xf0)) as usize;
                    } else {
                        let first = bytes.get(mark.byte).copied();
                        let units = 1 + (first >= Some(0xf0)) as usize;
                        if first.is_none() || here == wanted || is_unit && here + units > wanted {
                            mark.length = if is_all { mark.unit } else { mark.length };
                            self.mark.set(mark);
                            let half = here != wanted && first.is_some();
                            return Ok(Value::int(
                                if is_unit { mark.byte << 1 | half as usize } else { mark.unit } as i32
                            ));
                        }
                        mark.byte += first.map_or(0, size_of);
                        mark.unit += units;
                    }
                }
                self.mark.set(mark);
                self.memory.add_work(COUNTED / 2);
                task.go_to(mark.byte + 1)?;
            }
        })?;
        Ok(found.as_int().unwrap_or(0) as usize)
    }

    /// The unit at a place of a text, if there is one.
    pub fn unit_at(&self, value: Value, index: usize) -> Result<Option<u16>, Raised> {
        let (byte, is_second) = self.unit_place(value, index)?;
        let bytes = self.text(value).unwrap_or_default();
        Ok(match (bytes.get(byte), self.letters(value)) {
            (None, _) => None,
            (Some(byte), Letters::Ascii | Letters::Raw) => Some(*byte as u16),
            _ => match halves(letter_at(bytes, byte)) {
                (_, second) if is_second => second,
                (first, _) => Some(first),
            },
        })
    }

    /// The same as a text.
    pub fn letter(&mut self, value: Value, index: usize) -> Result<Value, Raised> {
        match self.unit_at(value, index)? {
            None => Ok(Value::UNDEFINED),
            Some(unit) if unit < 0x80 || self.letters(value) == Letters::Raw => Ok(Value::byte(unit as u8)),
            Some(unit) => {
                let (bytes, size) = bytes_of(unit);
                self.new_text(bytes.get(..size).unwrap_or_default())
            }
        }
    }

    /// A part of a text, in units.
    pub fn cut(&mut self, value: Value, part: Range<usize>) -> Result<Value, Raised> {
        if part.is_empty() {
            return Ok(Value::known(Word::Empty));
        }
        if part.len() == 1 {
            return self.letter(value, part.start);
        }
        let (mut start, is_second) = self.unit_place(value, part.start)?;
        let (end, is_first) = self.unit_place(value, part.end)?;
        let bytes = self.text(value).unwrap_or_default();
        if start == 0 && !is_second && end == bytes.len() {
            return Ok(value);
        }
        // A letter that is cut in two leaves a half on both sides.
        let half = |is_cut: bool, at: usize, is_last: bool| {
            let (first, second) = halves(letter_at(bytes, at));
            if is_cut { bytes_of(if is_last { second.unwrap_or(0) } else { first }) } else { ([0; 3], 0) }
        };
        let (before, after) = (half(is_second, start, true), half(is_first, end, false));
        start += if is_second { 4 } else { 0 };
        let size = before.1 + end - start + after.1;
        let letters = match self.letters(value) {
            Letters::Wide if size == part.len() => Letters::Ascii,
            letters => letters,
        };
        let block = self.new_letters(letters, size)?;
        let to = self.memory.span(block).start;
        self.memory.write(to, before.0.get(..before.1).unwrap_or_default());
        self.put_text(value, start..end, to + before.1)?;
        self.memory.write(to + before.1 + end - start, after.0.get(..after.1).unwrap_or_default());
        Ok(Value::block(block))
    }

    /// A copy of a text of two bytes or more, with its letters changed.
    pub fn change_case(&mut self, value: Value, is_upper: bool) -> Result<Value, Raised> {
        let size = self.text_size(value);
        let block = self.new_letters(self.letters(value), size)?;
        while let Some(piece) = self.memory.task.piece(size, TEXT_PIECE)? {
            match self.text_place(value) {
                Some(Place::Memory(span)) => {
                    let to = self.memory.span(block).start + piece.start;
                    self.memory.copy_piece(span.start + piece.start..span.start + piece.end, to);
                }
                Some(Place::Fixed(text)) => self.memory.write_block(block, text),
                None => {}
            }
            self.memory.add_work(piece.len() / COMPARED);
            let bytes = self.memory.bytes_mut(block).get_mut(piece).unwrap_or_default();
            if is_upper { bytes.make_ascii_uppercase() } else { bytes.make_ascii_lowercase() }
        }
        Ok(Value::block(block))
    }

    /// Joins so many texts of the stack, from a place on. Letters go into a text of bytes with all of theirs.
    pub fn join(&mut self, first: usize, count: usize) -> Result<Value, Raised> {
        self.memory.add_work(4 * count);
        let mut letters = Letters::Ascii;
        let (mut size, mut filled) = (0, 0);
        let mut last = Value::known(Word::Empty);
        for index in first..first + count {
            let value = self.memory.stack(index);
            let own = self.text_size(value);
            if own == 0 {
                continue;
            }
            letters = match (letters, self.letters(value)) {
                (Letters::Raw, _) | (_, Letters::Raw) => Letters::Raw,
                (Letters::Ascii, own) => own,
                (letters, _) => letters,
            };
            size += own - self.overlap(last, value);
            filled += 1;
            last = value;
        }
        if filled <= 1 {
            return Ok(last);
        }
        let block = self.new_letters(letters, size)?;
        if self.memory.task.finished().is_some() {
            return Ok(Value::block(block));
        }
        let mut to = self.memory.span(block).start;
        let mut last = Value::known(Word::Empty);
        for index in first..first + count {
            let value = self.memory.stack(index);
            let own = self.text_size(value);
            if own == 0 {
                continue;
            }
            let overlap = self.overlap(last, value);
            // Those before the one that this turn goes on with are there.
            if index - first >= self.memory.task.at() {
                self.memory.task.go_to(index - first)?;
                if overlap > 0 {
                    self.join_halves(last, value, to - 3);
                }
                let skipped = if overlap > 0 { 3 } else { 0 };
                self.copy_inside(value, skipped, to - overlap + skipped)?;
            }
            to += own - overlap;
            last = value;
        }
        self.memory.task.finish(Value::EMPTY);
        Ok(Value::block(block))
    }

    /// How many bytes two texts have less together, because the end of one and the start of the other are one letter.
    fn overlap(&self, before: Value, after: Value) -> usize {
        let is_wide = self.letters(before) == Letters::Wide && self.letters(after) == Letters::Wide;
        let [before, after] = [before, after].map(|text| self.text(text).unwrap_or_default());
        if is_wide && is_split(before, after) { 2 } else { 0 }
    }

    /// Writes the letter that two halves are.
    fn join_halves(&mut self, before: Value, after: Value, to: usize) {
        let [before, after] = [before, after].map(|text| self.text(text).unwrap_or_default());
        let first = letter_at(before, before.len().saturating_sub(3));
        let letter = 0x1_0000 + ((first & 0x3ff) << 10) + (letter_at(after, 0) & 0x3ff);
        let part = |down: u32| 0x80 | (letter >> down) as u8 & 0x3f;
        self.memory.write(to, &[0xf0 | (letter >> 18) as u8, part(12), part(6), part(0)]);
    }

    /// Copies a text from one of its bytes on, within a task that is at one place for as long as this takes.
    fn copy_inside(&mut self, value: Value, from: usize, to: usize) -> Result<(), Raised> {
        let span = match self.text_place(value) {
            Some(Place::Fixed(text)) => {
                self.memory.write(to, text);
                return Ok(());
            }
            Some(Place::Memory(span)) => span.start + from..span.end,
            None => return Ok(()),
        };
        while let Some(piece) = self.memory.task.inner_piece(span.len(), TEXT_PIECE)? {
            self.memory.add_work(1);
            self.memory.copy_piece(span.start + piece.start..span.start + piece.end, to + piece.start);
        }
        Ok(())
    }

    /// A text as letters, whatever it was: a byte from 128 on is the letter with that number.
    pub fn as_letters(&mut self, value: Value) -> Result<Value, Raised> {
        if self.letters(value) != Letters::Raw {
            return Ok(value);
        }
        let size = self.text_size(value);
        let task = &self.memory.task;
        let high = task.once(|| {
            let bytes = self.text(value).unwrap_or_default();
            let mut count = task.started().as_int().unwrap_or(0);
            let mut at = task.at();
            while let Some(piece) = bytes.get(at..size.min(at + SOUGHT)).filter(|piece| !piece.is_empty()) {
                self.memory.add_work(piece.len() / COMPARED);
                count += piece.iter().filter(|byte| **byte >= 0x80).count() as i32;
                at += piece.len();
                task.start(Value::int(count));
                task.go_to(at)?;
            }
            Ok(Value::int(count))
        })?;
        let high = high.as_int().unwrap_or(0) as usize;
        if high == 0 {
            return Ok(value);
        }
        let block = self.new_letters(Letters::Wide, size + high)?;
        if self.memory.task.finished().is_some() {
            return Ok(Value::block(block));
        }
        let start = self.memory.span(block).start;
        let mut at = self.memory.task.at();
        let mut to = self.memory.task.started().as_int().unwrap_or(0) as usize;
        while at < size {
            let mut piece = [0; COUNTED];
            let bytes = self.text(value).unwrap_or_default();
            piece.iter_mut().zip(bytes.iter().skip(at)).for_each(|(place, byte)| *place = *byte);
            for unit in piece.into_iter().take(size - at) {
                let (bytes, count) = bytes_of(unit as u16);
                self.memory.write(start + to, bytes.get(..count).unwrap_or_default());
                to += count;
            }
            self.memory.add_work(COUNTED / 2);
            at += COUNTED;
            self.memory.task.start(Value::int(to as i32));
            self.memory.task.go_to(at)?;
        }
        self.memory.task.finish(Value::EMPTY);
        Ok(Value::block(block))
    }

    /// Two texts whose bytes say whether they are the same: not one of letters, and one of bytes that are none.
    fn alike(&mut self, one: Value, other: Value) -> Result<(Value, Value), Raised> {
        match (self.letters(one), self.letters(other)) {
            (Letters::Raw, Letters::Wide) => Ok((self.as_letters(one)?, other)),
            (Letters::Wide, Letters::Raw) => Ok((one, self.as_letters(other)?)),
            _ => Ok((one, other)),
        }
    }

    pub fn is_same_text(&mut self, left: Value, right: Value) -> Result<bool, Raised> {
        let (left, right) = self.alike(left, right)?;
        Ok(self.text_size(left) == self.text_size(right) && self.compare_alike(left, right)? == Ordering::Equal)
    }

    /// Which of two texts comes first.
    pub fn compare_texts(&mut self, left: Value, right: Value) -> Result<Ordering, Raised> {
        let (left, right) = self.alike(left, right)?;
        self.compare_alike(left, right)
    }

    fn compare_alike(&self, left: Value, right: Value) -> Result<Ordering, Raised> {
        let task = &self.memory.task;
        let is_wide = self.letters(left) == Letters::Wide && self.letters(right) == Letters::Wide;
        let order = task.once(|| {
            let (left, right) = (self.text(left).unwrap_or_default(), self.text(right).unwrap_or_default());
            let mut at = task.at();
            loop {
                task.go_to(at)?;
                let both = left.iter().zip(right).skip(at).take(TEXT_PIECE);
                let same = both.take_while(|(one, other)| one == other).count();
                self.memory.add_work(1 + same / COMPARED);
                at += same;
                if same < TEXT_PIECE {
                    break;
                }
            }
            if at == left.len().min(right.len()) {
                return Ok(Value::int(left.len().cmp(&right.len()) as i32));
            }
            while is_wide && at > 0 && left.get(at).is_some_and(|byte| is_inside(*byte)) {
                at -= 1;
            }
            // By their units: the halves of the largest letters come before some of the others.
            let [left, right] = [left, right].map(|text| match is_wide {
                true => halves(letter_at(text, at)),
                false => (text.get(at).copied().unwrap_or(0) as u16, None),
            });
            Ok(Value::int(left.cmp(&right) as i32))
        })?;
        Ok(order.as_int().unwrap_or(0).cmp(&0))
    }

    /// Whether two texts that are equally long are the same, within a task that is at one place for as long as this takes.
    pub fn is_equal(&self, one: &[u8], other: &[u8]) -> Result<bool, Raised> {
        if one.len() <= SHORT {
            self.memory.add_work(1 + one.len() / COMPARED);
            return Ok(one == other);
        }
        while let Some(piece) = self.memory.task.inner_piece(one.len(), TEXT_PIECE)? {
            self.memory.add_work(1 + piece.len() / COMPARED);
            if one.get(piece.clone()) != other.get(piece) {
                self.memory.task.end_inner();
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Where a text is in another one, from a unit on.
    pub fn index_of(&mut self, text: Value, wanted: Value, from: usize) -> Result<Value, Raised> {
        let (text, wanted) = self.alike(text, wanted)?;
        let (from, _) = self.unit_place(text, from)?;
        let task = &self.memory.task;
        let found = task.once(|| {
            let (text, wanted) = (self.text(text).unwrap_or_default(), self.text(wanted).unwrap_or_default());
            let Some(first) = wanted.first() else { return Ok(Value::int(from as i32)) };
            // Behind the last place where it has room.
            let end = (text.len() + 1).saturating_sub(wanted.len());
            let mut at = from.max(task.at());
            while at < end {
                task.go_to(at)?;
                let piece = text.get(at..end.min(at + SOUGHT)).unwrap_or_default();
                let found = piece.iter().position(|byte| byte == first);
                let skipped = found.unwrap_or(piece.len());
                self.memory.add_work(1 + skipped / COMPARED);
                at += skipped;
                if found.is_some() {
                    task.go_to(at)?;
                    if self.is_equal(wanted, text.get(at..at + wanted.len()).unwrap_or_default())? {
                        return Ok(Value::int(at as i32));
                    }
                    at += 1;
                }
            }
            Ok(Value::int(-1))
        })?;
        match found.as_int().map(usize::try_from) {
            Some(Ok(byte)) => Ok(Value::int(self.unit_of(text, byte)? as i32)),
            _ => Ok(found),
        }
    }

    // Numbers.

    /// Where the first byte of a text is, from a place on, that is no space, or no zero.
    fn skip(&self, value: Value, from: usize, zeros: bool) -> Result<usize, Raised> {
        let task = &self.memory.task;
        let is_wide = self.letters(value) == Letters::Wide;
        let found = task.once(|| {
            let text = self.text(value).unwrap_or_default();
            let mut at = from.max(task.at());
            loop {
                for _ in 0..COUNTED {
                    let byte = text.get(at).copied();
                    let letter = if is_wide { letter_at(text, at) } else { byte.unwrap_or(0) as u32 };
                    let is_skipped = if zeros { letter == b'0' as u32 } else { is_space(letter) };
                    if byte.is_none() || !is_skipped {
                        return Ok(Value::int(at as i32));
                    }
                    at += if is_wide { byte.map_or(1, size_of) } else { 1 };
                }
                self.memory.add_work(COUNTED / 2);
                task.go_to(at)?;
            }
        })?;
        Ok(found.as_int().unwrap_or(0) as usize)
    }

    /// Where the spaces at the end of a text start, which has something else at a place.
    fn skip_back(&self, value: Value, first: usize) -> Result<usize, Raised> {
        let task = &self.memory.task;
        let is_wide = self.letters(value) == Letters::Wide;
        let found = task.once(|| {
            let text = self.text(value).unwrap_or_default();
            let mut end = if task.at() > 0 { task.at() } else { text.len() };
            loop {
                for _ in 0..COUNTED {
                    let mut at = end.saturating_sub(1);
                    while is_wide && at > first && text.get(at).is_some_and(|byte| is_inside(*byte)) {
                        at -= 1;
                    }
                    let letter = if is_wide { letter_at(text, at) } else { text.get(at).copied().unwrap_or(0) as u32 };
                    if at <= first || !is_space(letter) {
                        return Ok(Value::int(end as i32));
                    }
                    end = at;
                }
                self.memory.add_work(COUNTED / 2);
                task.go_to(end)?;
            }
        })?;
        Ok(found.as_int().unwrap_or(0) as usize)
    }

    /// The part of a text that is read as a number. It is an error when there are more digits than one can have.
    fn number_text(&self, value: Value, part: Range<usize>, is_digit: impl Fn(u8) -> bool) -> Result<&[u8], Raised> {
        self.memory.add_work(Digits::WORK);
        let text = self.text(value).and_then(|text| text.get(part)).unwrap_or_default();
        match text.get(..LONGEST_NUMBER) {
            Some(start) if text.len() > LONGEST_NUMBER && start.iter().all(|byte| is_digit(*byte)) => {
                Err(self.memory.raise(Fault::TooLarge))
            }
            Some(start) if text.len() > LONGEST_NUMBER => Ok(start),
            _ => Ok(text),
        }
    }

    /// The number that a plain value is.
    pub fn to_number(&self, value: Value) -> Result<f64, Raised> {
        match (self.number(value), value.tag()) {
            (Some(number), _) => Ok(number),
            (_, Tag::Constant(Word::Undefined) | Tag::Empty) => Ok(f64::NAN),
            (_, Tag::Constant(word)) => Ok(if word == Word::True { 1.0 } else { 0.0 }),
            _ if self.kind(value) == Kind::Symbol => Err(self.memory.raise(Fault::NotPlain)),
            _ => self.number_in(value),
        }
    }

    /// The number that a whole text is.
    fn number_in(&self, value: Value) -> Result<f64, Raised> {
        let start = self.skip(value, 0, false)?;
        let end = self.skip_back(value, start)?;
        let is_digit = |byte: u8| byte.is_ascii_hexdigit() || matches!(byte, b'.' | b'+' | b'-' | b'x' | b'X');
        let text = self.number_text(value, start..end, is_digit)?;
        Ok(if text.len() < end - start { f64::NAN } else { number::of_text(text) })
    }

    /// The number that a text starts with, as `parseFloat` finds it.
    pub fn float_in(&self, value: Value) -> Result<f64, Raised> {
        let start = self.skip(value, 0, false)?;
        let is_digit = |byte: u8| byte.is_ascii_digit() || matches!(byte, b'.' | b'+' | b'-');
        self.number_text(value, start..self.text_size(value), is_digit).map(number::float)
    }

    /// The whole number that a text starts with, as `parseInt` finds it.
    pub fn whole_in(&self, value: Value, base: u32) -> Result<f64, Raised> {
        let start = self.skip(value, 0, false)?;
        let text = self.text(value).and_then(|text| text.get(start..)).unwrap_or_default();
        let is_negative = text.first() == Some(&b'-');
        let (base, head) = number::int_head(text, base);
        let start = start + head;
        // Zeros say nothing, and a text can have thousands of them.
        let after = self.skip(value, start, true)?;
        self.memory.add_work(Digits::WORK);
        let text = self.text(value).and_then(|text| text.get(after..)).unwrap_or_default();
        // With one more digit than this it is infinite in every base.
        let (number, used) = number::based(text.get(..=LONGEST_NUMBER).unwrap_or(text), base);
        Ok(match used + after - start {
            0 => f64::NAN,
            _ if is_negative => -number,
            _ => number,
        })
    }

    // Any value as a text.

    /// A value as a text. An object says how it is shown itself, which is asked before this: see
    /// [`Machine::converts`]. Without that it is what every object of its kind has.
    pub fn text_from(&mut self, value: Value) -> Result<Value, Raised> {
        if let Some(number) = self.number(value) {
            if value.as_int().is_none() && number != 0.0 {
                // It has two letters or more, so it is a task.
                if let Some(text) = self.memory.task.finished() {
                    return Ok(text);
                }
                self.memory.add_work(Digits::WORK);
            }
            return self.new_text(Digits::of(number).text());
        }
        match (value.tag(), self.kind(value)) {
            (Tag::Constant(word), _) => Ok(Value::known(word)),
            (_, Kind::Text) => Ok(value),
            (_, Kind::Function | Kind::Foreign) => {
                let name = self.name_of(value)?;
                self.wrapped(BEFORE_NAME, name, BEHIND_NAME)
            }
            _ => Err(self.memory.raise(Fault::NotPlain)),
        }
    }

    /// A text between two others. What is no text is an empty one.
    pub fn wrapped(&mut self, before: &[u8], text: Value, after: &[u8]) -> Result<Value, Raised> {
        let size = self.text_size(text);
        let block = self.new_letters(self.letters(text), before.len() + size + after.len())?;
        let to = self.memory.span(block).start;
        self.memory.write(to, before);
        self.put_text(text, 0..size, to + before.len())?;
        self.memory.write(to + before.len() + size, after);
        Ok(Value::block(block))
    }

    /// What a script gave a symbol for a name, or `undefined`.
    pub fn description(&mut self, symbol: Value) -> Result<Value, Raised> {
        match symbol.tag() {
            Tag::Symbol(word) => self.wrapped(b"Symbol.", Value::known(word), b""),
            _ => Ok(self.block_of(symbol, Shape::Symbol).map_or(Value::UNDEFINED, |block| self.memory.get(block, 0))),
        }
    }

    pub fn symbol_text(&mut self, symbol: Value) -> Result<Value, Raised> {
        let description = self.description(symbol)?;
        self.wrapped(SYMBOL, description, b")")
    }

    /// The name of a function, as a value.
    pub fn name_of(&mut self, function: Value) -> Result<Value, Raised> {
        self.function_name(function).or_else(|name| self.new_text(name.as_bytes()))
    }

    /// The name of a function: a value of the script, or what the host calls it.
    fn function_name(&self, function: Value) -> Result<Value, &'static str> {
        let code = match function.tag() {
            Tag::Native(word) => return Ok(Value::known(word)),
            Tag::Host(class, item) => {
                let member = self.classes.get(class).and_then(|class| class.members.get(item as usize));
                return Err(member.map_or("", |member| member.0));
            }
            Tag::Block(block) => match self.bound(function) {
                Some(_) => return Ok(self.element(self.memory.get(block, 1), 0)),
                None => self.memory.get(block, 0),
            },
            _ => function,
        };
        let name = code.as_spot().and_then(|spot| {
            let body = self.memory.unit_start(spot.unit) + spot.at as usize;
            let name = self.memory.at(body + FUNCTION_NAME..body + FUNCTION_NAME + 2).try_into().ok()?;
            let name = Some(u16::from_le_bytes(name)).filter(|name| *name != NOWHERE)?;
            Some(name_value(name, spot.unit))
        });
        Ok(name.unwrap_or(Value::known(Word::Empty)))
    }

    /// Gives the text of a value to the host in pieces, without asking the script: an object shows what every one has.
    pub fn show(&self, value: Value, write: &mut dyn FnMut(&[u8])) -> Result<(), Raised> {
        // The lists around the element that is next, and which one that is. A list that has itself for an element, and what
        // is deeper than this, is not shown inside.
        let mut around = [(0, 0); MOST_DEEP];
        let mut depth = 0;
        let mut left = MOST_SHOWN;
        let mut next = Some(value);
        loop {
            if let Some(value) = next.take().filter(|value| depth == 0 || !value.is_nothing()) {
                match self.block_of(value, Shape::Array) {
                    Some(list) => {
                        let is_new = !around.iter().take(depth).any(|outer| outer.0 == list);
                        if let Some(place) = around.get_mut(depth).filter(|_| is_new) {
                            *place = (list, 0);
                            depth += 1;
                        }
                    }
                    None => self.show_one(value, write)?,
                }
            }
            let Some((list, index)) = depth.checked_sub(1).and_then(|last| around.get_mut(last)) else { return Ok(()) };
            if *index >= self.array_length(Value::block(*list)).unwrap_or(0) {
                depth -= 1;
                continue;
            }
            left -= 1;
            if left == 0 {
                write(b"...");
                return Ok(());
            }
            if *index > 0 {
                write(b",");
            }
            next = Some(self.element_at(*list, *index));
            *index += 1;
        }
    }

    fn show_one(&self, value: Value, write: &mut dyn FnMut(&[u8])) -> Result<(), Raised> {
        if let Some(number) = self.number(value) {
            write(Digits::of(number).text());
        } else if let Some(text) = self.text(value) {
            self.show_text(value, text, write);
        } else {
            match (value.tag(), self.kind(value)) {
                (Tag::Constant(word), _) => write(word.text().as_bytes()),
                (_, Kind::Function | Kind::Foreign) => {
                    write(BEFORE_NAME);
                    match self.function_name(value) {
                        Ok(name) => self.show_text(name, self.text(name).unwrap_or_default(), write),
                        Err(name) => write(name.as_bytes()),
                    }
                    write(BEHIND_NAME);
                }
                (_, Kind::Buffer) => show_object(Word::ArrayBuffer, write),
                (_, Kind::Symbol) => {
                    write(SYMBOL);
                    match value.tag() {
                        Tag::Symbol(word) => {
                            write(b"Symbol.");
                            write(word.text().as_bytes());
                        }
                        _ => {
                            let name = value.as_block().map_or(value, |symbol| self.memory.get(symbol, 0));
                            self.show_text(name, self.text(name).unwrap_or_default(), write);
                        }
                    }
                    write(b")");
                }
                (_, Kind::View) => {
                    for index in 0..MOST_SHOWN {
                        let Some(number) = self.view_element(value, index) else { break };
                        write(if index > 0 { b"," } else { b"" });
                        write(Digits::whole(number).text());
                    }
                }
                _ => match self.error_parts(value)? {
                    Some((name, message)) => {
                        self.show_part(name, write);
                        let is_both = [name, message].into_iter().all(|part| part != Value::known(Word::Empty));
                        write(if is_both { b": " } else { b"" });
                        self.show_part(message, write);
                    }
                    None => show_object(Word::Object, write),
                },
            }
        }
        Ok(())
    }

    /// The name or the message of an error, which nearly always is a text.
    fn show_part(&self, value: Value, write: &mut dyn FnMut(&[u8])) {
        match (self.text(value), value.tag()) {
            (Some(text), _) => self.show_text(value, text, write),
            (_, Tag::Constant(word)) => write(word.text().as_bytes()),
            _ => match self.number(value) {
                Some(number) => write(Digits::of(number).text()),
                None => show_object(Word::Object, write),
            },
        }
    }

    fn show_text(&self, value: Value, text: &[u8], write: &mut dyn FnMut(&[u8])) {
        if self.letters(value) != Letters::Raw {
            return write(text);
        }
        for piece in text.chunk_by(|one, other| (*one | *other) < 0x80) {
            match piece {
                [byte @ 0x80..=0xff] => write(bytes_of(*byte as u16).0.get(..2).unwrap_or_default()),
                _ => write(piece),
            }
        }
    }
}
