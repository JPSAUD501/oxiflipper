// SPDX-License-Identifier: GPL-3.0-only

//! Objects, lists and buffers: how they are laid out in blocks, and how a script reads and writes what is in them.
//!
//! Whatever is as long as a script wants it is a [task](crate::task), which can go on in another turn. So is whatever makes
//! something new, because there can be no room for it.

use core::ops::Range;

use crate::door::Member;
use crate::fault::{Fault, Missing, Raised};
use crate::library::Part;
use crate::machine::Machine;
use crate::memory::{OBJECT_HEAD, Root, Shape};
use crate::number::{self, Digits};
use crate::value::{Kind, Tag, Value};
use crate::word::Word;

/// A key that is looked for.
pub(crate) struct Search {
    key: Value,
    /// Where the key is, when it is a text that can be in the memory twice. Nothing moves during a search.
    text: Option<Range<usize>>,
}

/// The elements and the fields that a loop over the keys goes through: those that were there when it began.
#[derive(Clone, Copy)]
pub(crate) struct Walked {
    pub elements: usize,
    pub fields: usize,
}

impl Walked {
    pub const ALL: Self = Self { elements: usize::MAX, fields: usize::MAX };
}

/// An object, and how many of its fields are looked at.
type Fields = Option<(u16, usize)>;

/// The words of an array before its elements.
const ARRAY_HEAD: usize = 2;
/// Where the object for the fields of a function is.
const FUNCTION_FIELDS: usize = 3;
pub(crate) const FUNCTION_WORDS: usize = 4;
const WORD: usize = crate::memory::WORD;
/// The keys that are whole numbers are behind the task that looks for the next one.
const IS_THROUGH: Value = Value::NULL;
/// What gives a value itself, or its text.
const ITSELF: [Word; 3] = [Word::ToString, Word::ToLocaleString, Word::ValueOf];
/// The key of a field that is not there any more. No script can name it.
const DELETED: Value = Value::native(Word::Undefined);
/// The fields or elements that are looked at in one piece.
pub(crate) const PIECE: usize = 32;

/// The elements of a view: their bytes, and whether they have a sign.
fn element_of(detail: u8) -> (usize, bool) {
    ((detail & 7) as usize, detail & 8 != 0)
}

impl Machine<'_> {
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
        match (self.kind(value), value.tag()) {
            (Kind::Undefined, _) => Word::Undefined,
            (Kind::Boolean, _) => Word::Boolean,
            (Kind::Number, _) => Word::Number,
            (Kind::Text, _) => Word::String,
            (Kind::Function, _) | (_, Tag::Native(_) | Tag::Host(..)) => Word::Function,
            _ => Word::ObjectType,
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
        // The bits also tell -0 from 0.
        if Value::fits(whole) && (whole as f64).to_bits() == number.to_bits() {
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
    /// engine knows is its word. Any other text is one of letters.
    pub fn key(&mut self, value: Value) -> Result<Value, Raised> {
        if matches!(value.tag(), Tag::Int(_) | Tag::Known(_)) {
            return Ok(value);
        }
        if self.number(value) == Some(0.0) {
            return Ok(Value::int(0));
        }
        let value = self.text_from(value)?;
        let value = self.as_letters(value)?;
        let text = self.text(value).unwrap_or_default();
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

    /// Starts to look for a key that [`Self::key`] gave.
    pub fn search(&self, key: Value) -> Search {
        Search { key, text: Some(self.text_span(key)).filter(|span| !span.is_empty()) }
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
            Some(number) => self.new_text(Digits::whole(number as i64).text()),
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
        let at = if at + 2 > words { self.pack(object, at)? } else { at };
        self.memory.grow(object, at + 2, 2 + words / 8 * 2)?;
        self.memory.set(object, at, key);
        self.memory.set(object, at + 1, value);
        Ok(())
    }

    /// Moves the fields of an object, which end somewhere, to the places of those that were deleted, and says where they
    /// end now. A loop over the keys that has passed some of these places passes as many others.
    fn pack(&mut self, object: u16, end: usize) -> Result<usize, Raised> {
        let kept = match self.memory.task.finished() {
            Some(kept) => kept,
            None => {
                let mut to = self.memory.task.started().as_int().map_or(OBJECT_HEAD, |to| to as usize);
                let mut from = self.memory.task.at().max(OBJECT_HEAD);
                while from < end {
                    let key = self.memory.get(object, from);
                    if key != DELETED {
                        if to < from {
                            self.memory.set(object, to, key);
                            self.memory.set(object, to + 1, self.memory.get(object, from + 1));
                            self.memory.set(object, from, DELETED);
                        }
                        to += 2;
                    }
                    from += 2;
                    self.memory.add_work(1);
                    self.memory.task.start(Value::int(to as i32));
                    self.memory.task.go_to(from)?;
                }
                let kept = Value::int(to as i32);
                self.memory.task.finish(kept);
                kept
            }
        };
        let kept = kept.as_int().map_or(end, |kept| kept as usize);
        self.memory.clear(object, kept..end)?;
        Ok(kept)
    }

    /// `delete value[key]`. The place of a field stays for a while, so that a loop over the keys goes on where it was.
    pub fn delete(&mut self, value: Value, key: Value) -> Result<(), Raised> {
        let index = key.as_int().and_then(|index| usize::try_from(index).ok());
        let word = |word| key == Value::known(word);
        let (at, is_fixed) = match self.kind(value) {
            Kind::Undefined | Kind::Null => return Err(self.no_member(key)),
            Kind::Array => {
                if let Some(index) = index {
                    self.clear_element(value, index);
                    return Ok(());
                }
                (Some(1), word(Word::Length))
            }
            Kind::Function => (Some(FUNCTION_FIELDS), word(Word::Prototype)),
            Kind::Text => {
                let length = self.text_length(value)?;
                (None, word(Word::Length) || index.is_some_and(|index| index < length))
            }
            Kind::View => (None, index.is_some_and(|index| self.view_element(value, index).is_some())),
            _ => (None, false),
        };
        if is_fixed {
            return Err(self.memory.raise(Fault::NotWritable));
        }
        let fields = match (value.as_block(), at) {
            (Some(block), Some(at)) => self.memory.get(block, at).as_block(),
            _ => self.block_of(value, Shape::Object),
        };
        if let Some(fields) = fields
            && let Ok(at) = self.find_field(fields, key)?
        {
            self.memory.set(fields, at - 1, DELETED);
            self.memory.set(fields, at, Value::UNDEFINED);
        }
        Ok(())
    }

    /// `key in value`, for what is an object of any kind.
    pub fn has(&mut self, value: Value, key: Value) -> Result<bool, Raised> {
        let index = key.as_int().and_then(|index| usize::try_from(index).ok());
        if let (Some(array), Some(index)) = (self.block_of(value, Shape::Array), index) {
            return Ok(index < self.array_length(value).unwrap_or(0) && !self.is_hole(array, index));
        }
        let fields = match (self.kind(value), value.as_block()) {
            (Kind::Array, Some(block)) => self.memory.get(block, 1),
            (Kind::Function, Some(block)) => self.memory.get(block, FUNCTION_FIELDS),
            _ => value,
        };
        // What has no place for it can still have it, such as a method.
        Ok(self.find_above(fields, key)?.1.is_some() || self.get(value, key)? != Value::UNDEFINED)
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
        let nothing = Value::UNDEFINED;
        match self.kind(value) {
            Kind::Text => {
                if let Some(index) = index {
                    return self.letter(value, index);
                }
                if word == Some(Word::Length) {
                    return Ok(Value::int(self.text_length(value)? as i32));
                }
                const METHODS: [Word; 6] =
                    [Word::At, Word::CharCodeAt, Word::IndexOf, Word::Slice, Word::ToUpperCase, Word::ToLowerCase];
                match native(&METHODS).or(native(&ITSELF)) {
                    Some(method) => Ok(method),
                    None => Ok(self.method(Part::Texts, key)?.unwrap_or(Value::UNDEFINED)),
                }
            }
            Kind::Number => Ok(native(&[Word::ToFixed, Word::ToPrecision, Word::ToExponential])
                .or(native(&ITSELF))
                .unwrap_or(nothing)),
            Kind::Boolean => Ok(native(&ITSELF).unwrap_or(nothing)),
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
                    None => Ok(native(&ITSELF).unwrap_or(nothing)),
                }
            }
            Kind::Foreign => Ok(match (value.tag(), word) {
                (Tag::Handle(_), _) => nothing,
                (Tag::Native(kind), Some(Word::Prototype)) if kind.is_error() => Value::prototype(kind),
                (Tag::Native(kind), Some(Word::Name)) => Value::known(kind),
                (Tag::Native(Word::Array), Some(Word::IsArray)) => Value::native(Word::IsArray),
                _ => native(&[Word::Apply]).or(native(&ITSELF)).unwrap_or(nothing),
            }),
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
                _ => Ok(native(&[Word::Slice]).unwrap_or(nothing)),
            },
            Kind::View => {
                if let Some(index) = index {
                    let number = self.view_element(value, index);
                    return number.map_or(Ok(nothing), |number| self.new_whole(number));
                }
                let bytes = self.bytes(value).len();
                Ok(match word {
                    Some(Word::Buffer) => value.as_block().map_or(nothing, |view| self.memory.get(view, 0)),
                    Some(Word::ByteLength) => Value::int(bytes as i32),
                    Some(Word::Length) => Value::int(self.view_length(value) as i32),
                    _ => nothing,
                })
            }
            Kind::Object => self.get_field(value, key),
            Kind::Undefined | Kind::Null => Err(self.no_member(key)),
        }
    }

    fn own_field(&self, object: u16, key: Value) -> Result<Option<Value>, Raised> {
        Ok(self.find_field(object, key)?.ok().map(|at| self.memory.get(object, at)))
    }

    fn get_field(&mut self, object: Value, key: Value) -> Result<Value, Raised> {
        if let Some(block) = object.as_block().filter(|_| object == self.memory.root(Root::Global)) {
            if let Some(value) = self.own_field(block, key)? {
                return Ok(value);
            }
            if let Some(value) = self.get_top(key)? {
                return Ok(value);
            }
            return Ok(self.global(key)?.unwrap_or(Value::UNDEFINED));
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
            Shape::Object if target == self.memory.root(Root::Global) && self.put_top(key, value)? => Ok(()),
            Shape::Object => self.set_field(block, key, value),
            Shape::Array => {
                if let Some(index) = index {
                    return self.set_element(block, index, value);
                }
                if key == Value::known(Word::Length) {
                    let number = if self.is_plain(value) { self.to_number(value)? } else { f64::NAN };
                    let length = number::whole(number);
                    return match usize::try_from(length) {
                        Ok(whole) if length as f64 == number => self.set_array_length(block, whole),
                        _ => Err(self.unknown(key, Fault::BadField)),
                    };
                }
                self.set_field_of(block, 1, key, value)
            }
            Shape::Function => self.set_field_of(block, FUNCTION_FIELDS, key, value),
            // One that is not there takes no value, and says nothing.
            Shape::View if key.as_int().is_some() || !self.to_number(key)?.is_nan() => {
                let bits = self.bits(value)?;
                if let Some(index) = index {
                    self.write_element(block, index, bits);
                }
                Ok(())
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

    fn view_length(&self, view: Value) -> usize {
        let (size, _) = element_of(self.memory.detail(view.as_block().unwrap_or_default()));
        self.bytes(view).len() / size.max(1)
    }

    /// An element of a view, if it has that.
    pub fn view_element(&self, view: Value, index: usize) -> Option<i64> {
        let (size, signed) = element_of(self.memory.detail(view.as_block()?));
        Some(match *self.bytes(view).get(index.checked_mul(size)?..)?.get(..size)? {
            [a] if signed => a as i8 as i64,
            [a] => a as i64,
            [a, b] if signed => i16::from_le_bytes([a, b]) as i64,
            [a, b] => u16::from_le_bytes([a, b]) as i64,
            [a, b, c, d] if signed => i32::from_le_bytes([a, b, c, d]) as i64,
            [a, b, c, d] => u32::from_le_bytes([a, b, c, d]) as i64,
            _ => return None,
        })
    }

    /// Writes an element of a view, if it has that.
    fn write_element(&mut self, view: u16, index: usize, bits: u32) {
        let (size, _) = element_of(self.memory.detail(view));
        let Some(buffer) = self.memory.get(view, 0).as_block() else { return };
        let place = index.checked_mul(size).and_then(|at| self.memory.bytes_mut(buffer).get_mut(at..at + size));
        if let Some(place) = place {
            place.copy_from_slice(bits.to_le_bytes().get(..size).unwrap_or_default());
        }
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
                let value = self.memory.value(from + index);
                let bits = match (value.as_int(), self.kind(value)) {
                    (Some(number), _) => number as u32,
                    (_, Kind::Number | Kind::Boolean | Kind::Null | Kind::Undefined) => self.bits(value)?,
                    // It would take a task of its own.
                    _ => return Err(self.memory.raise(Fault::Unsupported(Missing::NotYet))),
                };
                for byte in bits.to_le_bytes().into_iter().take(size) {
                    self.memory.set_byte(to, byte);
                    to += 1;
                }
            }
        }
        Ok(())
    }

    /// The bits of a plain value that a view keeps, and that an operation on bits sees.
    pub fn bits(&self, value: Value) -> Result<u32, Raised> {
        Ok(match value.as_int() {
            Some(number) => number as u32,
            None if self.is_plain(value) => number::low_bits(self.to_number(value)?),
            None => 0,
        })
    }

    // Walking over keys: first those that are whole numbers, by their size, and then the others, from the oldest one on. A
    // cursor from 1 on is among the others: it is the place of the next one, counted from 1. Before that it says from which
    // number on they are still to come, as a negative one.

    fn fields_of(&self, value: Value) -> Option<u16> {
        match (self.kind(value), value.as_block()) {
            (Kind::Array, Some(block)) => self.memory.get(block, 1).as_block(),
            (Kind::Function, Some(block)) => self.memory.get(block, FUNCTION_FIELDS).as_block(),
            (Kind::Object, block) => block,
            _ => None,
        }
    }

    /// How many elements and fields there are now.
    pub fn walked(&self, value: Value) -> Walked {
        let fields = self.fields_of(value).map_or(&[][..], |fields| self.memory.values(fields));
        let (fields, _) = fields.get(OBJECT_HEAD..).unwrap_or_default().as_chunks::<2>();
        Walked {
            elements: self.array_length(value).unwrap_or(0),
            fields: fields.partition_point(|field| Value::from_word(field[0]) != Value::EMPTY),
        }
    }

    /// The next key, what is there, and the cursor for the one after it. The first cursor is 0. A value without keys has
    /// none, and is no error. What came after so many of them is left out.
    pub fn next_key(
        &self,
        value: Value,
        cursor: Value,
        walked: Walked,
    ) -> Result<Option<(Value, Value, Value)>, Raised> {
        let kind = self.kind(value);
        let block = self.fields_of(value);
        let fields = block.map(|block| (block, walked.fields));
        let elements = match kind {
            Kind::Array => self.array_length(value).map(|length| length.min(walked.elements)),
            Kind::Text => Some(self.text_length(value)?),
            Kind::View => Some(self.view_length(value)),
            _ => None,
        };
        let cursor = cursor.as_int().unwrap_or(0);
        let found = self.memory.task.once(|| {
            let found = match (self.memory.task.started(), elements) {
                (IS_THROUGH, _) => None,
                _ if cursor > 0 => None,
                (_, Some(count)) => self.next_element(value, cursor.unsigned_abs() as usize, count)?,
                _ => self.next_number(fields, -cursor)?,
            };
            if let Some(found) = found {
                return Ok(Value::int(-1 - found));
            }
            if self.memory.task.started() != IS_THROUGH {
                self.memory.task.go_on_with(IS_THROUGH)?;
            }
            self.next_name(value, fields, cursor.max(1) as usize - 1)
        })?;
        Ok(match (found.as_int(), block) {
            (None, _) => None,
            (Some(place @ 1..), Some(fields)) => {
                let at = OBJECT_HEAD + 2 * (place as usize - 1);
                Some((self.memory.get(fields, at), self.memory.get(fields, at + 1), Value::int(place + 1)))
            }
            (Some(number), _) => {
                let key = Value::int(-1 - number);
                let there = match (kind, block) {
                    (Kind::Array, _) => self.element(value, (-1 - number) as usize),
                    (Kind::Object, Some(fields)) => self.own_field(fields, key)?.unwrap_or(Value::UNDEFINED),
                    _ => Value::UNDEFINED,
                };
                Some((key, there, found))
            }
        })
    }

    /// The first element from a place on that is there.
    fn next_element(&self, value: Value, from: usize, count: usize) -> Result<Option<i32>, Raised> {
        let array = self.block_of(value, Shape::Array);
        let mut index = from.max(self.memory.task.at());
        while index < count {
            if array.is_none_or(|array| !self.is_hole(array, index)) {
                return Ok(Some(index as i32));
            }
            index += 1;
            self.memory.add_work(1);
            self.memory.task.go_to(index)?;
        }
        Ok(None)
    }

    /// The smallest key of an object that is a whole number and no less than this one.
    fn next_number(&self, fields: Fields, least: i32) -> Result<Option<i32>, Raised> {
        let task = &self.memory.task;
        let mut found = task.started().as_int();
        let mut index = task.at();
        while let Some(key) = self.key_at(fields, index) {
            if let Some(number) = key.as_int().filter(|number| *number >= least) {
                found = Some(found.map_or(number, |found| found.min(number)));
                task.start(Value::int(found.unwrap_or(number)));
            }
            index += 1;
            self.memory.add_work(1);
            task.go_to(index)?;
        }
        Ok(found)
    }

    /// The place, counted from 1, of the first of the other keys from one on.
    fn next_name(&self, value: Value, fields: Fields, from: usize) -> Result<Value, Raised> {
        let is_error = self.trace_of(value).is_some();
        let is_function = self.kind(value) == Kind::Function;
        let mut index = from.max(self.memory.task.at());
        while let Some(key) = self.key_at(fields, index) {
            let is_hidden = match key.tag() {
                Tag::Class(_) | Tag::Native(_) => true,
                Tag::Int(number) => number >= 0,
                Tag::Known(Word::Message | Word::Cause | Word::Errors) => is_error,
                Tag::Known(Word::Prototype) => is_function,
                _ => false,
            };
            index += 1;
            if !is_hidden {
                return Ok(Value::int(index as i32));
            }
            self.memory.add_work(1);
            self.memory.task.go_to(index)?;
        }
        Ok(Value::EMPTY)
    }

    /// The key of a field, by its place.
    fn key_at(&self, fields: Fields, index: usize) -> Option<Value> {
        let (fields, _) = fields.filter(|(_, end)| index < *end)?;
        let key = self.memory.values(fields).get(OBJECT_HEAD + 2 * index)?;
        Some(Value::from_word(*key)).filter(|key| *key != Value::EMPTY)
    }
}
