// SPDX-License-Identifier: GPL-3.0-only

//! Texts, objects and lists: how they are laid out in blocks, and how a script reads and writes what is in them.
//!
//! What makes something new can [lack](crate::memory::Memory::make_room) the memory for it. Then it has changed nothing.

use core::ops::Range;

use crate::code::TEXT_HEAD;
use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::{Root, Shape};
use crate::number::{self, Digits};
use crate::value::{HANDLE_MAX, Kind, Tag, Value};
use crate::word::Word;

/// What the host has under a name.
pub(crate) enum Member {
    Function,
    Number(f64),
    Text(&'static str),
}

/// The names in the classes of the host.
pub(crate) trait Names {
    /// The member, and its place in the class.
    fn find(&self, class: u8, name: &[u8]) -> Option<(u8, Member)>;
}

/// Where the bytes of a text are.
enum Place {
    Fixed(&'static [u8]),
    Memory(Range<usize>),
}

/// A key that is looked for in objects or scopes, one after the other.
///
/// A script can have two texts that are long and nearly the same, and one of them as a name in every one of a thousand
/// objects. So a search does not compare more bytes than the script has in all, which is what a single object with a
/// different name in each field can come to. One that would is an error.
pub(crate) struct Search {
    key: Value,
    /// Where the key is, when it is a text that can be in the memory twice. Nothing moves during a search.
    text: Option<Range<usize>>,
    /// How many bytes may still be compared.
    left: usize,
    is_spent: bool,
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

/// The words of an object before its fields, and of an array before its elements.
const OBJECT_HEAD: usize = 1;
const ARRAY_HEAD: usize = 2;
const WORD: usize = crate::memory::WORD;
/// How many bytes of two texts are compared in the time of one [`add_work`](crate::memory::Memory::add_work).
pub(crate) const COMPARED: usize = 8;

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

    pub fn text(&self, value: Value) -> Option<&[u8]> {
        match self.text_place(value)? {
            Place::Fixed(text) => Some(text),
            Place::Memory(span) => Some(self.memory.at(span)),
        }
    }

    /// Copies a part of a text to a place in the memory.
    fn put_text(&mut self, value: Value, part: Range<usize>, to: usize) {
        match self.text_place(value) {
            Some(Place::Fixed(text)) => self.memory.write(to, text.get(part).unwrap_or_default()),
            Some(Place::Memory(span)) => self.memory.copy(span.start + part.start..span.start + part.end, to),
            None => {}
        }
    }

    pub fn new_text(&mut self, text: &[u8]) -> Result<Value, Raised> {
        match text {
            [] => Ok(Value::known(Word::Empty)),
            [byte] => Ok(Value::byte(*byte)),
            _ => {
                let block = self.memory.allocate(Shape::Text, text.len())?;
                self.memory.bytes_mut(block).copy_from_slice(text);
                Ok(Value::block(block))
            }
        }
    }

    /// A part of a text.
    pub fn cut(&mut self, value: Value, part: Range<usize>) -> Result<Value, Raised> {
        let length = self.text(value).map_or(0, <[u8]>::len);
        let part = part.start.min(length)..part.end.min(length);
        match part.len() {
            0 => Ok(Value::known(Word::Empty)),
            1 => Ok(Value::byte(self.text(value).and_then(|text| text.get(part.start)).copied().unwrap_or(0))),
            _ if part.len() == length => Ok(value),
            _ => self.copy_text(value, part),
        }
    }

    pub fn copy_text(&mut self, value: Value, part: Range<usize>) -> Result<Value, Raised> {
        let block = self.memory.allocate(Shape::Text, part.len())?;
        self.put_text(value, part, self.memory.span(block).start);
        Ok(Value::block(block))
    }

    pub fn join(&mut self, left: Value, right: Value) -> Result<Value, Raised> {
        let length = |value| self.text(value).map_or(0, <[u8]>::len);
        let (first, second) = (length(left), length(right));
        if first == 0 {
            return Ok(right);
        }
        if second == 0 {
            return Ok(left);
        }
        let block = self.memory.allocate(Shape::Text, first + second)?;
        let start = self.memory.span(block).start;
        self.put_text(left, 0..first, start);
        self.put_text(right, 0..second, start + first);
        Ok(Value::block(block))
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
            Tag::Native(Word::Object) | Tag::Class(_) => Kind::Object,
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

    fn block_of(&self, value: Value, shape: Shape) -> Option<u16> {
        value.as_block().filter(|&block| self.memory.shape(block) == shape)
    }

    // Making values.

    pub fn new_number(&mut self, number: f64) -> Result<Value, Raised> {
        let whole = number as i64;
        if whole as f64 == number && Value::fits(whole) {
            return Ok(Value::int(whole as i32));
        }
        let block = self.memory.allocate(Shape::Number, 8)?;
        self.memory.bytes_mut(block).copy_from_slice(&number.to_le_bytes());
        Ok(Value::block(block))
    }

    pub fn new_object(&mut self, parent: Value) -> Result<Value, Raised> {
        let block = self.memory.allocate(Shape::Object, (OBJECT_HEAD + 4) * WORD)?;
        self.memory.set(block, 0, parent);
        Ok(Value::block(block))
    }

    pub fn new_array(&mut self) -> Result<Value, Raised> {
        self.new_array_from(0, 0..0)
    }

    /// A list with some elements of another one, which has them.
    pub fn new_array_from(&mut self, list: u16, part: Range<usize>) -> Result<Value, Raised> {
        let count = part.len();
        let block = self.memory.allocate(Shape::Array, (ARRAY_HEAD + count.max(4)) * WORD)?;
        self.memory.set(block, 0, Value::int(count as i32));
        self.memory.add_work(count);
        for (index, from) in part.enumerate() {
            self.memory.set(block, ARRAY_HEAD + index, self.element_at(list, from));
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
        match self.number(key) {
            Some(number) if self.kind(value) == Kind::View => {
                Ok(Value::int((number as i32).clamp(-1, HANDLE_MAX as i32)))
            }
            _ => self.key(key),
        }
    }

    /// Starts to look for a key that [`Self::key`] gave.
    pub fn search(&self, key: Value) -> Search {
        let text = match self.text_place(key) {
            Some(Place::Memory(span)) => Some(span),
            _ => None,
        };
        Search { key, text, left: self.memory.size(), is_spent: false }
    }

    pub fn is_it(&self, search: &mut Search, key: Value) -> bool {
        key == search.key || search.text.is_some() && key.is_in_memory() && self.is_same_text(search, key)
    }

    fn is_same_text(&self, search: &mut Search, key: Value) -> bool {
        if let (Some(one), Some(other)) = (key.as_spot(), search.key.as_spot())
            && one.unit == other.unit
        {
            // A name is in the code of a file once.
            return false;
        }
        let (Some(text), Some(Place::Memory(other))) = (&search.text, self.text_place(key)) else { return false };
        let length = text.len();
        if length != other.len() {
            return false;
        }
        self.memory.add_work(1 + length / COMPARED);
        match search.left.checked_sub(length) {
            Some(left) => search.left = left,
            None => {
                search.is_spent = true;
                return false;
            }
        }
        self.memory.at(text.clone()) == self.memory.at(other)
    }

    /// Whether what a search found, or did not find, is so.
    pub fn check(&self, search: &Search) -> Result<(), Raised> {
        if search.is_spent { Err(self.memory.raise(Fault::TooLarge)) } else { Ok(()) }
    }

    /// A key as a script sees it.
    pub fn key_text(&mut self, key: Value) -> Result<Value, Raised> {
        match key.as_int() {
            Some(number) => self.new_text(Digits::whole(number as i64, 10).text()),
            None => Ok(key),
        }
    }

    // Fields.

    /// Where the value of a field of the object itself is, or where the key of a new one goes.
    pub fn find_field(&self, object: u16, search: &mut Search) -> Result<usize, usize> {
        let (fields, _) = self.memory.values(object).get(OBJECT_HEAD..).unwrap_or_default().as_chunks();
        let (mut at, mut is_found) = (OBJECT_HEAD, false);
        for &[key, _] in fields {
            let key = Value::from_word(key);
            is_found = self.is_it(search, key);
            if is_found || key == Value::EMPTY {
                break;
            }
            at += 2;
        }
        // An object without the field takes as long as two fields.
        self.memory.add_work(1 + at / 2);
        if is_found { Ok(at + 1) } else { Err(at) }
    }

    /// Where the value of a field of the object itself is. No two of its keys are the same, so looking at them all is never
    /// too much.
    pub fn field(&self, object: u16, key: Value) -> Option<usize> {
        self.find_field(object, &mut self.search(key)).ok()
    }

    fn fields(&self, object: u16) -> usize {
        self.find_field(object, &mut self.search(Value::EMPTY)).map_or_else(|end| end, |empty| empty - 1) / 2
    }

    pub fn set_field(&mut self, object: u16, key: Value, value: Value) -> Result<(), Raised> {
        let at = match self.find_field(object, &mut self.search(key)) {
            Ok(at) => {
                self.memory.set(object, at, value);
                return Ok(());
            }
            Err(at) => at,
        };
        let words = self.memory.words(object);
        if at >= words {
            self.memory.resize(object, words + 2, 2 + words / 8 * 2)?;
        }
        self.memory.set(object, at, key);
        self.memory.set(object, at + 1, value);
        Ok(())
    }

    pub fn host_member(&mut self, class: u8, key: Value) -> Result<Option<Value>, Raised> {
        let Some((item, member)) = self.text(key).and_then(|name| self.names.find(class, name)) else {
            return Ok(None);
        };
        Ok(Some(match member {
            Member::Function => Value::host(class, item),
            Member::Number(number) => self.new_number(number)?,
            Member::Text(text) => self.new_text(text.as_bytes())?,
        }))
    }

    /// The number that the host gave to an object of one of its classes, or to one that has such an object for a parent.
    pub fn handle(&self, mut object: Value, class: u8) -> Option<u32> {
        loop {
            let block = self.block_of(object, Shape::Object)?;
            if let Some(at) = self.field(block, Value::class(class))
                && let Tag::Handle(handle) = self.memory.get(block, at).tag()
            {
                return Some(handle);
            }
            object = self.memory.get(block, 0);
        }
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
                native(&METHODS).ok_or_else(|| self.no_member(key))
            }
            Kind::Number => native(&[Word::ToString]).ok_or_else(|| self.no_member(key)),
            Kind::Function | Kind::Foreign => native(&[Word::Apply]).ok_or_else(|| self.no_member(key)),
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
                let found = extra.and_then(|extra| Some(self.memory.get(extra, self.field(extra, key)?)));
                Ok(found.unwrap_or(Value::UNDEFINED))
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

    fn get_field(&mut self, mut object: Value, key: Value) -> Result<Value, Raised> {
        let global = self.memory.root(Root::Global);
        if object == global && self.field(global.as_block().unwrap_or_default(), key).is_none() {
            let found = match self.get_top(key)? {
                Some(value) => Some(value),
                None => self.global(key)?,
            };
            return Ok(found.unwrap_or(Value::UNDEFINED));
        }
        let mut search = self.search(key);
        loop {
            match object.tag() {
                Tag::Block(block) => {
                    let found = self.find_field(block, &mut search);
                    self.check(&search)?;
                    if let Ok(at) = found {
                        return Ok(self.memory.get(block, at));
                    }
                    object = self.memory.get(block, 0);
                    if key == Value::known(Word::Parent) && object.as_block().is_some() {
                        return Ok(object);
                    }
                }
                Tag::Class(class) => return Ok(self.host_member(class, key)?.unwrap_or(Value::UNDEFINED)),
                Tag::Native(Word::Object) => {
                    return Ok(match key.tag() {
                        Tag::Known(word @ (Word::Create | Word::DefineProperty)) => Value::native(word),
                        _ => Value::UNDEFINED,
                    });
                }
                _ => return Ok(Value::UNDEFINED),
            }
        }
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
                if self.memory.get(block, 1) == Value::EMPTY {
                    let extra = self.new_object(Value::NULL)?;
                    self.memory.set(block, 1, extra);
                }
                let extra = self.memory.get(block, 1).as_block().unwrap_or_default();
                self.set_field(extra, key, value)
            }
            Shape::View => {
                self.write_element(block, index.ok_or_else(|| self.memory.raise(Fault::NotWritable))?, value)
            }
            _ => Err(self.memory.raise(Fault::NotWritable)),
        }
    }

    /// An object that is its own parent would be searched without an end.
    fn set_parent(&mut self, object: u16, parent: Value) -> Result<(), Raised> {
        let mut above = parent;
        while let Some(block) = self.block_of(above, Shape::Object) {
            if block == object {
                return Err(self.memory.raise(Fault::NotWritable));
            }
            self.memory.add_work(1);
            above = self.memory.get(block, 0);
        }
        if above != Value::NULL && above != Value::UNDEFINED && !matches!(above.tag(), Tag::Class(_)) {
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
        if index >= self.array_length(Value::block(array)).unwrap_or(0) {
            self.set_array_length(array, index.saturating_add(1))?;
        }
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
        let length = self.array_length(Value::block(array)).unwrap_or(0);
        // Once for all of them, and not for each one.
        self.set_array_length(array, length + count)?;
        self.memory.add_work(count);
        for index in 0..count {
            self.memory.set(array, ARRAY_HEAD + length + index, self.memory.stack(first + index));
        }
        Ok(())
    }

    fn set_array_length(&mut self, array: u16, length: usize) -> Result<(), Raised> {
        // The memory holds fewer words than this.
        if length > u16::MAX as usize {
            return Err(self.memory.raise(Fault::Memory));
        }
        let words = self.memory.words(array);
        let old = self.array_length(Value::block(array)).unwrap_or(0);
        let needed = ARRAY_HEAD + length;
        if needed > words {
            // A list that grows a little grows again, so it gets room for the next elements.
            let spare = if needed <= words + words / 2 { words / 4 * 2 } else { 0 };
            self.memory.resize(array, needed, spare)?;
        } else if length < old {
            self.memory.clear(array, needed..ARRAY_HEAD + old);
        }
        self.memory.set(array, 0, Value::int(length as i32));
        Ok(())
    }

    /// Moves the elements from one place on to another one, for `splice`. The list has room for them.
    pub fn move_elements(&mut self, list: Value, from: usize, to: usize) -> Result<(), Raised> {
        let Some(array) = self.block_of(list, Shape::Array) else { return Err(self.memory.raise(Fault::NotWritable)) };
        let old = self.array_length(list).unwrap_or(0);
        let count = old.saturating_sub(from);
        if to > from {
            self.set_array_length(array, to + count)?;
        }
        let start = self.memory.span(array).start + ARRAY_HEAD * WORD;
        self.memory.copy(start + from * WORD..start + (from + count) * WORD, start + to * WORD);
        if to < from {
            self.set_array_length(array, to + count)?;
        }
        Ok(())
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
        self.new_number(number as f64)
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
    pub fn write_elements(&mut self, buffer: u16, size: usize, array: u16, count: usize) {
        let from = self.memory.span(array).start / WORD + ARRAY_HEAD;
        let mut to = self.memory.span(buffer).start;
        self.memory.add_work(2 * count);
        for index in from..from + count {
            // Nothing moves here, so the elements are read from where they are.
            for byte in self.whole(self.memory.value(index)).to_le_bytes().into_iter().take(size) {
                self.memory.set_byte(to, byte);
                to += 1;
            }
        }
    }

    /// What a view keeps of a value.
    fn whole(&self, value: Value) -> i64 {
        match (value.as_int(), value.as_block()) {
            (Some(number), _) => number as i64,
            (_, Some(block)) => self.memory.number(block).map_or(0, number::whole),
            _ => (value == Value::TRUE) as i64,
        }
    }

    // Walking over keys, from the newest to the oldest one: first the fields, and then the elements of a list or the
    // parent of an object. The number of fields that are left is in the upper half of the cursor, and the rest below.

    pub fn first_key(&self, value: Value) -> Option<Value> {
        let (fields, rest) = match self.kind(value) {
            Kind::Array => (self.memory.get(value.as_block()?, 1).as_block(), self.array_length(value)?),
            Kind::Object => (value.as_block(), 1),
            _ => return None,
        };
        let fields = fields.map_or(0, |fields| self.fields(fields));
        Some(Value::int((fields as i32) << 16 | rest as i32))
    }

    /// The key, what is there, and the cursor for the one after it.
    pub fn next_key(&self, value: Value, cursor: Value) -> Option<(Value, Value, Value)> {
        let cursor = cursor.as_int()?;
        let (mut fields, mut rest) = ((cursor >> 16 & 0x7fff) as usize, (cursor & 0xffff) as usize);
        let block = value.as_block()?;
        let is_array = self.memory.shape(block) == Shape::Array;
        let holder = if is_array { self.memory.get(block, 1).as_block() } else { Some(block) };
        loop {
            self.memory.add_work(1);
            let (key, value) = if fields > 0 {
                fields -= 1;
                let at = OBJECT_HEAD + 2 * fields;
                (self.memory.get(holder?, at), self.memory.get(holder?, at + 1))
            } else if rest > 0 {
                rest -= 1;
                if is_array {
                    (Value::int(rest as i32), self.memory.get(block, ARRAY_HEAD + rest))
                } else {
                    (Value::known(Word::Parent), self.memory.get(block, 0))
                }
            } else {
                return None;
            };
            let is_parent = !is_array && fields == 0 && rest == 0 && key == Value::known(Word::Parent);
            let is_there = value != Value::EMPTY && !matches!(key.tag(), Tag::Class(_));
            if is_there && (!is_parent || value.as_block().is_some()) {
                return Some((key, value, Value::int((fields as i32) << 16 | rest as i32)));
            }
        }
    }
}
