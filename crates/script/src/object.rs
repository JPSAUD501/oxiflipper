// SPDX-License-Identifier: GPL-3.0-only

//! Objects, lists and buffers: how they are laid out in blocks, and how a script reads and writes what is in them.
//!
//! Every value has a parent, and what it does not have itself is looked for there. The prototypes of the engine are no
//! objects in the memory but [tables](Machine::members), so a script does not pay for them. What a script puts on one of
//! them, or on a function of the engine, goes to an object beside it, which it gets then.
//!
//! A field is its key and its value. One that is not plain has a [`Shape::Slot`] in the place of the value.
//!
//! Whatever is as long as a script wants it is a [task](crate::task), which can go on in another turn. So is whatever makes
//! something new, because there can be no room for it.

use core::ops::Range;

use crate::code::{Function, GETTER, SETTER, UNDEFINED_NAME, name_value};
use crate::door::Member;
use crate::fault::{Fault, Missing, Raised};
use crate::iteration::Help;
use crate::library::Part;
use crate::machine::{BOUND_HEAD, Machine};
use crate::memory::{OBJECT_HEAD, Root, Shape};
use crate::number::{self, Digits};
use crate::value::{Kind, Spot, Tag, Value};
use crate::view;
use crate::word::Word;

/// A key that is looked for.
pub(crate) struct Search {
    key: Value,
    /// Where the key is, when it is a text that can be in the memory twice. Nothing moves during a search.
    text: Option<Range<usize>>,
}

/// Where a key was found.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Found {
    Nowhere,
    /// The object with the field, or the list, and where the value is there.
    Field(u16, usize),
    /// What has it, or can have it, and not in a field: see [`Machine::member`].
    Member(Value),
}

/// What a field lets be done, as the detail of its slot says it.
pub(crate) struct Lets;

impl Lets {
    pub const WRITE: u8 = 1;
    /// It is there for a loop over the keys.
    pub const SHOW: u8 = 2;
    /// It can be deleted, and be made into another one.
    pub const CHANGE: u8 = 4;
    /// It has a getter and a setter instead of a value.
    pub const ACCESSOR: u8 = 8;

    pub const ALL: u8 = Self::WRITE | Self::SHOW | Self::CHANGE;
    /// What a method of a class lets.
    pub const HIDDEN: u8 = Self::WRITE | Self::CHANGE;
}

/// What a symbol is, as its detail says.
pub(crate) struct Symbol;

impl Symbol {
    /// The key of a `#name`. No script ever has it.
    pub const PRIVATE: u8 = 1;
    /// `Symbol.for` made it.
    pub const SHARED: u8 = 2;
}

/// What a function is, as its detail says.
pub(crate) struct Kin;

impl Kin {
    /// Its third word is the object whose method it is, or [`Value::EMPTY`].
    pub const PLAIN: u8 = 0;
    /// Its third word is `this`.
    pub const ARROW: u8 = 1;
    /// `bind` made it. It has the function, a list with its name, its length and the first arguments, and `this`.
    pub const BOUND: u8 = 2;
    /// The same of something that `new` takes.
    pub const BOUND_MAKER: u8 = 3;
}

/// A field as `Object.getOwnPropertyDescriptor` sees it.
#[derive(Clone, Copy)]
pub(crate) struct Own {
    /// Or the getter.
    pub value: Value,
    pub setter: Value,
    pub lets: u8,
}

/// Which keys a loop goes through. Without any of these, the ones that `Object.keys` gives.
pub(crate) struct Keys;

impl Keys {
    /// Those of the parents too.
    pub const ABOVE: u8 = 1;
    /// Also those that are hidden.
    pub const HIDDEN: u8 = 2;
    /// The symbols instead of the texts.
    pub const SYMBOLS: u8 = 4;
}

/// The elements and the fields that a loop over the keys goes through: those that were there when it began.
#[derive(Clone, Copy)]
pub(crate) struct Walked {
    pub elements: usize,
    pub fields: usize,
    pub keys: u8,
}

impl Walked {
    pub const ALL: Self = Self { elements: usize::MAX, fields: usize::MAX, keys: 0 };
}

/// An object, how many of its fields are looked at, and which.
type Fields = Option<(u16, usize, u8)>;

/// The words of an array before its elements.
pub(crate) const ARRAY_HEAD: usize = 2;
/// Where the object for the fields of a list, of a view and of what is in a box is.
const EXTRA: usize = 1;
/// Where that of a function is.
pub(crate) const FUNCTION_FIELDS: usize = 3;
pub(crate) const FUNCTION_WORDS: usize = 4;
/// The object whose method it is: see [`Kin::PLAIN`].
pub(crate) const FUNCTION_HOME: usize = 2;
/// Where the [kind](Function) of a function and its `length` are in its code.
pub(crate) const BODY_KIND: usize = 3;
const BODY_LENGTH: usize = 4;
/// Where the prototype of a class is among those, in a slot, and the function that makes the fields of its objects, which
/// is under a key that no script can name.
const CLASS_PROTOTYPE: usize = OBJECT_HEAD + 1;
const CLASS_MAKER: usize = OBJECT_HEAD + 3;
const MAKER: Value = Value::native(Word::Prototype);
/// `global`: the object that is `globalThis`, which also has the names at the top of the files for fields.
const GLOBAL: Value = Value::prototype(Word::Global);
const WORD: usize = crate::memory::WORD;
/// The keys that are whole numbers are behind the task that looks for the next one.
const IS_THROUGH: Value = Value::NULL;
/// The key of a field that is not there any more. No script can name it.
pub(crate) const DELETED: Value = Value::native(Word::Undefined);
/// The fields or elements that are looked at in one piece.
pub(crate) const PIECE: usize = 32;
/// The cursor of a loop over the keys for the first one that is in no field.
const MEMBERS: i32 = 1 << 20;
/// What such a loop has behind its cursor and the two numbers of [`Walked`].
const WALK_ORIGIN: usize = 3;
const WALK_HOLDER: usize = 4;
const WALK_KEYS: usize = 5;
/// The things above a value that could have had a key, and did not. After so many it is not looked for any more.
const MOST_HOLDERS: usize = 4;

/// Where a block of a shape has the object for its fields, if it can have one and is none itself.
fn extra_place(shape: Shape) -> Option<usize> {
    match shape {
        Shape::Array | Shape::Boxed | Shape::View | Shape::Table => Some(EXTRA),
        Shape::Buffer => Some(0),
        Shape::Function => Some(FUNCTION_FIELDS),
        _ => None,
    }
}

/// The `length` of a function of the engine.
fn native_length(word: Word) -> i32 {
    match word {
        Word::ToString
        | Word::ToLocaleString
        | Word::ValueOf
        | Word::ToUpperCase
        | Word::ToLowerCase
        | Word::Clear
        | Word::Random
        | Word::Keys
        | Word::Symbol
        | Word::TypedArray => 0,
        Word::Slice | Word::Splice | Word::Set | Word::Apply | Word::ParseInt | Word::AggregateError => 2,
        Word::Max | Word::Min => 2,
        word if word.table().is_some() => 0,
        word if word.is_typed() => 3,
        _ => 1,
    }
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
            Tag::Class(_) | Tag::Prototype(_) => Kind::Object,
            Tag::Native(_) | Tag::Host(..) | Tag::Handle(_) => Kind::Foreign,
            Tag::Symbol(_) => Kind::Symbol,
            Tag::Function(_) => Kind::Function,
            Tag::Block(block) => match self.memory.shape(block) {
                Shape::Number => Kind::Number,
                Shape::Text => Kind::Text,
                Shape::Array => Kind::Array,
                Shape::Buffer => Kind::Buffer,
                Shape::View if self.view_length(value).is_some() => Kind::View,
                Shape::Function => Kind::Function,
                Shape::Symbol => Kind::Symbol,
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
            (Kind::Symbol, _) => Word::SymbolType,
            (Kind::Function, _) | (_, Tag::Native(_) | Tag::Host(..)) => Word::Function,
            _ => Word::ObjectType,
        }
    }

    /// Whether a script can call it.
    pub fn is_function(&self, value: Value) -> bool {
        self.type_word(value) == Word::Function
    }

    /// Whether it is of a module of the firmware.
    pub fn is_of_the_host(&self, value: Value) -> bool {
        matches!(value.tag(), Tag::Class(_) | Tag::Host(..) | Tag::Handle(_))
    }

    /// What makes the values of the same kind, such as `Array`.
    pub fn maker(&self, value: Value) -> Word {
        match (self.kind(value), value.as_block()) {
            (Kind::Number, _) => Word::ToNumber,
            (Kind::Text, _) => Word::ToText,
            (Kind::Boolean, _) => Word::ToBoolean,
            (Kind::Symbol, _) => Word::Symbol,
            (Kind::Array, _) => Word::Array,
            (Kind::Function | Kind::Foreign, _) => Word::FunctionType,
            (Kind::Buffer, _) => Word::ArrayBuffer,
            (_, Some(block)) => match self.memory.shape(block) {
                Shape::Boxed if self.memory.detail(block) == 0 => self.maker(self.memory.get(block, 0)),
                Shape::View => Word::from_index(Word::Uint8Array as u32 + self.memory.detail(block) as u32),
                Shape::Table => Word::from_index(Word::MapType as u32 + self.memory.detail(block) as u32),
                _ => Word::Object,
            },
            _ => Word::Object,
        }
    }

    /// What is in a box, and any other value itself.
    pub fn unboxed(&self, value: Value) -> Value {
        let boxed = self.block_of(value, Shape::Boxed).filter(|boxed| self.memory.detail(*boxed) == 0);
        boxed.map_or(value, |boxed| self.memory.get(boxed, 0))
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

    /// An object with this in it.
    pub fn new_boxed(&mut self, value: Value) -> Result<Value, Raised> {
        let block = self.memory.allocate(Shape::Boxed, 2 * WORD)?;
        self.memory.set(block, 0, value);
        Ok(Value::block(block))
    }

    pub fn new_symbol(&mut self, description: Value, detail: u8) -> Result<Value, Raised> {
        let block = self.memory.allocate(Shape::Symbol, WORD)?;
        self.memory.set(block, 0, description);
        self.memory.set_detail(block, detail);
        Ok(Value::block(block))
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
        self.copy_elements(list, part, block, 0)?;
        Ok(Value::block(block))
    }

    fn copy_elements(&mut self, list: u16, part: Range<usize>, to: u16, at: usize) -> Result<(), Raised> {
        while let Some(piece) = self.memory.task.piece(part.len(), PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                self.memory.set(to, ARRAY_HEAD + at + index, self.element_at(list, part.start + index));
            }
        }
        Ok(())
    }

    pub fn new_buffer(&mut self, bytes: usize) -> Result<Value, Raised> {
        self.memory.allocate(Shape::Buffer, WORD + bytes).map(Value::block)
    }

    // Keys.

    /// What a field is found by. A key that is a whole number is that number, and so is its text, and a text that the
    /// engine knows is its word. Any other text is one of letters.
    pub fn key(&mut self, value: Value) -> Result<Value, Raised> {
        if matches!(value.tag(), Tag::Int(_) | Tag::Known(_)) || self.kind(value) == Kind::Symbol {
            return Ok(value);
        }
        if self.number(value) == Some(0.0) {
            return Ok(Value::int(0));
        }
        let value = self.text_from(value)?;
        let value = self.as_letters(value)?;
        Ok(self.key_in(value))
    }

    /// The same for a text of letters.
    pub fn key_in(&self, value: Value) -> Value {
        let text = self.text(value).unwrap_or_default();
        let (negative, digits) = match text {
            [b'-', digits @ ..] => (true, digits),
            _ => (false, text),
        };
        match digits {
            [b'0'] if !negative => return Value::int(0),
            [b'1'..=b'9', ..] if digits.len() <= 10 && digits.iter().all(u8::is_ascii_digit) => {
                let number = digits.iter().fold(0i64, |number, digit| number * 10 + (digit - b'0') as i64);
                let number = if negative { -number } else { number };
                if Value::fits(number) {
                    return Value::int(number as i32);
                }
            }
            _ => {}
        }
        // A text of the code was looked up when it was read.
        match value.tag() {
            Tag::Block(_) => Word::find(text).map_or(value, Value::known),
            _ => value,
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

    /// Where the value of a field of the object itself is.
    pub fn find_field(&self, object: u16, key: Value) -> Result<Option<usize>, Raised> {
        let found = self.memory.task.once(|| {
            let (index, is_there) = self.look_in(object, &self.search(key))?;
            Ok(if is_there { Value::int(index as i32) } else { Value::NULL })
        })?;
        Ok(found.as_int().map(|index| OBJECT_HEAD + 2 * index as usize + 1))
    }

    /// The object with the fields of a value, if it has one.
    pub fn fields_of(&self, value: Value) -> Option<u16> {
        match value.as_block() {
            Some(block) if self.memory.shape(block) == Shape::Object => Some(block),
            Some(block) => self.memory.get(block, extra_place(self.memory.shape(block))?).as_block(),
            None if value == GLOBAL => self.memory.root(Root::Global).as_block(),
            None => self.changed(value),
        }
    }

    /// The object with what the script put on something of the engine.
    fn changed(&self, value: Value) -> Option<u16> {
        let changed = self.memory.root(Root::Changed).as_block()?;
        let (fields, _) = self.memory.values(changed).get(OBJECT_HEAD..)?.as_chunks::<2>();
        self.memory.add_work(fields.len() / 8);
        fields
            .iter()
            .find(|field| Value::from_word(field[0]) == value)
            .and_then(|field| Value::from_word(field[1]).as_block())
    }

    /// The same, which is made if there is none. The step begins again after that.
    fn make_fields(&mut self, value: Value) -> Result<u16, Raised> {
        if let Some(fields) = self.fields_of(value) {
            return Ok(fields);
        }
        let at = match value.as_block() {
            Some(block) => extra_place(self.memory.shape(block)),
            None => matches!(value.tag(), Tag::Native(_) | Tag::Prototype(_) | Tag::Function(_)).then_some(0),
        };
        let Some(at) = at else { return Err(self.memory.raise(Fault::NotWritable)) };
        let fields = self.new_object(self.parent_of(value))?;
        match value.as_block() {
            Some(block) => self.memory.set(block, at, fields),
            None => {
                let changed = self.root_object(Root::Changed)?;
                self.add_field(changed, value, fields)?;
            }
        }
        self.memory.task.start_over()?;
        Ok(fields.as_block().unwrap_or_default())
    }

    /// An object that is a root, and is made when it is needed first.
    pub fn root_object(&mut self, root: Root) -> Result<u16, Raised> {
        if self.memory.root(root) == Value::UNDEFINED {
            let object = self.new_object(Value::NULL)?;
            self.memory.set_root(root, object);
            self.memory.task.start_over()?;
        }
        Ok(self.memory.root(root).as_block().unwrap_or_default())
    }

    /// How closed an object of any kind is: see [`level`](crate::memory::Memory::level).
    pub fn level(&self, value: Value) -> u8 {
        self.fields_of(value).map_or(0, |fields| self.memory.level(fields))
    }

    pub fn close(&mut self, value: Value, level: u8) -> Result<(), Raised> {
        let fields = self.make_fields(value)?;
        self.memory.raise_level(fields, level);
        Ok(())
    }

    /// It is an error if an object takes nothing new.
    fn expect_open(&self, value: Value) -> Result<(), Raised> {
        if self.level(value) > 0 { Err(self.memory.raise(Fault::NotWritable)) } else { Ok(()) }
    }

    /// What a value has for a parent, or `null`.
    pub fn parent_of(&self, value: Value) -> Value {
        if let Some(fields) = self.fields_of(value) {
            return self.memory.get(fields, 0);
        }
        match value.tag() {
            Tag::Native(kind) if kind.is_error() && kind != Word::Error => Value::native(Word::Error),
            Tag::Prototype(kind) if kind.is_error() && kind != Word::Error => Value::prototype(Word::Error),
            Tag::Prototype(Word::Generator) => Value::prototype(Word::IteratorType),
            Tag::Prototype(Word::Object) => Value::NULL,
            Tag::Native(kind) if kind.is_typed() => Value::native(Word::TypedArray),
            Tag::Prototype(kind) if kind.is_typed() => Value::prototype(Word::TypedArray),
            _ => Value::prototype(self.maker(value)),
        }
    }

    pub fn set_parent(&mut self, value: Value, parent: Value) -> Result<(), Raised> {
        let fields = self.make_fields(value)?;
        self.memory.set(fields, 0, parent);
        Ok(())
    }

    /// Gives something that the engine just made the parent that a class of the script has for it.
    pub fn adopt(&mut self, value: Value, parent: Value) -> Result<(), Raised> {
        let Some(block) = value.as_block() else { return Ok(()) };
        if self.memory.shape(block) == Shape::Object {
            self.memory.set(block, 0, parent);
        } else if let Some(at) = extra_place(self.memory.shape(block)) {
            let fields = self.new_object(parent)?;
            self.memory.set(block, at, fields);
        }
        Ok(())
    }

    /// Looks for a key in a value and in what is above it. If the key belongs to something that is no field, whoever asks
    /// has to see whether it is really there, and to go on above that if it is not.
    pub fn find(&self, from: Value, key: Value) -> Result<Found, Raised> {
        if let Some(place) = self.element_place(from, key) {
            return Ok(place);
        }
        let task = &self.memory.task;
        let found = task.once(|| {
            let search = self.search(key);
            let mut holder = if task.started() == Value::EMPTY { from } else { task.started() };
            while holder != Value::NULL {
                let mut is_gone = false;
                if let Some(fields) = self.fields_of(holder) {
                    let (index, is_there) = self.look_in(fields, &search)?;
                    is_gone = is_there && self.memory.get(fields, OBJECT_HEAD + 2 * index + 1) == Value::EMPTY;
                    if is_there && !is_gone {
                        return Ok(Value::int(((fields as u32) << 15 | index as u32) as i32));
                    }
                }
                self.memory.add_work(1);
                if !is_gone && self.can_have(holder, key) {
                    return Ok(holder);
                }
                holder = self.parent_of(holder);
                task.go_on_with(holder)?;
            }
            Ok(holder)
        })?;
        Ok(match found.as_int() {
            Some(place) => Found::Field((place as u32 >> 15) as u16, OBJECT_HEAD + 2 * (place as usize & 0x7fff) + 1),
            None if found == Value::NULL => Found::Nowhere,
            None => Found::Member(found),
        })
    }

    /// Where an element that a list has is.
    fn element_place(&self, value: Value, key: Value) -> Option<Found> {
        let index = usize::try_from(key.as_int()?).ok()?;
        let array = self.block_of(value, Shape::Array)?;
        let is_there = index < self.array_length(value)? && !self.is_hole(array, index);
        is_there.then_some(Found::Field(array, ARRAY_HEAD + index))
    }

    /// The same as [`Self::find`] for what the value has itself.
    pub fn find_own(&self, value: Value, key: Value) -> Result<Found, Raised> {
        if let Some(place) = self.element_place(value, key) {
            return Ok(place);
        }
        if let Some(fields) = self.fields_of(value)
            && let Some(at) = self.find_field(fields, key)?
        {
            let is_there = self.memory.get(fields, at) != Value::EMPTY;
            return Ok(if is_there { Found::Field(fields, at) } else { Found::Nowhere });
        }
        Ok(if self.can_have(value, key) { Found::Member(value) } else { Found::Nowhere })
    }

    /// What the engine has on one of its functions or prototypes, in the order in which a script sees the keys.
    pub fn members(&self, holder: Value) -> &'static [Word] {
        match (holder.tag(), self.kind(holder)) {
            (Tag::Prototype(kind), _) => match kind {
                Word::Object => &[
                    Word::Constructor,
                    Word::HasOwnProperty,
                    Word::IsPrototypeOf,
                    Word::PropertyIsEnumerable,
                    Word::ToLocaleString,
                    Word::ToString,
                    Word::ValueOf,
                ],
                Word::FunctionType => &[Word::Constructor, Word::Apply, Word::Bind, Word::Call, Word::ToString],
                Word::Array => &[Word::Constructor, Word::Entries, Word::Keys, Word::Push, Word::Splice, Word::Values],
                Word::IteratorType => &[],
                Word::Generator | Word::AsyncGenerator => &[Word::Next, Word::Return, Word::Throw],
                Word::ToText => &[
                    Word::Constructor,
                    Word::At,
                    Word::CharCodeAt,
                    Word::IndexOf,
                    Word::Slice,
                    Word::ToLowerCase,
                    Word::ToUpperCase,
                    Word::ToString,
                    Word::ValueOf,
                ],
                Word::ToNumber => &[
                    Word::Constructor,
                    Word::ToExponential,
                    Word::ToFixed,
                    Word::ToPrecision,
                    Word::ToString,
                    Word::ValueOf,
                ],
                Word::ToBoolean => &[Word::Constructor, Word::ToString, Word::ValueOf],
                Word::Symbol => &[Word::Constructor, Word::Description, Word::ToString, Word::ValueOf],
                Word::Error => &[Word::Constructor, Word::Name, Word::Message, Word::Stack, Word::ToString],
                Word::ArrayBuffer => &[Word::Constructor, Word::ByteLength, Word::Slice],
                // It is no prototype, but an object of the engine like them.
                Word::Math => &[
                    Word::Pi,
                    Word::Abs,
                    Word::Ceil,
                    Word::Floor,
                    Word::Max,
                    Word::Min,
                    Word::Random,
                    Word::Round,
                    Word::Sign,
                    Word::Sqrt,
                    Word::Trunc,
                ],
                Word::TypedArray => &[
                    Word::Constructor,
                    Word::Buffer,
                    Word::ByteLength,
                    Word::ByteOffset,
                    Word::Entries,
                    Word::Keys,
                    Word::Length,
                    Word::Values,
                ],
                Word::DataView => &[Word::Constructor, Word::Buffer, Word::ByteLength, Word::ByteOffset],
                Word::MapType => &[
                    Word::Constructor,
                    Word::Clear,
                    Word::Delete,
                    Word::Entries,
                    Word::Get,
                    Word::Has,
                    Word::Keys,
                    Word::Set,
                    Word::Size,
                    Word::Values,
                ],
                Word::SetType => &[
                    Word::Constructor,
                    Word::Add,
                    Word::Clear,
                    Word::Delete,
                    Word::Entries,
                    Word::Has,
                    Word::Keys,
                    Word::Size,
                    Word::Values,
                ],
                Word::WeakMap => &[Word::Constructor, Word::Delete, Word::Get, Word::Has, Word::Set],
                Word::WeakSet => &[Word::Constructor, Word::Add, Word::Delete, Word::Has],
                kind if kind.is_error() => &[Word::Constructor, Word::Name, Word::Message],
                kind if kind.is_typed() => &[Word::Constructor, Word::BytesPerElement],
                _ => &[],
            },
            (Tag::Native(Word::Array), _) => &[Word::Length, Word::Name, Word::Prototype, Word::IsArray],
            (Tag::Native(Word::ArrayBuffer), _) => &[Word::Length, Word::Name, Word::Prototype, Word::IsView],
            (Tag::Native(Word::ToNumber), _) => {
                &[Word::Length, Word::Name, Word::Prototype, Word::ParseFloat, Word::ParseInt]
            }
            (Tag::Native(kind), _) if kind.is_typed() => {
                &[Word::Length, Word::Name, Word::Prototype, Word::BytesPerElement]
            }
            (Tag::Native(Word::Symbol), _) => &[
                Word::Length,
                Word::Name,
                Word::Prototype,
                Word::AsyncIterator,
                Word::HasInstance,
                Word::Iterator,
                Word::ToPrimitive,
                Word::ToStringTag,
                Word::For,
                Word::KeyFor,
            ],
            (Tag::Native(kind), _) if kind.is_maker() => &[Word::Length, Word::Name, Word::Prototype],
            (Tag::Native(_), _) => &[Word::Length, Word::Name],
            (Tag::Host(..), _) => &[Word::Name],
            (_, Kind::Function) if self.has_prototype(holder) => &[Word::Length, Word::Name, Word::Prototype],
            (_, Kind::Function) => &[Word::Length, Word::Name],
            (_, Kind::Array | Kind::Text) => &[Word::Length],
            _ if self.kind(self.unboxed(holder)) == Kind::Text => &[Word::Length],
            _ => &[],
        }
    }

    /// The part of the library where the rest of them are.
    pub fn part_of(&self, holder: Value) -> Option<Part> {
        match holder.tag() {
            Tag::Prototype(kind) => Part::of_prototype(kind),
            Tag::Native(kind) => Part::of_maker(kind),
            _ => None,
        }
    }

    /// Whether something has a key that is no field, or can have it.
    fn can_have(&self, holder: Value, key: Value) -> bool {
        if let Some(index) = key.as_int() {
            let is_text = self.kind(self.unboxed(holder)) == Kind::Text && index >= 0;
            return is_text || self.element_place(holder, key).is_some() || self.has_view_element(holder, key);
        }
        match (holder.tag(), key.tag()) {
            (Tag::Class(_), _) => true,
            (_, Tag::Known(word)) if self.members(holder).contains(&word) => true,
            (_, Tag::Known(word)) if word.is_of_the_library() => false,
            (Tag::Prototype(kind), Tag::Symbol(symbol)) => Self::has_symbol(kind, symbol),
            _ => self.part_of(holder).is_some() && self.kind(key) == Kind::Text,
        }
    }

    /// Whether the engine has something under a symbol on the prototype of a kind.
    fn has_symbol(kind: Word, symbol: Word) -> bool {
        match symbol {
            Word::Iterator => matches!(
                kind,
                Word::Array | Word::ToText | Word::TypedArray | Word::MapType | Word::SetType | Word::IteratorType
            ),
            Word::AsyncIterator => kind == Word::AsyncGenerator,
            Word::ToStringTag => kind.is_tagged() || matches!(kind, Word::Generator | Word::AsyncGenerator),
            _ => false,
        }
    }

    fn has_view_element(&self, value: Value, key: Value) -> bool {
        let index = key.as_int().and_then(|index| usize::try_from(index).ok());
        index.is_some_and(|index| self.view_length(value).is_some_and(|length| index < length))
    }

    /// What something has under a key that is no field. Some of it depends on the value that was asked for it.
    fn member(&mut self, holder: Value, this: Value, key: Value) -> Result<Option<Value>, Raised> {
        let word = match (holder.tag(), key.tag()) {
            (Tag::Class(class), _) => return self.host_member(class, key),
            (_, Tag::Int(index)) => {
                if let Some(Found::Field(array, at)) = self.element_place(holder, key) {
                    return Ok(Some(self.opened(self.memory.get(array, at))));
                }
                if let Some(element) = self.view_element(holder, index as usize) {
                    return self.new_element(element).map(Some);
                }
                let letter = self.letter(self.unboxed(holder), index as usize)?;
                return Ok(Some(letter).filter(|letter| *letter != Value::UNDEFINED));
            }
            (_, Tag::Known(word)) if self.members(holder).contains(&word) => word,
            (Tag::Prototype(kind), Tag::Symbol(symbol)) if Self::has_symbol(kind, symbol) => {
                return Ok(Some(match (symbol, kind) {
                    (Word::ToStringTag, Word::TypedArray) => {
                        self.view_length(this).map_or(Value::UNDEFINED, |_| Value::known(self.maker(this)))
                    }
                    (Word::ToStringTag, _) => Value::known(kind),
                    // It gives `this`.
                    (_, Word::IteratorType | Word::AsyncGenerator) => Value::native(Word::ValueOf),
                    (_, Word::ToText) => self.help(Help::Letters)?,
                    (_, Word::MapType) => self.help(Help::Entries)?,
                    _ => self.help(Help::Values)?,
                }));
            }
            _ => {
                return match self.part_of(holder) {
                    Some(part) => self.method(part, key),
                    None => Ok(None),
                };
            }
        };
        let kind = match holder.tag() {
            Tag::Prototype(kind) | Tag::Native(kind) => kind,
            _ => Word::Undefined,
        };
        let is_prototype = matches!(holder.tag(), Tag::Prototype(_));
        Ok(Some(match word {
            Word::Constructor => Value::native(kind),
            Word::Name if kind == Word::Undefined => self.name_of(holder)?,
            Word::Name => Value::known(Word::find(kind.text().as_bytes()).unwrap_or(kind)),
            Word::Message => Value::known(Word::Empty),
            Word::Prototype if kind == Word::Undefined => self.make_prototype(holder)?,
            Word::Prototype => Value::prototype(kind),
            Word::Stack => match self.trace_of(this) {
                Some(trace) => self.stack_text(trace)?,
                None => Value::UNDEFINED,
            },
            Word::Pi => self.new_number(core::f64::consts::PI)?,
            Word::Description => self.description(self.unboxed(this))?,
            Word::ByteLength if !self.is_plain(this) => Value::int(self.bytes(this).len() as i32),
            Word::Buffer => self.view(this).map_or(Value::UNDEFINED, |view| view.buffer),
            Word::ByteOffset => self.view(this).map_or(Value::UNDEFINED, |view| Value::int(view.offset as i32)),
            Word::BytesPerElement => Value::int(kind.view().map_or(1, view::size_of) as i32),
            Word::Size => self.table_size(this).unwrap_or(Value::UNDEFINED),
            Word::Length if self.kind(holder) == Kind::Function => self.length_of(holder),
            Word::Length if !is_prototype && kind != Word::Undefined => Value::int(native_length(kind)),
            Word::Length => {
                let value = self.unboxed(if is_prototype { this } else { holder });
                let length = match self.kind(value) {
                    Kind::Text => self.text_length(value)?,
                    _ => self.array_length(value).or(self.view_length(value)).unwrap_or(0),
                };
                Value::int(length as i32)
            }
            word if kind == Word::Symbol && word.is_symbol() => Value::symbol(word),
            Word::Next if kind == Word::AsyncGenerator => Value::native(Word::AsyncNext),
            Word::Return if kind == Word::AsyncGenerator => Value::native(Word::AsyncReturn),
            Word::Throw if kind == Word::AsyncGenerator => Value::native(Word::AsyncThrow),
            // The host cannot wait for the file that these are in.
            Word::Keys | Word::Values | Word::Entries if self.memory.task.is_whole() => return Ok(None),
            Word::Keys if kind != Word::SetType => self.help(Help::Keys)?,
            Word::Keys | Word::Values => self.help(Help::Values)?,
            Word::Entries => self.help(Help::Entries)?,
            // It does what the `toString` of the value does.
            Word::ToLocaleString => self.get(this, Value::known(Word::ToString))?,
            Word::ToString if kind == Word::Object => Value::native(Word::ObjectToString),
            Word::ToString if kind == Word::Error => Value::native(Word::ErrorToString),
            word => Value::native(word),
        }))
    }

    /// What a script gets for what stands in the place of a value. What has a getter stays a slot, for whoever calls that:
    /// see [`Machine::put`].
    pub fn opened(&self, value: Value) -> Value {
        match self.block_of(value, Shape::Slot).map(|slot| self.memory.get(slot, 0)) {
            Some(getter) if getter != Value::UNDEFINED && self.is_accessor(value) => value,
            there => there.unwrap_or(value),
        }
    }

    /// The same for whoever cannot call a getter, and gets `undefined` then.
    pub fn settled(&self, value: Value) -> Value {
        let value = self.opened(value);
        if self.getter(value).is_some() { Value::UNDEFINED } else { value }
    }

    /// Whether what stands in the place of a value has a getter or a setter.
    pub fn is_accessor(&self, value: Value) -> bool {
        self.block_of(value, Shape::Slot).is_some_and(|slot| self.memory.detail(slot) & Lets::ACCESSOR != 0)
    }

    /// The getter that a value is behind.
    pub fn getter(&self, found: Value) -> Option<Value> {
        self.block_of(found, Shape::Slot).map(|slot| self.memory.get(slot, 0))
    }

    /// What the place of a value lets be done.
    fn lets(&self, block: u16, at: usize) -> u8 {
        let is_list = self.memory.shape(block) == Shape::Array;
        let lets = match self.block_of(self.memory.get(block, at), Shape::Slot) {
            Some(slot) => self.memory.detail(slot),
            None if !is_list && (at - OBJECT_HEAD) / 2 < self.memory.detail(block) as usize => Lets::HIDDEN,
            None => Lets::ALL,
        };
        self.closed(Value::block(block), lets)
    }

    /// The same as how closed an object is leaves it.
    fn closed(&self, value: Value, lets: u8) -> u8 {
        lets & match self.level(value) {
            0 | 1 => !0,
            2 => !Lets::CHANGE,
            _ => !(Lets::CHANGE | Lets::WRITE),
        }
    }

    /// What a value has itself under a key, and what that lets.
    pub fn own(&mut self, value: Value, key: Value) -> Result<Option<Own>, Raised> {
        let (value, lets) = match self.find_own(value, key)? {
            Found::Nowhere => return Ok(None),
            Found::Field(block, at) => {
                let (there, lets) = (self.memory.get(block, at), self.lets(block, at));
                if let Some(slot) = self.block_of(there, Shape::Slot) {
                    let [value, setter] = [0, 1].map(|index| self.memory.get(slot, index));
                    return Ok(Some(Own { value, setter, lets }));
                }
                (there, lets)
            }
            Found::Member(holder) => {
                let Some(there) = self.member(holder, holder, key)? else { return Ok(None) };
                let is_maker = matches!(holder.tag(), Tag::Native(_));
                let lets = match (self.kind(value), key.tag()) {
                    _ if holder == Value::prototype(Word::Math) && self.number(there).is_some() => 0,
                    (Kind::View, Tag::Int(_)) => Lets::ALL,
                    (_, Tag::Int(_)) => Lets::SHOW,
                    (Kind::Function, Tag::Known(Word::Prototype)) => Lets::WRITE,
                    (Kind::Function, _) => Lets::CHANGE,
                    (Kind::Array, _) => Lets::WRITE,
                    (_, Tag::Known(Word::Name | Word::Length)) if is_maker => Lets::CHANGE,
                    (_, Tag::Symbol(Word::ToStringTag)) => Lets::CHANGE,
                    (_, Tag::Known(Word::BytesPerElement)) => 0,
                    // `Number.EPSILON`, and the prototype.
                    _ if is_maker && !self.is_function(there) => 0,
                    (Kind::Object | Kind::Foreign, _) if self.unboxed(holder) == holder => Lets::HIDDEN,
                    _ => 0,
                };
                (there, self.closed(value, lets))
            }
        };
        Ok(Some(Own { value, setter: Value::UNDEFINED, lets }))
    }

    /// Whether a value or what is above it has a key.
    pub fn has(&mut self, value: Value, key: Value) -> Result<bool, Raised> {
        let mut from = value;
        for _ in 0..MOST_HOLDERS {
            from = match self.find(from, key)? {
                Found::Field(..) => return Ok(true),
                Found::Member(holder) if self.member(holder, value, key)?.is_some() => return Ok(true),
                Found::Member(holder) => self.parent_of(holder),
                Found::Nowhere => {
                    // A name of the script, or one that the engine or the host has for everybody.
                    return Ok(self.global_fields(value).is_some() && self.get(value, key)? != Value::UNDEFINED);
                }
            }
        }
        Err(self.memory.raise(Fault::Unsupported(Missing::NotYet)))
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
        let Found::Field(block, place) = self.find(object, Value::class(class))? else { return Ok(None) };
        Ok(match self.memory.get(block, place).tag() {
            Tag::Handle(handle) => Some(handle),
            _ => None,
        })
    }

    fn no_member(&mut self, key: Value) -> Raised {
        let key = if self.kind(key) == Kind::Symbol { Value::UNDEFINED } else { key };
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

    /// The object with the global names, if a value is that or [`GLOBAL`].
    fn global_fields(&self, value: Value) -> Option<u16> {
        let global = self.memory.root(Root::Global);
        global.as_block().filter(|_| value == global || value == GLOBAL)
    }

    /// What a value has under a key. When there is a getter, that is its [slot](Machine::getter).
    pub fn get(&mut self, value: Value, key: Value) -> Result<Value, Raised> {
        if value.is_nothing() {
            return Err(self.no_member(key));
        }
        if let (Some(index), Kind::View) = (key.as_int(), self.kind(value)) {
            let number = usize::try_from(index).ok().and_then(|index| self.view_element(value, index));
            return number.map_or(Ok(Value::UNDEFINED), |number| self.new_element(number));
        }
        if let Some(block) = self.global_fields(value)
            && self.find_field(block, key)?.is_none()
        {
            if value == GLOBAL
                && let Some(value) = self.get_top(key)?
            {
                return Ok(value);
            }
            if let Some(value) = self.global(key)? {
                return Ok(value);
            }
        }
        self.get_from(value, value, key)
    }

    /// The same for one value that begins to look at another one, as `super` does.
    pub fn get_from(&mut self, mut from: Value, this: Value, key: Value) -> Result<Value, Raised> {
        for _ in 0..MOST_HOLDERS {
            from = match self.find(from, key)? {
                Found::Nowhere => return Ok(Value::UNDEFINED),
                Found::Field(object, at) => return Ok(self.opened(self.memory.get(object, at))),
                Found::Member(holder) => match self.member(holder, this, key)? {
                    Some(value) => return Ok(value),
                    None => self.parent_of(holder),
                },
            };
        }
        Err(self.memory.raise(Fault::Unsupported(Missing::NotYet)))
    }

    // Functions.

    /// One of the bytes of the [`Step::Body`](crate::code::Step::Body) of a function, by its place there.
    pub fn code_part(&self, function: Value, index: usize) -> u8 {
        let code = self.block_of(function, Shape::Function).map_or(function, |block| self.memory.get(block, 0));
        let Tag::Function(spot) = code.tag() else { return 0 };
        self.memory.byte_at(self.memory.unit_start(spot.unit) + spot.at as usize + index)
    }

    /// Whether `new` takes it.
    pub fn is_maker(&self, value: Value) -> bool {
        const NOT: u8 = Function::ASYNC | Function::GENERATOR | Function::METHOD;
        match value.tag() {
            Tag::Native(word) => word.is_maker() && !matches!(word, Word::Symbol | Word::TypedArray),
            _ => self.block_of(value, Shape::Function).is_some_and(|function| match self.memory.detail(function) {
                Kin::PLAIN => self.code_part(value, BODY_KIND) & NOT == 0,
                kin => kin == Kin::BOUND_MAKER,
            }),
        }
    }

    /// Whether what it makes has a parent of its own: an object, or what a generator gives.
    fn has_prototype(&self, function: Value) -> bool {
        self.is_maker(function) && self.bound(function).is_none()
            || self.code_part(function, BODY_KIND) & Function::GENERATOR != 0
    }

    /// A function that `bind` made.
    pub fn bound(&self, value: Value) -> Option<u16> {
        self.block_of(value, Shape::Function).filter(|function| self.memory.detail(*function) >= Kin::BOUND)
    }

    fn length_of(&self, function: Value) -> Value {
        match self.bound(function) {
            Some(bound) => self.element(self.memory.get(bound, 1), 1),
            None => Value::int(self.code_part(function, BODY_LENGTH) as i32),
        }
    }

    /// The parent of the objects that a function makes. It gets one when somebody first asks.
    fn make_prototype(&mut self, function: Value) -> Result<Value, Raised> {
        let fields = self.make_fields(function)?;
        let prototype = match self.is_maker(function) {
            true => self.new_prototype(Value::prototype(Word::Object), function)?,
            false => self.new_object(self.generator_kind(function))?,
        };
        self.put_field(fields, Value::known(Word::Prototype), prototype, Lets::WRITE)?;
        Ok(prototype)
    }

    /// What is above everything that a generator function gives.
    pub fn generator_kind(&self, function: Value) -> Value {
        let is_async = self.code_part(function, BODY_KIND) & Function::ASYNC != 0;
        Value::prototype(if is_async { Word::AsyncGenerator } else { Word::Generator })
    }

    fn new_prototype(&mut self, parent: Value, function: Value) -> Result<Value, Raised> {
        let object = self.new_object(parent)?;
        if let Some(block) = object.as_block() {
            self.memory.set(block, OBJECT_HEAD, Value::known(Word::Constructor));
            self.memory.set(block, OBJECT_HEAD + 1, function);
            self.memory.set_detail(block, 1);
        }
        Ok(object)
    }

    /// Makes a function the constructor of a class. It gives the prototype.
    pub fn make_class(&mut self, function: u16, parent: Value) -> Result<Value, Raised> {
        let base = Value::prototype(Word::FunctionType);
        let (parent, above) = match parent {
            Value::EMPTY => (base, Value::prototype(Word::Object)),
            Value::NULL => (base, Value::NULL),
            _ if self.is_maker(parent) => (parent, self.get(parent, Value::known(Word::Prototype))?),
            _ => return Err(self.unknown(Value::UNDEFINED, Fault::NotConstructor)),
        };
        if self.is_plain(above) && above != Value::NULL || self.getter(above).is_some() {
            return Err(self.no_object(above));
        }
        let slot = self.new_slot(Value::UNDEFINED, Value::UNDEFINED, 0)?;
        let prototype = self.new_prototype(above, Value::block(function))?;
        let fields = self.new_object(parent)?;
        self.memory.set(slot.as_block().unwrap_or_default(), 0, prototype);
        if let Some(fields) = fields.as_block() {
            let first = [Value::known(Word::Prototype), slot, MAKER, Value::UNDEFINED];
            for (index, value) in first.into_iter().enumerate() {
                self.memory.set(fields, OBJECT_HEAD + index, value);
            }
            self.memory.set_detail(fields, 2);
        }
        self.memory.set(function, FUNCTION_FIELDS, fields);
        self.memory.set(function, FUNCTION_HOME, prototype);
        Ok(prototype)
    }

    /// A function is a method of this object, which is where its `super` starts.
    pub fn set_home(&mut self, object: Value, function: Value) {
        if let Some(function) = self.block_of(function, Shape::Function) {
            self.memory.set(function, FUNCTION_HOME, object);
        }
    }

    /// The function that makes the fields of the objects of a class gets its place there, and is a method of the prototype.
    pub fn set_field_maker(&mut self, class: Value, maker: Value) {
        if let (Some(fields), Some(function)) = (self.fields_of(class), maker.as_block()) {
            let prototype = self.opened(self.memory.get(fields, CLASS_PROTOTYPE));
            self.memory.set(function, FUNCTION_HOME, prototype);
            self.memory.set(fields, CLASS_MAKER, maker);
        }
    }

    pub fn field_maker(&self, class: Value) -> Option<Value> {
        let fields = self.fields_of(class)?;
        let is_there = self.memory.get(fields, CLASS_MAKER - 1) == MAKER;
        Some(self.memory.get(fields, CLASS_MAKER)).filter(|maker| is_there && *maker != Value::UNDEFINED)
    }

    // Writing.

    fn new_slot(&mut self, value: Value, setter: Value, lets: u8) -> Result<Value, Raised> {
        let block = self.memory.allocate(Shape::Slot, 2 * WORD)?;
        self.memory.set(block, 0, value);
        self.memory.set(block, 1, setter);
        self.memory.set_detail(block, lets);
        Ok(Value::block(block))
    }

    /// `target[key] = value`. When there is a setter, it writes nothing and gives that.
    pub fn set(&mut self, target: Value, key: Value, value: Value) -> Result<Option<Value>, Raised> {
        self.set_from(target, target, key, value)
    }

    /// The same for one value that begins to look at another one, as `super` does.
    pub fn set_from(&mut self, from: Value, target: Value, key: Value, value: Value) -> Result<Option<Value>, Raised> {
        let kind = self.kind(target);
        let index = key.as_int().and_then(|index| usize::try_from(index).ok());
        if target == GLOBAL && self.put_top(key, value)? {
            return Ok(None);
        }
        // One that is not there takes no value, and says nothing.
        if kind == Kind::View
            && (key.as_int().is_some() || self.kind(key) == Kind::Text && !self.to_number(key)?.is_nan())
        {
            self.set_view_element(target, index, value)?;
            return Ok(None);
        }
        let is_new_element = kind == Kind::Array && index.is_some() && self.element_place(target, key).is_none();
        match if is_new_element { Found::Nowhere } else { self.find(from, key)? } {
            Found::Field(block, at) => {
                let there = self.block_of(self.memory.get(block, at), Shape::Slot);
                let lets = self.lets(block, at);
                if let Some(slot) = there.filter(|_| lets & Lets::ACCESSOR != 0) {
                    let setter = self.memory.get(slot, 1);
                    let is_there = setter != Value::UNDEFINED;
                    return if is_there { Ok(Some(setter)) } else { Err(self.memory.raise(Fault::NotWritable)) };
                }
                if lets & Lets::WRITE == 0 {
                    return Err(self.memory.raise(Fault::NotWritable));
                }
                if target.as_block() == Some(block) || self.fields_of(target) == Some(block) {
                    match there {
                        Some(slot) => self.memory.set(slot, 0, value),
                        None => self.memory.set(block, at, value),
                    }
                    return Ok(None);
                }
            }
            // It gets one that nobody has seen yet, so this is the first.
            Found::Member(holder)
                if holder == target && key == Value::known(Word::Prototype) && kind == Kind::Function =>
            {
                self.expect_open(target)?;
                self.add(target, key, value, Lets::WRITE)?;
                return Ok(None);
            }
            Found::Member(holder) if holder == target => {
                let own = self.own(target, key)?;
                if own.is_some_and(|own| own.lets & Lets::WRITE == 0) {
                    return Err(self.memory.raise(Fault::NotWritable));
                }
                if let Some(array) = self.block_of(target, Shape::Array) {
                    self.set_length(array, value)?;
                    return Ok(None);
                }
            }
            _ => {}
        }
        if self.is_plain(target) {
            return Err(self.memory.raise(Fault::NotWritable));
        }
        self.expect_open(target)?;
        self.add(target, key, value, Lets::ALL)?;
        Ok(None)
    }

    fn set_length(&mut self, array: u16, value: Value) -> Result<(), Raised> {
        let number = if self.is_plain(value) { self.to_number(value)? } else { f64::NAN };
        let length = number::whole(number);
        match usize::try_from(length) {
            Ok(whole) if length as f64 == number => self.set_array_length(array, whole),
            _ => Err(self.unknown(Value::known(Word::Length), Fault::BadField)),
        }
    }

    /// Gives a value something that it does not have itself.
    fn add(&mut self, target: Value, key: Value, value: Value, lets: u8) -> Result<(), Raised> {
        let index = key.as_int().and_then(|index| usize::try_from(index).ok());
        if let (Some(array), Some(index)) = (self.block_of(target, Shape::Array), index) {
            let value = if lets == Lets::ALL { value } else { self.new_slot(value, Value::UNDEFINED, lets)? };
            return self.set_element(array, index, value);
        }
        let fields = self.make_fields(target)?;
        self.put_field(fields, key, value, lets)
    }

    /// The function that `bind` makes of another one, with `this`, its name, its `length`, and so many arguments that are on
    /// the stack.
    pub fn new_bound(&mut self, of: [Value; 4], first: usize, count: usize) -> Result<Value, Raised> {
        let [function, this, name, length] = of;
        let list = self.new_array_for(BOUND_HEAD + count)?;
        self.memory.set(list, ARRAY_HEAD, name);
        self.memory.set(list, ARRAY_HEAD + 1, length);
        self.put_all(list, BOUND_HEAD, first, count)?;
        let bound = self.memory.allocate(Shape::Function, FUNCTION_WORDS * WORD)?;
        for (index, value) in [function, Value::block(list), this].into_iter().enumerate() {
            self.memory.set(bound, index, value);
        }
        self.memory.set_detail(bound, if self.is_maker(function) { Kin::BOUND_MAKER } else { Kin::BOUND });
        Ok(Value::block(bound))
    }

    /// Gives an object a field that it does not have.
    fn put_field(&mut self, fields: u16, key: Value, value: Value, lets: u8) -> Result<(), Raised> {
        let count = self.field_count(fields);
        // Those that are hidden stand together at the start, and need no slot for it.
        let is_first = count == self.memory.detail(fields) as usize && count < u8::MAX as usize;
        let is_first = lets == Lets::HIDDEN && self.memory.task.keep(Value::bool(is_first)) == Value::TRUE;
        let is_plain = lets == Lets::ALL || is_first;
        let value = if is_plain { value } else { self.new_slot(value, Value::UNDEFINED, lets)? };
        self.add_field(fields, key, value)?;
        if is_first {
            self.memory.set_detail(fields, self.memory.detail(fields) + 1);
        }
        Ok(())
    }

    /// The fields of an object, with the places of those that were deleted.
    fn field_count(&self, object: u16) -> usize {
        let (fields, _) = self.memory.values(object).get(OBJECT_HEAD..).unwrap_or_default().as_chunks::<2>();
        fields.partition_point(|field| Value::from_word(field[0]) != Value::EMPTY)
    }

    /// Puts a field behind the last one.
    pub fn add_field(&mut self, object: u16, key: Value, value: Value) -> Result<(), Raised> {
        let end = self.memory.task.keep(Value::int((OBJECT_HEAD + 2 * self.field_count(object)) as i32));
        let (at, words) = (end.as_int().unwrap_or(0) as usize, self.memory.words(object));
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
                    } else if to / 2 < self.memory.detail(object) as usize {
                        self.memory.set_detail(object, self.memory.detail(object) - 1);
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

    /// Makes a field of a value what this says. With [`Lets::ACCESSOR`] the value is the getter. If that is `checked`, it is
    /// an error when the field cannot be made into another one, or when there can be no new one.
    pub fn define(&mut self, target: Value, key: Value, own: Own, checked: bool) -> Result<(), Raised> {
        let Own { value, setter, lets } = own;
        if self.has_view_element(target, key) {
            return self.set(target, key, value).map(|_| ());
        }
        let found = self.find_own(target, key)?;
        if let Found::Field(block, at) = found {
            let old = self.lets(block, at);
            if checked && old & Lets::CHANGE == 0 {
                return Err(self.memory.raise(Fault::NotWritable));
            }
            match self.block_of(self.memory.get(block, at), Shape::Slot) {
                Some(slot) => {
                    self.memory.set(slot, 0, value);
                    self.memory.set(slot, 1, setter);
                    self.memory.set_detail(slot, lets);
                }
                None if old == lets => self.memory.set(block, at, value),
                None => {
                    let slot = self.new_slot(value, setter, lets)?;
                    self.memory.set(block, at, slot);
                }
            }
            return Ok(());
        }
        if self.is_plain(target) {
            return Err(self.memory.raise(Fault::NotWritable));
        }
        if let (Found::Member(_), Some(array)) = (found, self.block_of(target, Shape::Array)) {
            if lets & Lets::WRITE == 0 {
                return Err(self.memory.raise(Fault::Unsupported(Missing::NotYet)));
            }
            return self.set_length(array, value);
        }
        if found == Found::Nowhere {
            self.expect_open(target)?;
        }
        if lets & Lets::ACCESSOR == 0 {
            return self.add(target, key, value, lets);
        }
        let slot = self.new_slot(value, setter, lets)?;
        self.add(target, key, slot, Lets::ALL)
    }

    /// The same for what a literal or a class says.
    pub fn define_plain(&mut self, target: Value, key: Value, value: Value, lets: u8) -> Result<(), Raised> {
        self.define(target, key, Own { value, setter: Value::UNDEFINED, lets }, true)
    }

    /// Gives a field a getter or a setter, and leaves the other one that it has.
    pub fn define_accessor(
        &mut self,
        target: Value,
        key: Value,
        function: Value,
        is_setter: bool,
        lets: u8,
    ) -> Result<(), Raised> {
        let old = self.own(target, key)?;
        self.define(target, key, Self::with_half(old, function, is_setter, lets), true)
    }

    fn with_half(old: Option<Own>, function: Value, is_setter: bool, lets: u8) -> Own {
        let nothing = Own { value: Value::UNDEFINED, setter: Value::UNDEFINED, lets: 0 };
        let old = old.filter(|own| own.lets & Lets::ACCESSOR != 0).unwrap_or(nothing);
        let lets = lets | Lets::ACCESSOR;
        if is_setter { Own { setter: function, lets, ..old } } else { Own { value: function, lets, ..old } }
    }

    // Private names. Their keys are symbols that no script has, and only the object itself has them.

    /// What is under the key of a `#name`. It is an error if the object does not have it.
    pub fn private(&mut self, object: Value, key: Value) -> Result<(u16, usize), Raised> {
        if let Some(place) = self.find_private(object, key)? {
            return Ok(place);
        }
        let name = key.as_block().map_or(Value::UNDEFINED, |key| self.memory.get(key, 0));
        Err(self.unknown(name, Fault::NoMember))
    }

    pub fn find_private(&self, object: Value, key: Value) -> Result<Option<(u16, usize)>, Raised> {
        let Some(fields) = self.fields_of(object) else { return Ok(None) };
        Ok(self.find_field(fields, key)?.map(|at| (fields, at)))
    }

    /// Writes one, or gives the setter that does.
    pub fn set_private(&mut self, object: Value, key: Value, value: Value) -> Result<Option<Value>, Raised> {
        let (fields, at) = self.private(object, key)?;
        match self.block_of(self.memory.get(fields, at), Shape::Slot).map(|slot| self.memory.get(slot, 1)) {
            None => self.memory.set(fields, at, value),
            Some(setter) if setter != Value::UNDEFINED => return Ok(Some(setter)),
            Some(_) => return Err(self.memory.raise(Fault::NotWritable)),
        }
        Ok(None)
    }

    /// Gives an object one that it does not have yet, but for the other half of an accessor.
    pub fn add_private(&mut self, object: Value, key: Value, value: Value, what: u8) -> Result<(), Raised> {
        let old = match self.find_private(object, key)? {
            Some((fields, at)) => self.block_of(self.memory.get(fields, at), Shape::Slot),
            None => {
                let fields = self.make_fields(object)?;
                let own = match what {
                    GETTER | SETTER => Self::with_half(None, value, what == SETTER, 0),
                    _ => Own { value, setter: Value::UNDEFINED, lets: 0 },
                };
                let value = if what == 0 { value } else { self.new_slot(own.value, own.setter, own.lets)? };
                return self.add_field(fields, key, value);
            }
        };
        let half = (what == SETTER) as usize;
        match old.filter(|slot| what >= GETTER && self.memory.get(*slot, half) == Value::UNDEFINED) {
            Some(slot) => self.memory.set(slot, half, value),
            None => return Err(self.memory.raise(Fault::NotWritable)),
        }
        Ok(())
    }

    /// What a value has under a key, as an object, or `undefined`.
    pub fn describe(&mut self, value: Value, key: Value) -> Result<Value, Raised> {
        let Some(own) = self.own(value, key)? else { return Ok(Value::UNDEFINED) };
        let object = self.memory.allocate(Shape::Object, (OBJECT_HEAD + 8) * WORD)?;
        let lets = |flag| Value::bool(own.lets & flag != 0);
        let first = match own.lets & Lets::ACCESSOR != 0 {
            true => [(Word::Get, own.value), (Word::Set, own.setter)],
            false => [(Word::Value, own.value), (Word::Writable, lets(Lets::WRITE))],
        };
        let last = [(Word::Enumerable, lets(Lets::SHOW)), (Word::Configurable, lets(Lets::CHANGE))];
        self.memory.set(object, 0, Value::prototype(Word::Object));
        for (index, (name, value)) in first.into_iter().chain(last).enumerate() {
            self.memory.set(object, OBJECT_HEAD + 2 * index, Value::known(name));
            self.memory.set(object, OBJECT_HEAD + 2 * index + 1, value);
        }
        Ok(Value::block(object))
    }

    /// `delete value[key]`. The place of a field stays for a while, so that a loop over the keys goes on where it was.
    pub fn delete(&mut self, value: Value, key: Value) -> Result<(), Raised> {
        if value.is_nothing() {
            return Err(self.no_member(key));
        }
        let is_element = self.has_view_element(value, key);
        let Some(own) = self.own(value, key)?.filter(|_| !is_element) else {
            return if is_element { Err(self.memory.raise(Fault::NotWritable)) } else { Ok(()) };
        };
        if own.lets & Lets::CHANGE == 0 {
            return Err(self.memory.raise(Fault::NotWritable));
        }
        match self.find_own(value, key)? {
            Found::Field(block, at) if self.memory.shape(block) == Shape::Array => {
                self.memory.set(block, at, Value::EMPTY);
            }
            Found::Field(block, at) => {
                // What a value has without a field would be seen again.
                let is_seen = self.can_have(value, key);
                if !is_seen {
                    self.memory.set(block, at - 1, DELETED);
                }
                self.memory.set(block, at, if is_seen { Value::EMPTY } else { Value::UNDEFINED });
            }
            _ => self.add(value, key, Value::EMPTY, Lets::ALL)?,
        }
        Ok(())
    }

    /// The first parent of a value that is this one, or `null`.
    pub fn climb(&self, value: Value, wanted: Value) -> Result<Value, Raised> {
        let task = &self.memory.task;
        task.once(|| {
            let mut above = if task.started() == Value::EMPTY { value } else { task.started() };
            while above != Value::NULL {
                self.memory.add_work(1);
                above = self.parent_of(above);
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

    /// An element that the list has. One with a getter is `undefined` for whoever cannot call that.
    pub fn element_at(&self, array: u16, index: usize) -> Value {
        match self.settled(self.memory.get(array, ARRAY_HEAD + index)) {
            Value::EMPTY => Value::UNDEFINED,
            value => value,
        }
    }

    /// The same with the slot of a getter for whoever [can](Machine::put).
    pub fn found_at(&self, list: Value, index: usize) -> Value {
        match self.opened(self.memory.get(list.as_block().unwrap_or_default(), ARRAY_HEAD + index)) {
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
        self.expect_open(Value::block(array))?;
        self.grow_array(array, old + count)?;
        self.put_all(array, old, first, count)?;
        self.memory.set(array, 0, Value::int((old + count) as i32));
        Ok(())
    }

    /// The same with the elements of another list.
    pub fn append_list(&mut self, list: Value, other: Value) -> Result<(), Raised> {
        let (Some(array), Some(from)) = (list.as_block(), other.as_block()) else { return Ok(()) };
        let [old, count] = [list, other].map(|list| self.array_length(list).unwrap_or(0));
        self.grow_array(array, old + count)?;
        self.copy_elements(from, 0..count, array, old)?;
        self.memory.set(array, 0, Value::int((old + count) as i32));
        Ok(())
    }

    /// The list with the texts of a tagged template, which are at a place in the code. It is made once.
    pub fn template(&mut self, place: u16) -> Result<Value, Raised> {
        let key = Value::function(Spot { unit: self.unit, at: place });
        if let Some(list) = self.changed(key) {
            return Ok(Value::block(list));
        }
        let count = self.memory.code_byte(place as usize + 1) as usize;
        let (list, raw) = (self.new_array_for(count)?, self.new_array_for(count)?);
        self.memory.add_work(count / 2);
        for index in 0..count {
            let [text, written] = [2, 4].map(|at| self.memory.code_half(place as usize + 4 * index + at));
            // One that means nothing has the name of `undefined`, which is also how that text is written.
            let is_text = text != UNDEFINED_NAME || written == UNDEFINED_NAME;
            let text = if is_text { name_value(text, self.unit) } else { Value::UNDEFINED };
            self.memory.set(list, ARRAY_HEAD + index, text);
            self.memory.set(raw, ARRAY_HEAD + index, name_value(written, self.unit));
        }
        for block in [raw, list] {
            self.adopt(Value::block(block), Value::prototype(Word::Array))?;
        }
        if let Some(fields) = self.fields_of(Value::block(list)) {
            self.put_field(fields, Value::known(Word::Raw), Value::block(raw), 0)?;
        }
        for block in [raw, list] {
            if let Some(fields) = self.fields_of(Value::block(block)) {
                self.memory.raise_level(fields, 3);
            }
        }
        let all = self.root_object(Root::Changed)?;
        self.add_field(all, key, Value::block(list))?;
        Ok(Value::block(list))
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
    pub fn grow_array(&mut self, array: u16, length: usize) -> Result<(), Raised> {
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
        self.expect_open(Value::block(array))?;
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

    /// The bits of a plain value that an operation on bits sees.
    pub fn bits(&self, value: Value) -> Result<u32, Raised> {
        Ok(match value.as_int() {
            Some(number) => number as u32,
            None if self.is_plain(value) => number::low_bits(self.to_number(value)?),
            None => 0,
        })
    }

    // Walking over keys: first those that are whole numbers, by their size, and then the others, from the oldest one on. A
    // cursor from 1 on is among the others: it is the place of the next one, counted from 1. Before that it says from which
    // number on they are still to come, as a negative one. From `MEMBERS` on it is among what is there without a field.

    /// How many elements and fields there are now.
    pub fn walked(&self, value: Value, keys: u8) -> Walked {
        Walked {
            elements: self.array_length(value).unwrap_or(0),
            fields: self.fields_of(value).map_or(0, |fields| self.field_count(fields)),
            keys,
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
        let Walked { keys, .. } = walked;
        let block = self.fields_of(value);
        let fields = block.map(|block| (block, walked.fields, keys));
        let listed = self.unboxed(value);
        let elements = match self.kind(listed) {
            Kind::Array => self.array_length(value).map(|length| length.min(walked.elements)),
            Kind::Text => Some(self.text_length(listed)?),
            Kind::View => self.view_length(value),
            _ => None,
        };
        let cursor = cursor.as_int().unwrap_or(0);
        let found = self.memory.task.once(|| {
            let found = match (self.memory.task.started(), elements) {
                (IS_THROUGH, _) => None,
                _ if cursor > 0 || keys & Keys::SYMBOLS != 0 => None,
                (_, Some(count)) => self.next_element(value, cursor.unsigned_abs() as usize, count, keys)?,
                _ => self.next_number(fields, -cursor)?,
            };
            if let Some(found) = found {
                return Ok(Value::int(-1 - found));
            }
            if self.memory.task.started() != IS_THROUGH {
                self.memory.task.go_on_with(IS_THROUGH)?;
            }
            self.next_name(fields, cursor.max(1) as usize - 1)
        })?;
        Ok(match (found.as_int(), block) {
            (None, _) => None,
            (Some(place @ 1..), Some(fields)) => {
                let at = OBJECT_HEAD + 2 * (place as usize - 1);
                Some((
                    self.memory.get(fields, at),
                    self.settled(self.memory.get(fields, at + 1)),
                    Value::int(place + 1),
                ))
            }
            (Some(number), _) => {
                let key = Value::int(-1 - number);
                let there = match (self.kind(value), block) {
                    (Kind::Array, _) => self.element(value, (-1 - number) as usize),
                    (Kind::Object, Some(fields)) => {
                        let at = self.find_field(fields, key)?;
                        at.map_or(Value::UNDEFINED, |at| self.settled(self.memory.get(fields, at)))
                    }
                    _ => Value::UNDEFINED,
                };
                Some((key, there, found))
            }
        })
    }

    /// The first element from a place on that is there.
    fn next_element(&self, value: Value, from: usize, count: usize, keys: u8) -> Result<Option<i32>, Raised> {
        let array = self.block_of(value, Shape::Array);
        let mut index = from.max(self.memory.task.at());
        while index < count {
            if array.is_none_or(|array| !self.is_hole(array, index) && self.is_walked(array, ARRAY_HEAD + index, keys))
            {
                return Ok(Some(index as i32));
            }
            index += 1;
            self.memory.add_work(1);
            self.memory.task.go_to(index)?;
        }
        Ok(None)
    }

    /// Whether a loop over keys of a kind comes to a field.
    fn is_walked(&self, block: u16, at: usize, keys: u8) -> bool {
        self.memory.get(block, at) != Value::EMPTY
            && (keys & Keys::HIDDEN != 0 || self.lets(block, at) & Lets::SHOW != 0)
    }

    /// The smallest key of an object that is a whole number and no less than this one.
    fn next_number(&self, fields: Fields, least: i32) -> Result<Option<i32>, Raised> {
        let task = &self.memory.task;
        let mut found = task.started().as_int();
        let mut index = task.at();
        while let Some((block, at, key)) = self.key_at(fields, index) {
            let keys = fields.map_or(0, |fields| fields.2);
            if let Some(number) = key.as_int().filter(|number| *number >= least)
                && self.is_walked(block, at, keys)
            {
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
    fn next_name(&self, fields: Fields, from: usize) -> Result<Value, Raised> {
        let mut index = from.max(self.memory.task.at());
        while let Some((block, at, key)) = self.key_at(fields, index) {
            let keys = fields.map_or(0, |fields| fields.2);
            let is_wanted = match key.tag() {
                Tag::Class(_) | Tag::Native(_) => false,
                Tag::Int(number) => number < 0 && keys & Keys::SYMBOLS == 0,
                _ if self.kind(key) == Kind::Symbol => keys & Keys::SYMBOLS != 0 && !self.is_private(key),
                _ => keys & Keys::SYMBOLS == 0,
            };
            index += 1;
            if is_wanted && self.is_walked(block, at, keys) {
                return Ok(Value::int(index as i32));
            }
            self.memory.add_work(1);
            self.memory.task.go_to(index)?;
        }
        Ok(Value::EMPTY)
    }

    fn is_private(&self, key: Value) -> bool {
        key.as_block().is_some_and(|key| self.memory.detail(key) & Symbol::PRIVATE != 0)
    }

    /// A field by its place: where its value is, and its key.
    fn key_at(&self, fields: Fields, index: usize) -> Option<(u16, usize, Value)> {
        let (fields, ..) = fields.filter(|(_, end, _)| index < *end)?;
        let at = OBJECT_HEAD + 2 * index;
        let key = Value::from_word(*self.memory.values(fields).get(at)?);
        (key != Value::EMPTY).then_some((fields, at + 1, key))
    }

    /// Makes what a loop over the keys of a value has: where it is, how many keys there are now, the value that it began
    /// with and the parent that it is at, and which keys it wants.
    pub fn new_walk(&mut self, value: Value, keys: u8) -> Result<Value, Raised> {
        let walk = self.memory.allocate(Shape::Scope, 6 * WORD)?;
        self.memory.set(walk, WALK_ORIGIN, value);
        self.memory.set(walk, WALK_KEYS, Value::int(keys as i32));
        self.go_on_walk(walk, if value.is_nothing() { Value::NULL } else { value });
        Ok(Value::block(walk))
    }

    /// The loop comes to a parent. A function has its `length` and its `name` before what it was given.
    fn go_on_walk(&mut self, walk: u16, holder: Value) {
        let keys = self.walk_number(walk, WALK_KEYS) as u8;
        let Walked { elements, fields, .. } = self.walked(holder, keys);
        let is_first = keys & (Keys::HIDDEN | Keys::SYMBOLS) == Keys::HIDDEN && self.is_function(holder);
        for (index, number) in
            [if is_first { MEMBERS } else { 0 }, elements as i32, fields as i32].into_iter().enumerate()
        {
            self.memory.set(walk, index, Value::int(number));
        }
        self.memory.set(walk, WALK_HOLDER, holder);
    }

    fn walk_number(&self, walk: u16, index: usize) -> i32 {
        self.memory.get(walk, index).as_int().unwrap_or(0)
    }

    /// The next key of such a loop, `null` when there is none, and nothing when it has to be asked again.
    pub fn walk_on(&mut self, walk: u16) -> Result<Option<Value>, Raised> {
        let [holder, origin, cursor] = [WALK_HOLDER, WALK_ORIGIN, 0].map(|index| self.memory.get(walk, index));
        let [place, elements, fields, keys] = [0, 1, 2, WALK_KEYS].map(|index| self.walk_number(walk, index));
        if holder == Value::NULL {
            return Ok(Some(Value::NULL));
        }
        let walked = Walked { elements: elements as usize, fields: fields as usize, keys: keys as u8 };
        let next = match place.checked_sub(MEMBERS) {
            Some(index @ 0..) => self.next_member(holder, index as usize)?,
            _ => self.next_key(holder, cursor, walked)?.map(|(key, _, cursor)| (key, cursor)),
        };
        let Some((key, next)) = next else {
            let has_members = walked.keys & (Keys::HIDDEN | Keys::SYMBOLS) == Keys::HIDDEN;
            let is_first = self.is_function(holder);
            if has_members && is_first == (place >= MEMBERS) {
                self.memory.set(walk, 0, Value::int(if is_first { 0 } else { MEMBERS }));
            } else if walked.keys & Keys::ABOVE != 0 {
                self.go_on_walk(walk, self.parent_of(holder));
            } else {
                return Ok(Some(Value::NULL));
            }
            return Ok(None);
        };
        // What is under a key further down hides it.
        let is_seen = match place >= MEMBERS || holder != origin {
            false => true,
            true => match self.find(origin, key)? {
                Found::Field(block, _) => {
                    place < MEMBERS && (holder.as_block() == Some(block) || self.fields_of(holder) == Some(block))
                }
                Found::Member(other) => other == holder,
                Found::Nowhere => false,
            },
        };
        let key = if is_seen { Some(self.key_text(key)?) } else { None };
        self.memory.set(walk, 0, next);
        Ok(key)
    }

    /// One of the keys that something has without a field, and the cursor for the one after it.
    fn next_member(&mut self, holder: Value, index: usize) -> Result<Option<(Value, Value)>, Raised> {
        let members = self.members(holder);
        let next = Value::int(MEMBERS + index as i32 + 1);
        let key = match (members.get(index), self.part_of(holder)) {
            (Some(word), _) => Some(Value::known(*word)),
            (None, Some(part)) => self.method_name(part, index - members.len())?,
            (None, None) => None,
        };
        Ok(key.map(|key| (key, next)))
    }
}
