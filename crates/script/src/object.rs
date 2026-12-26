// SPDX-License-Identifier: GPL-3.0-only

//! Texts, objects and lists: how they are laid out in blocks, and how a script reads and writes what is in them.
//!
//! Whatever is as long as a script wants it is a [task](crate::task), which can go on in another turn. So is whatever makes
//! something new, because there can be no room for it.

use core::cmp::Ordering;
use core::ops::Range;

use crate::code::TEXT_HEAD;
use crate::door::Member;
use crate::fault::{Fault, Raised};
use crate::library::Part;
use crate::machine::Machine;
use crate::memory::{OBJECT_HEAD, Root, Shape};
use crate::number::{self, Digits};
use crate::value::{HANDLE_MAX, Kind, Tag, Value};
use crate::word::Word;

/// Where the bytes of a text are.
enum Place {
    Fixed(&'static [u8]),
    Memory(Range<usize>),
}

/// A key that is looked for.
pub(crate) struct Search {
    key: Value,
    /// Where the key is, when it is a text that can be in the memory twice. Nothing moves during a search.
    text: Option<Range<usize>>,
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

/// The words of an array before its elements.
const ARRAY_HEAD: usize = 2;
/// Where the object for the fields of a function is.
const FUNCTION_FIELDS: usize = 3;
pub(crate) const FUNCTION_WORDS: usize = 4;
const WORD: usize = crate::memory::WORD;
/// How many bytes of two texts are compared in the time of one [`add_work`](crate::memory::Memory::add_work).
pub(crate) const COMPARED: usize = 8;
/// The bytes of two texts that are compared in one piece, and how many are so few that they are never cut.
const TEXT_PIECE: usize = 1024;
const SHORT: usize = 64;
/// The fields or elements that are looked at in one piece.
pub(crate) const PIECE: usize = 32;
/// The bytes in which the start of a wanted text is looked for in one piece.
const SOUGHT: usize = 256;

/// The elements of a view: their bytes, and whether they have a sign.
fn element_of(detail: u8) -> (usize, bool) {
    ((detail & 7) as usize, detail & 8 != 0)
}

impl Machine<'_> {
    // Texts.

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

    pub fn text_length(&self, value: Value) -> usize {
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

    pub fn new_text(&mut self, text: &[u8]) -> Result<Value, Raised> {
        match text {
            [] => Ok(Value::known(Word::Empty)),
            [byte] => Ok(Value::byte(*byte)),
            _ => {
                let block = self.memory.allocate(Shape::Text, text.len())?;
                self.memory.write_block(block, text);
                Ok(Value::block(block))
            }
        }
    }

    /// A part of a text.
    pub fn cut(&mut self, value: Value, part: Range<usize>) -> Result<Value, Raised> {
        let length = self.text_length(value);
        let part = part.start.min(length)..part.end.min(length);
        match part.len() {
            0 => Ok(Value::known(Word::Empty)),
            1 => Ok(Value::byte(self.text(value).and_then(|text| text.get(part.start)).copied().unwrap_or(0))),
            _ if part.len() == length => Ok(value),
            _ => self.copy_text(value, part),
        }
    }

    fn copy_text(&mut self, value: Value, part: Range<usize>) -> Result<Value, Raised> {
        let block = self.memory.allocate(Shape::Text, part.len())?;
        self.put_text(value, part, self.memory.span(block).start)?;
        Ok(Value::block(block))
    }

    /// A copy of a text of two bytes or more, with its letters changed.
    pub fn change_case(&mut self, value: Value, is_upper: bool) -> Result<Value, Raised> {
        let length = self.text_length(value);
        let block = self.memory.allocate(Shape::Text, length)?;
        while let Some(piece) = self.memory.task.piece(length, TEXT_PIECE)? {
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

    pub fn join(&mut self, left: Value, right: Value) -> Result<Value, Raised> {
        let (first, second) = (self.text_length(left), self.text_length(right));
        if first == 0 {
            return Ok(right);
        }
        if second == 0 {
            return Ok(left);
        }
        let block = self.memory.allocate(Shape::Text, first + second)?;
        let start = self.memory.span(block).start;
        self.put_text(left, 0..first, start)?;
        self.put_text(right, 0..second, start + first)?;
        Ok(Value::block(block))
    }

    /// Which of two texts comes first.
    pub fn compare_texts(&self, left: Value, right: Value) -> Result<Ordering, Raised> {
        let task = &self.memory.task;
        let order = task.once(|| {
            let (left, right) = (self.text(left).unwrap_or_default(), self.text(right).unwrap_or_default());
            let all = left.len().min(right.len());
            let mut at = task.at();
            loop {
                task.go_to(at)?;
                let end = (at + TEXT_PIECE).min(all);
                self.memory.add_work((end - at) / COMPARED);
                let order = left.get(at..end).cmp(&right.get(at..end));
                if order != Ordering::Equal || end == all {
                    return Ok(Value::int(order.then(left.len().cmp(&right.len())) as i32));
                }
                at = end;
            }
        })?;
        Ok(order.as_int().unwrap_or(0).cmp(&0))
    }

    /// Whether two texts that are equally long are the same, within a task that is at one place for as long as this takes.
    fn is_equal(&self, one: &[u8], other: &[u8]) -> Result<bool, Raised> {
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

    /// Where a text is in another one, from a place on.
    pub fn index_of(&self, text: Value, wanted: Value, from: usize) -> Result<Value, Raised> {
        let task = &self.memory.task;
        task.once(|| {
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
        })
    }

    /// Where the first byte of a text is, from a place on, that is not to be skipped.
    pub fn skip(&self, text: Value, from: usize, is_skipped: fn(u8) -> bool) -> Result<usize, Raised> {
        let task = &self.memory.task;
        let found = task.once(|| {
            let text = self.text(text).unwrap_or_default();
            let mut at = from.max(task.at());
            loop {
                task.go_to(at)?;
                let piece = text.get(at..text.len().min(at + SOUGHT)).unwrap_or_default();
                self.memory.add_work(1 + piece.len() / COMPARED);
                match piece.iter().position(|byte| !is_skipped(*byte)) {
                    Some(skipped) => return Ok(Value::int((at + skipped) as i32)),
                    None if piece.is_empty() => return Ok(Value::int(at as i32)),
                    None => at += piece.len(),
                }
            }
        })?;
        Ok(found.as_int().unwrap_or(0) as usize)
    }

    /// Gives the text of a value in pieces, the way that Momentum writes it.
    pub fn show(&self, value: Value, write: &mut dyn FnMut(&[u8])) -> Result<(), Raised> {
        if let Some(number) = self.number(value) {
            write(Digits::shown(number).text());
        } else if let Some(text) = self.text(value) {
            write(text);
        } else {
            match (value.tag(), self.kind(value)) {
                (Tag::Constant(word), _) => write(word.text().as_bytes()),
                (_, Kind::Object) => {
                    let parts = self.error_parts(value)?.filter(|(name, message)| {
                        [name, message].into_iter().all(|part| self.kind(*part) != Kind::Object)
                    });
                    let (name, message) = parts.ok_or_else(|| self.memory.raise(Fault::NoText))?;
                    let is_both = [name, message].into_iter().all(|part| part != Value::known(Word::Empty));
                    self.show(name, write)?;
                    write(if is_both { b": " } else { b"" });
                    self.show(message, write)?;
                }
                (_, Kind::Buffer | Kind::View | Kind::Foreign) => write(self.type_word(value).text().as_bytes()),
                _ => return Err(self.memory.raise(Fault::NoText)),
            }
        }
        Ok(())
    }

    // Kinds.

    pub fn kind(&self, value: Value) -> Kind {
        match value.tag() {
            Tag::Int(_) => Kind::Number,
            Tag::Known(_) | Tag::Text(_) | Tag::Byte(_) => Kind::Text,
            Tag::Constant(Word::Null) => Kind::Null,
            Tag::Constant(Word::True | Word::False) => Kind::Boolean,
            Tag::Constant(_) | Tag::Empty => Kind::Undefined,
            Tag::Native(Word::Object) | Tag::Class(_) | Tag::Prototype(_) => Kind::Object,
            Tag::Native(_) | Tag::Host(..) | Tag::Handle(_) => Kind::Foreign,
            Tag::Function(_) => Kind::Function,
            Tag::Block(block) => match self.memory.shape(block) {
                Shape::Number => Kind::Number,
                Shape::Text => Kind::Text,
                Shape::Array => Kind::Array,
                Shape::Buffer => Kind::Buffer,
                Shape::View => Kind::View,
                Shape::Function => Kind::Function,
                _ => Kind::Object,
            },
        }
    }

    pub fn type_word(&self, value: Value) -> Word {
        match self.kind(value) {
            Kind::Undefined => Word::Undefined,
            Kind::Null => Word::Null,
            Kind::Boolean => Word::Boolean,
            Kind::Number => Word::Number,
            Kind::Text => Word::String,
            Kind::Object => Word::ObjectType,
            Kind::Array => Word::Array,
            Kind::Function => Word::Function,
            Kind::Buffer => Word::ArrayBuf,
            Kind::View => Word::DataView,
            Kind::Foreign => Word::ForeignPtr,
        }
    }

    /// Whether it is a typed array of this kind.
    pub fn is_view(&self, value: Value, word: Word) -> bool {
        let view = self.block_of(value, Shape::View);
        view.is_some_and(|view| Some(element_of(self.memory.detail(view))) == word.view().map(|(a, b)| (a as usize, b)))
    }

    pub fn block_of(&self, value: Value, shape: Shape) -> Option<u16> {
        value.as_block().filter(|&block| self.memory.shape(block) == shape)
    }

    // Making values.

    pub fn new_number(&mut self, number: f64) -> Result<Value, Raised> {
        let whole = number::whole(number);
        if Value::fits(whole) && whole as f64 == number {
            return Ok(Value::int(whole as i32));
        }
        let block = self.memory.allocate(Shape::Number, 8)?;
        self.memory.write_block(block, &number.to_le_bytes());
        Ok(Value::block(block))
    }

    pub fn new_whole(&mut self, number: i64) -> Result<Value, Raised> {
        if Value::fits(number) { Ok(Value::int(number as i32)) } else { self.new_number(number as f64) }
    }

    pub fn new_object(&mut self, parent: Value) -> Result<Value, Raised> {
        self.memory.new_object(parent)
    }

    pub fn new_array(&mut self) -> Result<Value, Raised> {
        self.new_array_for(0).map(Value::block)
    }

    fn new_array_for(&mut self, count: usize) -> Result<u16, Raised> {
        let block = self.memory.allocate(Shape::Array, (ARRAY_HEAD + count.max(4)) * WORD)?;
        self.memory.set(block, 0, Value::int(count as i32));
        Ok(block)
    }

    /// A list with some elements of another one, which has them.
    pub fn new_array_from(&mut self, list: u16, part: Range<usize>) -> Result<Value, Raised> {
        let block = self.new_array_for(part.len())?;
        while let Some(piece) = self.memory.task.piece(part.len(), PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                self.memory.set(block, ARRAY_HEAD + index, self.element_at(list, part.start + index));
            }
        }
        Ok(Value::block(block))
    }

    pub fn new_buffer(&mut self, bytes: usize) -> Result<Value, Raised> {
        self.memory.allocate(Shape::Buffer, bytes).map(Value::block)
    }

    /// Sees a buffer as numbers of so many bytes.
    pub fn new_view(&mut self, buffer: Value, bytes: u8, signed: bool) -> Result<Value, Raised> {
        let block = self.memory.allocate(Shape::View, WORD)?;
        self.memory.set(block, 0, buffer);
        self.memory.set_detail(block, bytes | (signed as u8) << 3);
        Ok(Value::block(block))
    }

    // Keys.

    /// What a field is found by. A key that is a whole number is that number, and so is its text, and a text that the
    /// engine knows is its word.
    pub fn key(&mut self, value: Value) -> Result<Value, Raised> {
        let text = match value.tag() {
            Tag::Int(_) | Tag::Known(_) => return Ok(value),
            Tag::Constant(word) => return Ok(Value::known(word)),
            _ => match self.number(value) {
                Some(number) => {
                    self.memory.add_work(Digits::WORK);
                    return self.new_text(Digits::shown(number).text());
                }
                None => self.text(value).ok_or_else(|| self.memory.raise(Fault::NoText))?,
            },
        };
        let (negative, digits) = match text {
            [b'-', digits @ ..] => (true, digits),
            _ => (false, text),
        };
        match digits {
            [b'0'] if !negative => return Ok(Value::int(0)),
            [b'1'..=b'9', ..] if digits.len() <= 10 && digits.iter().all(u8::is_ascii_digit) => {
                let number = digits.iter().fold(0i64, |number, digit| number * 10 + (digit - b'0') as i64);
                let number = if negative { -number } else { number };
                if Value::fits(number) {
                    return Ok(Value::int(number as i32));
                }
            }
            _ => {}
        }
        // A text of the code was looked up when it was read.
        match value.tag() {
            Tag::Block(_) => Ok(Word::find(text).map_or(value, Value::known)),
            _ => Ok(value),
        }
    }

    /// The key of a member of a value. The elements of a view have whole numbers, and a fraction is cut off.
    pub fn key_for(&mut self, value: Value, key: Value) -> Result<Value, Raised> {
        if self.kind(value) == Kind::View && self.kind(key) == Kind::Number {
            Ok(Value::int(self.whole(key).clamp(-1, HANDLE_MAX as i64) as i32))
        } else {
            self.key(key)
        }
    }

    /// Starts to look for a key that [`Self::key`] gave.
    pub fn search(&self, key: Value) -> Search {
        let text = match self.text_place(key) {
            Some(Place::Memory(span)) => Some(span),
            _ => None,
        };
        Search { key, text }
    }

    /// Whether a key is the one that is looked for. Two texts can be the same and still be two blocks.
    pub fn is_it(&self, search: &Search, key: Value) -> Result<bool, Raised> {
        if key == search.key {
            return Ok(true);
        }
        let Some(text) = search.text.clone().filter(|_| key.is_in_memory()) else { return Ok(false) };
        if let (Some(one), Some(other)) = (key.as_spot(), search.key.as_spot())
            && one.unit == other.unit
        {
            // A name is in the code of a file once.
            return Ok(false);
        }
        match self.text(key) {
            Some(other) if other.len() == text.len() => self.is_equal(self.memory.at(text), other),
            _ => Ok(false),
        }
    }

    /// A key as a script sees it.
    pub fn key_text(&mut self, key: Value) -> Result<Value, Raised> {
        match key.as_int() {
            Some(number) => self.new_text(Digits::whole(number as i64, 10).text()),
            None => Ok(key),
        }
    }

    // Fields.

    /// Goes through the fields of an object from where the task is, up to one or to the end, and says whether it is there.
    fn look_in(&self, object: u16, search: &Search) -> Result<(usize, bool), Raised> {
        let (fields, _) = self.memory.values(object).get(OBJECT_HEAD..).unwrap_or_default().as_chunks();
        let task = &self.memory.task;
        let mut index = task.at();
        // An object without the field takes as long as two fields.
        self.memory.add_work(1);
        while let Some(&[key, _]) = fields.get(index) {
            let key = Value::from_word(key);
            if key == search.key || key == Value::EMPTY {
                return Ok((index, key == search.key));
            }
            self.memory.add_work(1);
            let is_text = search.text.is_some() && key.is_in_memory();
            if is_text || index.is_multiple_of(PIECE) {
                task.go_to(index)?;
            }
            if is_text && self.is_it(search, key)? {
                return Ok((index, true));
            }
            index += 1;
        }
        Ok((index, false))
    }

    /// Where the value of a field of the object itself is, or where the key of a new one goes.
    pub fn find_field(&self, object: u16, key: Value) -> Result<Result<usize, usize>, Raised> {
        let found = self.memory.task.once(|| {
            let (index, is_there) = self.look_in(object, &self.search(key))?;
            Ok(Value::int(if is_there { index as i32 } else { !index as i32 }))
        })?;
        let index = found.as_int().unwrap_or(0);
        Ok(match usize::try_from(index) {
            Ok(index) => Ok(OBJECT_HEAD + 2 * index + 1),
            Err(_) => Err(OBJECT_HEAD + 2 * !index as usize),
        })
    }

    /// Looks for a field in an object and in its parents: which of them has it, and where its value is there. If none has
    /// it, that is the first one that is no object with fields.
    pub fn find_above(&self, object: Value, key: Value) -> Result<(Value, Option<usize>), Raised> {
        let task = &self.memory.task;
        if let Some(holder) = task.finished() {
            let place = task.finished().and_then(Value::as_int);
            return Ok((holder, place.map(|place| place as usize)));
        }
        let search = self.search(key);
        let mut holder = if task.started() == Value::EMPTY { object } else { task.started() };
        let mut place = None;
        while let Some(block) = self.block_of(holder, Shape::Object) {
            let (index, is_there) = self.look_in(block, &search)?;
            if is_there {
                place = Some(OBJECT_HEAD + 2 * index + 1);
                break;
            }
            holder = self.memory.get(block, 0);
            task.go_on_with(holder)?;
        }
        // Both at once, so there is never one without the other.
        task.finish(holder);
        task.finish(place.map_or(Value::EMPTY, |place| Value::int(place as i32)));
        Ok((holder, place))
    }

    pub fn set_field(&mut self, object: u16, key: Value, value: Value) -> Result<(), Raised> {
        let at = match self.find_field(object, key)? {
            Ok(at) => {
                self.memory.set(object, at, value);
                return Ok(());
            }
            Err(at) => at,
        };
        let words = self.memory.words(object);
        self.memory.grow(object, at + 2, 2 + words / 8 * 2)?;
        self.memory.set(object, at, key);
        self.memory.set(object, at + 1, value);
        Ok(())
    }

    pub fn host_member(&mut self, class: u8, key: Value) -> Result<Option<Value>, Raised> {
        let Some((item, member)) = self.find_member(class, key) else { return Ok(None) };
        Ok(Some(match member {
            Member::Function => Value::host(class, item),
            Member::Number(number) => self.new_number(number)?,
            Member::Text(text) => self.new_text(text.as_bytes())?,
        }))
    }

    /// A member of a class, and its place there. The names of a class are gone through once for a key that is used often.
    fn find_member(&mut self, class: u8, key: Value) -> Option<(u8, Member)> {
        let members = self.classes.get(class)?.members;
        let slot = key.to_bits() as usize / 8 % self.met.len();
        if let Some(&(met, of, item)) = self.met.get(slot)
            && (met, of) == (key, class)
        {
            return Some((item, members.get(item as usize)?.1));
        }
        self.memory.add_work(members.len() / 4);
        let name = self.text(key)?;
        let item = members.iter().position(|member| member.0.as_bytes() == name)?;
        self.met[slot] = (key, class, item as u8);
        Some((item as u8, members.get(item)?.1))
    }

    /// The number that the host gave to an object of one of its classes, or to one that has such an object for a parent.
    pub fn handle(&self, object: Value, class: u8) -> Result<Option<u32>, Raised> {
        let (holder, place) = self.find_above(object, Value::class(class))?;
        let Some((block, place)) = holder.as_block().zip(place) else { return Ok(None) };
        Ok(match self.memory.get(block, place).tag() {
            Tag::Handle(handle) => Some(handle),
            _ => None,
        })
    }

    fn no_member(&mut self, key: Value) -> Raised {
        self.unknown(key, Fault::NoMember)
    }

    /// There is nothing under a name.
    pub fn unknown(&mut self, name: Value, fault: Fault) -> Raised {
        self.memory.set_root(Root::Subject, name);
        self.memory.raise(match name.tag() {
            Tag::Known(word) if word.is_of_the_firmware() => Fault::OfTheFirmware,
            _ => fault,
        })
    }

    pub fn get(&mut self, value: Value, key: Value) -> Result<Value, Raised> {
        let word = match key.tag() {
            Tag::Known(word) => Some(word),
            _ => None,
        };
        let native = |methods: &[Word]| word.filter(|word| methods.contains(word)).map(Value::native);
        let index = key.as_int().and_then(|index| usize::try_from(index).ok());
        match self.kind(value) {
            Kind::Text => {
                let text = self.text(value).unwrap_or_default();
                if key.as_int().is_some() {
                    let byte = index.and_then(|index| text.get(index));
                    return Ok(byte.map_or(Value::UNDEFINED, |byte| Value::byte(*byte)));
                }
                if word == Some(Word::Length) {
                    return Ok(Value::int(text.len() as i32));
                }
                const METHODS: [Word; 6] =
                    [Word::At, Word::CharCodeAt, Word::IndexOf, Word::Slice, Word::ToUpperCase, Word::ToLowerCase];
                match native(&METHODS) {
                    Some(method) => Ok(method),
                    None => self.method(Part::Texts, key)?.ok_or_else(|| self.no_member(key)),
                }
            }
            Kind::Number => native(&[Word::ToString]).ok_or_else(|| self.no_member(key)),
            Kind::Function => {
                if let Some(method) = native(&[Word::Apply]) {
                    return Ok(method);
                }
                let Some(function) = value.as_block() else { return Ok(Value::UNDEFINED) };
                let fields = self.memory.get(function, FUNCTION_FIELDS).as_block();
                let own = match fields {
                    Some(fields) => self.own_field(fields, key)?,
                    None => None,
                };
                match own {
                    Some(value) => Ok(value),
                    None if word == Some(Word::Prototype) && !self.is_arrow(function) => {
                        self.make_prototype(function, fields)
                    }
                    None => Ok(Value::UNDEFINED),
                }
            }
            Kind::Foreign => match (value.tag(), word) {
                (Tag::Native(kind), Some(Word::Prototype)) if kind.is_error() => Ok(Value::prototype(kind)),
                (Tag::Native(kind), Some(Word::Name)) => Ok(Value::known(kind)),
                _ => native(&[Word::Apply]).ok_or_else(|| self.no_member(key)),
            },
            Kind::Array => {
                if let Some(index) = index {
                    return Ok(self.element(value, index));
                }
                if word == Some(Word::Length) {
                    return Ok(Value::int(self.array_length(value).unwrap_or(0) as i32));
                }
                if let Some(method) = native(&[Word::Push, Word::Splice]) {
                    return Ok(method);
                }
                let extra = value.as_block().and_then(|array| self.memory.get(array, 1).as_block());
                let own = match extra {
                    Some(extra) => self.own_field(extra, key)?,
                    None => None,
                };
                Ok(match own {
                    Some(own) => own,
                    None => self.method(Part::Lists, key)?.unwrap_or(Value::UNDEFINED),
                })
            }
            Kind::Buffer => match word {
                Some(Word::ByteLength) => Ok(Value::int(self.bytes(value).len() as i32)),
                _ => native(&[Word::Slice]).ok_or_else(|| self.no_member(key)),
            },
            Kind::View => {
                let block = value.as_block().unwrap_or_default();
                let buffer = self.memory.get(block, 0);
                let (size, _) = element_of(self.memory.detail(block));
                let bytes = self.bytes(buffer).len();
                match word {
                    Some(Word::Buffer) => Ok(buffer),
                    Some(Word::ByteLength) => Ok(Value::int(bytes as i32)),
                    Some(Word::Length) => Ok(Value::int((bytes / size.max(1)) as i32)),
                    _ => match (key.as_int(), index) {
                        (Some(_), Some(index)) => self.read_element(value, index),
                        (Some(_), None) => Ok(Value::UNDEFINED),
                        _ => Err(self.no_member(key)),
                    },
                }
            }
            Kind::Object => self.get_field(value, key),
            Kind::Undefined | Kind::Null | Kind::Boolean => Err(self.no_member(key)),
        }
    }

    fn own_field(&self, object: u16, key: Value) -> Result<Option<Value>, Raised> {
        Ok(self.find_field(object, key)?.ok().map(|at| self.memory.get(object, at)))
    }

    fn get_field(&mut self, object: Value, key: Value) -> Result<Value, Raised> {
        if let Some(block) = object.as_block() {
            let is_global = object == self.memory.root(Root::Global);
            let parent = self.memory.get(block, 0);
            if is_global || key == Value::known(Word::Parent) && parent.as_block().is_some() {
                if let Some(value) = self.own_field(block, key)? {
                    return Ok(value);
                }
                if !is_global {
                    return Ok(parent);
                }
                if let Some(value) = self.get_top(key)? {
                    return Ok(value);
                }
                return Ok(self.global(key)?.unwrap_or(Value::UNDEFINED));
            }
        }
        let (holder, place) = self.find_above(object, key)?;
        Ok(match (holder.tag(), key.tag()) {
            (Tag::Block(block), _) => place.map_or(Value::UNDEFINED, |place| self.memory.get(block, place)),
            (Tag::Class(class), _) => self.host_member(class, key)?.unwrap_or(Value::UNDEFINED),
            (Tag::Native(Word::Object), Tag::Known(word @ (Word::Create | Word::DefineProperty))) => {
                Value::native(word)
            }
            (Tag::Prototype(kind), Tag::Known(word)) => self.error_member(object, kind, word)?,
            _ => Value::UNDEFINED,
        })
    }

    /// Whether a function has its `this` from where it was made. Then it makes no objects.
    pub fn is_arrow(&self, function: u16) -> bool {
        self.memory.get(function, 2) != Value::EMPTY
    }

    /// The parent of the objects that a function makes. It gets one when somebody first asks.
    fn make_prototype(&mut self, function: u16, fields: Option<u16>) -> Result<Value, Raised> {
        let prototype = self.new_object_with(Word::Constructor, Value::block(function))?;
        match fields {
            Some(fields) => self.set_field(fields, Value::known(Word::Prototype), prototype)?,
            None => {
                let fields = self.new_object_with(Word::Prototype, prototype)?;
                self.memory.set(function, FUNCTION_FIELDS, fields);
            }
        }
        Ok(prototype)
    }

    fn new_object_with(&mut self, key: Word, value: Value) -> Result<Value, Raised> {
        let object = self.new_object(Value::NULL)?;
        if let Some(block) = object.as_block() {
            self.memory.set(block, OBJECT_HEAD, Value::known(key));
            self.memory.set(block, OBJECT_HEAD + 1, value);
        }
        Ok(object)
    }

    pub fn set(&mut self, target: Value, key: Value, value: Value) -> Result<(), Raised> {
        let index = key.as_int().and_then(|index| usize::try_from(index).ok());
        let Some(block) = target.as_block() else { return Err(self.memory.raise(Fault::NotWritable)) };
        match self.memory.shape(block) {
            Shape::Object if key == Value::known(Word::Parent) => self.set_parent(block, value),
            Shape::Object if target == self.memory.root(Root::Global) && self.put_top(key, value)? => Ok(()),
            Shape::Object => self.set_field(block, key, value),
            Shape::Array => {
                if let Some(index) = index {
                    return self.set_element(block, index, value);
                }
                if key == Value::known(Word::Length) {
                    let length = value.as_int().and_then(|length| usize::try_from(length).ok());
                    return self.set_array_length(block, length.ok_or_else(|| self.memory.raise(Fault::NotWritable))?);
                }
                self.set_field_of(block, 1, key, value)
            }
            Shape::Function => self.set_field_of(block, FUNCTION_FIELDS, key, value),
            Shape::View => {
                self.write_element(block, index.ok_or_else(|| self.memory.raise(Fault::NotWritable))?, value)
            }
            _ => Err(self.memory.raise(Fault::NotWritable)),
        }
    }

    /// Writes a field of something that gets the object for its fields when it has the first one.
    fn set_field_of(&mut self, block: u16, at: usize, key: Value, value: Value) -> Result<(), Raised> {
        let fields = match self.memory.get(block, at).as_block() {
            Some(fields) => fields,
            None => self.new_object(Value::NULL)?.as_block().unwrap_or_default(),
        };
        self.set_field(fields, key, value)?;
        self.memory.set(block, at, Value::block(fields));
        Ok(())
    }

    /// The first parent of a value that is this one, or that has no parent.
    pub fn climb(&self, value: Value, wanted: Value) -> Result<Value, Raised> {
        let task = &self.memory.task;
        task.once(|| {
            let mut above = if task.started() == Value::EMPTY { value } else { task.started() };
            while let Some(block) = self.block_of(above, Shape::Object) {
                self.memory.add_work(1);
                above = self.memory.get(block, 0);
                if above == wanted {
                    break;
                }
                task.go_on_with(above)?;
            }
            Ok(above)
        })
    }

    /// An object that is its own parent would be searched without an end.
    fn set_parent(&mut self, object: u16, parent: Value) -> Result<(), Raised> {
        let itself = Value::block(object);
        let top = if parent == itself { itself } else { self.climb(parent, itself)? };
        if !top.is_nothing() && !matches!(top.tag(), Tag::Class(_) | Tag::Prototype(_)) {
            return Err(self.memory.raise(Fault::NotWritable));
        }
        self.memory.set(object, 0, parent);
        Ok(())
    }

    // Lists.

    pub fn array_length(&self, value: Value) -> Option<usize> {
        let array = self.block_of(value, Shape::Array)?;
        self.memory.get(array, 0).as_int().map(|length| length as usize)
    }

    pub fn element(&self, value: Value, index: usize) -> Value {
        match value.as_block() {
            Some(array) if index < self.array_length(value).unwrap_or(0) => self.element_at(array, index),
            _ => Value::UNDEFINED,
        }
    }

    /// An element that the list has.
    pub fn element_at(&self, array: u16, index: usize) -> Value {
        match self.memory.get(array, ARRAY_HEAD + index) {
            Value::EMPTY => Value::UNDEFINED,
            value => value,
        }
    }

    fn is_hole(&self, array: u16, index: usize) -> bool {
        self.memory.get(array, ARRAY_HEAD + index) == Value::EMPTY
    }

    fn set_element(&mut self, array: u16, index: usize, value: Value) -> Result<(), Raised> {
        let length = self.array_length(Value::block(array)).unwrap_or(0).max(index.saturating_add(1));
        self.grow_array(array, length)?;
        self.memory.set(array, 0, Value::int(length as i32));
        self.memory.set(array, ARRAY_HEAD + index, value);
        Ok(())
    }

    /// The first place of a list that is free.
    pub fn first_hole(&self, list: Value) -> usize {
        let Some(array) = self.block_of(list, Shape::Array) else { return 0 };
        let length = self.array_length(list).unwrap_or(0);
        (0..length).find(|&index| self.is_hole(array, index)).unwrap_or(length)
    }

    pub fn clear_element(&mut self, list: Value, index: usize) {
        if let Some(array) = self.block_of(list, Shape::Array)
            && index < self.array_length(list).unwrap_or(0)
        {
            self.memory.set(array, ARRAY_HEAD + index, Value::EMPTY);
        }
    }

    pub fn append(&mut self, list: Value, value: Value) -> Result<(), Raised> {
        let Some(array) = self.block_of(list, Shape::Array) else { return Err(self.memory.raise(Fault::NotWritable)) };
        self.set_element(array, self.array_length(list).unwrap_or(0), value)
    }

    /// Puts so many values of the stack behind the last element of a list.
    pub fn append_all(&mut self, array: u16, first: usize, count: usize) -> Result<(), Raised> {
        let old = self.array_length(Value::block(array)).unwrap_or(0);
        self.grow_array(array, old + count)?;
        self.put_all(array, old, first, count)?;
        self.memory.set(array, 0, Value::int((old + count) as i32));
        Ok(())
    }

    /// Puts values of the stack in the places of a list from `to` on, which has room for them.
    fn put_all(&mut self, array: u16, to: usize, first: usize, count: usize) -> Result<(), Raised> {
        while let Some(piece) = self.memory.task.piece(count, PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                self.memory.set(array, ARRAY_HEAD + to + index, self.memory.stack(first + index));
            }
        }
        Ok(())
    }

    /// Sees to it that a list has places for so many elements.
    fn grow_array(&mut self, array: u16, length: usize) -> Result<(), Raised> {
        // The memory holds fewer words than this.
        if length > u16::MAX as usize {
            return Err(self.memory.raise(Fault::Memory));
        }
        let (words, needed) = (self.memory.words(array), ARRAY_HEAD + length);
        // A list that grows a little grows again, so it gets room for the next elements.
        let spare = if needed <= words + words / 2 { words / 4 * 2 } else { 0 };
        self.memory.grow(array, needed, spare)
    }

    fn set_array_length(&mut self, array: u16, length: usize) -> Result<(), Raised> {
        let old = self.array_length(Value::block(array)).unwrap_or(0);
        self.grow_array(array, length)?;
        self.memory.clear(array, ARRAY_HEAD + length.min(old)..ARRAY_HEAD + old)?;
        self.memory.set(array, 0, Value::int(length as i32));
        Ok(())
    }

    /// Takes the elements in some places out of a list, puts values of the stack there, and gives the ones that it took.
    pub fn splice(&mut self, array: u16, part: Range<usize>, first: usize, count: usize) -> Result<Value, Raised> {
        let old = self.array_length(Value::block(array)).unwrap_or(0);
        let taken = self.new_array_from(array, part.clone())?;
        let (end, new) = (part.start + count, old - part.len() + count);
        self.grow_array(array, new)?;
        let start = self.memory.span(array).start + ARRAY_HEAD * WORD;
        // Those behind them move, if there are more or fewer now.
        let moved = if end == part.end { 0 } else { old - part.end };
        self.memory.copy(start + part.end * WORD..start + (part.end + moved) * WORD, start + end * WORD)?;
        self.memory.clear(array, ARRAY_HEAD + new.min(old)..ARRAY_HEAD + old)?;
        self.put_all(array, part.start, first, count)?;
        self.memory.set(array, 0, Value::int(new as i32));
        Ok(taken)
    }

    // Buffers and views.

    /// The bytes of a buffer, or of the one that a view sees.
    pub fn bytes(&self, value: Value) -> &[u8] {
        match (self.kind(value), value.as_block()) {
            (Kind::Buffer, Some(block)) => self.memory.bytes(block),
            (Kind::View, Some(block)) => self.bytes(self.memory.get(block, 0)),
            _ => &[],
        }
    }

    pub fn read_element(&mut self, view: Value, index: usize) -> Result<Value, Raised> {
        let (size, signed) = element_of(self.memory.detail(view.as_block().unwrap_or_default()));
        let number = match index.checked_mul(size).and_then(|at| self.bytes(view).get(at..at + size)) {
            Some(&[a]) if signed => a as i8 as i64,
            Some(&[a]) => a as i64,
            Some(&[a, b]) if signed => i16::from_le_bytes([a, b]) as i64,
            Some(&[a, b]) => u16::from_le_bytes([a, b]) as i64,
            Some(&[a, b, c, d]) if signed => i32::from_le_bytes([a, b, c, d]) as i64,
            Some(&[a, b, c, d]) => u32::from_le_bytes([a, b, c, d]) as i64,
            _ => return Ok(Value::UNDEFINED),
        };
        self.new_whole(number)
    }

    pub fn write_element(&mut self, view: u16, index: usize, value: Value) -> Result<(), Raised> {
        let number = self.whole(value);
        let (size, _) = element_of(self.memory.detail(view));
        let buffer = self.memory.get(view, 0).as_block().ok_or_else(|| self.memory.raise(Fault::NotWritable))?;
        let place = index.checked_mul(size).and_then(|at| self.memory.bytes_mut(buffer).get_mut(at..at + size));
        let bytes = number.to_le_bytes();
        match place {
            Some(place) => place.copy_from_slice(bytes.get(..size).unwrap_or_default()),
            None => return Err(self.memory.raise(Fault::NotWritable)),
        }
        Ok(())
    }

    /// Writes a list into the buffer of a view that has room for it.
    pub fn write_elements(&mut self, buffer: u16, size: usize, array: u16, count: usize) -> Result<(), Raised> {
        let from = self.memory.span(array).start / WORD + ARRAY_HEAD;
        let to = self.memory.span(buffer).start;
        while let Some(piece) = self.memory.task.piece(count, PIECE)? {
            self.memory.add_work(2 * piece.len());
            let mut to = to + piece.start * size;
            for index in piece {
                // Nothing moves here, so the elements are read from where they are.
                for byte in self.whole(self.memory.value(from + index)).to_le_bytes().into_iter().take(size) {
                    self.memory.set_byte(to, byte);
                    to += 1;
                }
            }
        }
        Ok(())
    }

    /// A number without its fraction, and what a view keeps of a value that is none.
    pub fn whole(&self, value: Value) -> i64 {
        match (value.as_int(), value.as_block()) {
            (Some(number), _) => number as i64,
            (_, Some(block)) => self.memory.number(block).map_or(0, number::whole),
            _ => (value == Value::TRUE) as i64,
        }
    }

    // Walking over keys, from the newest to the oldest one: first the fields, and then the elements of a list or the
    // parent of an object. The number of fields that are left is in the upper half of the cursor, and the rest below.

    pub fn first_key(&self, value: Value) -> Result<Option<Value>, Raised> {
        let block = value.as_block().unwrap_or_default();
        let (fields, rest) = match self.kind(value) {
            Kind::Array => (self.memory.get(block, 1).as_block(), self.array_length(value).unwrap_or(0)),
            Kind::Object if value.as_block().is_some() => (Some(block), 1),
            // What the engine and the host have is in no block, and shows no keys.
            Kind::Object => (None, 0),
            _ => return Ok(None),
        };
        let fields = match fields {
            Some(fields) => self.find_field(fields, Value::EMPTY)?.map_or_else(|end| end, |empty| empty - 1) / 2,
            None => 0,
        };
        Ok(Some(Value::int((fields as i32) << 16 | rest as i32)))
    }

    /// The key, what is there, and the cursor for the one after it.
    pub fn next_key(&self, value: Value, cursor: Value) -> Result<Option<(Value, Value, Value)>, Raised> {
        let block = value.as_block().unwrap_or_default();
        let is_array = self.memory.shape(block) == Shape::Array;
        let is_error = self.trace_of(value).is_some();
        let task = &self.memory.task;
        let found = task.once(|| {
            let mut cursor = if task.started() == Value::EMPTY { cursor } else { task.started() };
            while let Some((key, value, next)) = self.key_at(block, cursor) {
                self.memory.add_work(1);
                let is_parent = !is_array && key == Value::known(Word::Parent) && next == Value::int(0);
                let is_hidden = match key.tag() {
                    Tag::Class(_) | Tag::Native(_) => true,
                    Tag::Known(Word::Message | Word::Cause | Word::Errors) => is_error,
                    _ => false,
                };
                let is_there = value != Value::EMPTY && !is_hidden;
                if is_there && (!is_parent || value.as_block().is_some()) {
                    return Ok(cursor);
                }
                cursor = next;
                task.go_on_with(cursor)?;
            }
            Ok(Value::EMPTY)
        })?;
        Ok(self.key_at(block, found))
    }

    /// The same without looking whether there is anything.
    fn key_at(&self, block: u16, cursor: Value) -> Option<(Value, Value, Value)> {
        let cursor = cursor.as_int()?;
        let (fields, rest) = (cursor >> 16 & 0x7fff, cursor & 0xffff);
        let is_array = self.memory.shape(block) == Shape::Array;
        let (key, value) = if fields > 0 {
            let holder = if is_array { self.memory.get(block, 1).as_block()? } else { block };
            let at = OBJECT_HEAD + 2 * (fields as usize - 1);
            (self.memory.get(holder, at), self.memory.get(holder, at + 1))
        } else if rest == 0 {
            return None;
        } else if is_array {
            (Value::int(rest - 1), self.memory.get(block, ARRAY_HEAD + rest as usize - 1))
        } else {
            (Value::known(Word::Parent), self.memory.get(block, 0))
        };
        Some((key, value, Value::int(if fields > 0 { cursor - (1 << 16) } else { cursor - 1 })))
    }
}
