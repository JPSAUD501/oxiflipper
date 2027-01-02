// SPDX-License-Identifier: GPL-3.0-only

//! What a script sees of the device, and how the two exchange values.
//!
//! The engine knows none of the modules that it serves. A module brings [classes](Class), which are tables of names, and
//! works with the values of a script through [`Values`]. So the two can be programs of their own that are loaded apart.

use core::cell::Cell;

use crate::device::{Code, Curves, Device, Loaded, Natives};
use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::{Root, Shape, WORD};
use crate::number;
use crate::object::{ARRAY_HEAD, Walked};
use crate::text::Letters;
use crate::value::{Kind, Tag, Value};
use crate::word::Word;

/// The members of a module or of an object. They are part of the program, so a script pays no memory for them.
pub struct Class {
    /// Its own name and those of its functions, in one text, because a firmware has hundreds of them.
    names: &'static str,
    /// What comes after the functions.
    values: &'static [(&'static str, Member)],
    functions: u8,
    pub(crate) is_owned: bool,
}

impl Class {
    /// `names` has the name of the class for whoever shows it, which no script sees, and then its functions, with a space
    /// before each. `is_owned` says whether the host wants to hear of an object of it that no script reaches any more.
    pub const fn new(names: &'static str, values: &'static [(&'static str, Member)], is_owned: bool) -> Self {
        let (bytes, mut functions, mut at) = (names.as_bytes(), 0, 0);
        while at < bytes.len() {
            functions += (bytes[at] == b' ') as u8;
            at += 1;
        }
        Self { names, values, functions, is_owned }
    }

    pub fn name(&self) -> &'static str {
        self.named(0).unwrap_or_default()
    }

    /// The name at this place, of which the first one is its own.
    fn named(&self, place: usize) -> Option<&'static str> {
        let mut rest = self.names;
        let mut ends = self.names.bytes().enumerate().filter(|one| one.1 == b' ').map(|one| one.0);
        if let Some(before) = place.checked_sub(1) {
            rest = rest.get(ends.nth(before)? + 1..)?;
        }
        rest.get(..rest.bytes().position(|byte| byte == b' ').unwrap_or(rest.len()))
    }

    /// The name of the member at this place.
    pub fn name_of(&self, item: u8) -> Option<&'static str> {
        match item.checked_sub(self.functions) {
            None => self.named(usize::from(item) + 1),
            Some(value) => self.values.get(usize::from(value)).map(|value| value.0),
        }
    }

    pub(crate) fn place_of(&self, name: &[u8]) -> Option<u8> {
        let values = self.values.iter().map(|value| value.0.as_bytes());
        let mut names = self.names.as_bytes().split(|byte| *byte == b' ').skip(1).chain(values);
        names.position(|one| one == name).map(|place| place as u8)
    }

    pub(crate) fn get(&self, item: u8) -> Option<Member> {
        let Some(value) = item.checked_sub(self.functions) else { return Some(Member::Function) };
        self.values.get(usize::from(value)).map(|value| value.1)
    }

    pub(crate) const fn count(&self) -> usize {
        self.functions as usize + self.values.len()
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Member {
    /// The host is asked to do it: see [`Event::Call`](crate::Event::Call).
    Function,
    Number(f64),
    Text(&'static str),
}

/// The number of a class: see [`Classes::new`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClassId(pub(crate) u8);

impl ClassId {
    /// The class that stands so many places behind this one in the same table.
    pub const fn plus(self, places: u8) -> Self {
        Self(self.0.saturating_add(places))
    }

    /// How many places a class stands behind this one, which is the first of its table.
    pub const fn places_to(self, other: Self) -> Option<u8> {
        other.0.checked_sub(self.0)
    }
}

/// A module as an object. It takes no memory of the script, and so the script cannot write to it.
impl From<ClassId> for Value {
    fn from(class: ClassId) -> Self {
        Self::class(class.0)
    }
}

/// The classes of the host and of its modules, and what of the engine is here.
pub struct Classes {
    tables: &'static [&'static [Class]],
    device: Cell<Option<&'static Device>>,
    loaded: Cell<Loaded>,
}

impl Classes {
    /// One table of each module, of 255 classes at most together. They are numbered as they stand here, one table after the
    /// other. The first class of all has the names that a script finds without a module, such as `print`.
    pub const fn new(tables: &'static [&'static [Class]]) -> Self {
        Self { tables, device: Cell::new(None), loaded: Cell::new(Loaded::NONE) }
    }

    /// The number of the first class of the first table.
    pub const FIRST: ClassId = ClassId(0);

    /// What the engine asks the device for by itself. Without it there is no chance and no time.
    pub fn use_device(&self, device: &'static Device) {
        self.device.set(Some(device));
    }

    /// Says which of the code is there that a script can [need](crate::Event::NeedsCode).
    pub fn bring(&self, loaded: Loaded) {
        self.loaded.set(loaded);
    }

    pub(crate) fn device(&self) -> Option<&'static Device> {
        self.device.get()
    }

    pub(crate) fn native(&self, code: Code) -> Option<Natives> {
        let loaded = self.loaded.get();
        match code {
            Code::Expressions => loaded.expressions,
            Code::Tables => loaded.tables,
            Code::Seldom => loaded.seldom,
            Code::Curves => None,
        }
    }

    pub(crate) fn curves(&self) -> Option<Curves> {
        self.loaded.get().curves
    }

    pub(crate) fn get(&self, class: u8) -> Option<&'static Class> {
        let mut place = usize::from(class);
        for table in self.tables {
            if let Some(class) = table.get(place) {
                return Some(class);
            }
            place -= table.len();
        }
        None
    }
}

/// What a module can do with the values of a script while the script stands still.
///
/// A value that the module makes, or gets from here, lives until the script [runs](crate::Script::run) again. Looking for
/// room does not count. An argument lives until its call is answered. For longer the module [keeps](Self::keep) it.
///
/// Nothing here looks for memory. A function of the host is called with room for a few small things, and whoever makes
/// more asks for [room](crate::Script::room_for) first. Without it, making something fails with [`Fault::Memory`].
///
/// Each of these is done at once. What takes long with a long text, list or object is the time of the module, and it says
/// itself how much of it it reads at a time.
pub trait Values {
    fn kind(&self, value: Value) -> Kind;
    fn number(&self, value: Value) -> Option<f64>;
    fn text(&self, text: Text) -> &[u8];
    fn bytes(&self, bytes: Bytes) -> &[u8];
    fn length(&self, list: List) -> usize;
    /// An element of a list, or `undefined`.
    fn element(&self, list: List, index: usize) -> Value;

    /// An argument of the call that the script waits for, if it gave so many. The first one is number 0.
    fn given(&self, index: usize) -> Option<Value>;
    /// `this` of that call.
    fn this_value(&self) -> Value;
    /// The number that [`Self::new_handle`] gave to an object of this class.
    fn handle(&self, value: Value, class: ClassId) -> Option<u32>;

    /// A field of an object, or `undefined`.
    fn get(&mut self, object: Object, name: &str) -> Result<Value, Fault>;
    fn set(&mut self, object: Object, name: &str, value: Value) -> Result<(), Fault>;
    /// The fields of an object that are its own: whole numbers first, and then the others from the oldest one on, for [`Self::next_field`].
    fn fields(&self, object: Object) -> Fields;
    /// The next field and its value.
    fn next_field(&mut self, fields: &mut Fields) -> Result<Option<(Text, Value)>, Fault>;
    /// The names that every file of the script sees.
    fn global(&self) -> Object;

    fn new_number(&mut self, number: f64) -> Result<Value, Fault>;
    fn new_text(&mut self, text: &[u8]) -> Result<Value, Fault>;
    /// An `ArrayBuffer` with these bytes.
    fn new_buffer(&mut self, bytes: &[u8]) -> Result<Value, Fault>;
    /// A text or an `ArrayBuffer` of so many zeros, for one that is too long to have at hand: [`Self::fill`] puts its bytes
    /// in, a part at a time. A text needs two of them at least, and nobody gets to see it before it has them all.
    fn new_space(&mut self, is_text: bool, bytes: usize) -> Result<Value, Fault>;
    /// Writes from this byte of it on. What comes after its end is left out.
    fn fill(&mut self, space: Value, from: usize, bytes: &[u8]);
    fn new_object(&mut self) -> Result<Object, Fault>;
    fn new_list(&mut self) -> Result<List, Fault>;
    fn append(&mut self, list: List, value: Value) -> Result<(), Fault>;
    /// Puts another value at a place that the list has.
    fn replace(&mut self, list: List, index: usize, value: Value);
    /// An object with the members of a class, and a number by which the module knows it, of 25 bits.
    fn new_handle(&mut self, class: ClassId, handle: u32) -> Result<Object, Fault>;

    /// Holds a value until its [release](Self::release), such as a function to call when a button is pressed.
    fn keep(&mut self, value: Value) -> Result<Kept, Fault>;
    fn kept(&self, kept: &Kept) -> Value;
    /// Lets go of a value, also of the one that [`Self::kept`] gave.
    fn release(&mut self, kept: Kept);

    /// Writes a value as `print` shows it. It asks no function of the script, so every object is `[object Object]`, but for
    /// an error: `name: message`.
    fn show(&self, value: Value, write: &mut dyn FnMut(&[u8])) -> Result<(), Fault>;
    /// Says what the error is about with which the module ends the script: its [subject](crate::Script::subject).
    fn blame(&mut self, name: &str);
    /// The same of a text that the script has.
    fn blame_text(&mut self, text: Text);
    /// The bytes that are free.
    fn room(&self) -> usize;
}

/// Values as Rust types.
impl dyn Values + '_ {
    /// An argument of the call that the script waits for. The first one is number 0.
    pub fn argument<T: Argument>(&self, index: u8) -> Result<T, Fault> {
        let value = self.given(index as usize).unwrap_or(Value::UNDEFINED);
        Site::Argument(index).read(self, value)
    }

    /// The number of the object that the function was called on.
    pub fn this(&self, class: ClassId) -> Result<u32, Fault> {
        let this = self.this_value();
        let wrong = || Fault::WrongThis { wanted: Kind::Object, given: self.kind(this) };
        self.handle(this, class).ok_or_else(wrong)
    }

    /// Reads a value as a Rust type, such as an element of a list.
    pub fn read_as<T: Argument>(&self, value: Value) -> Option<T> {
        if value.is_nothing() { T::missing() } else { T::read(self, value) }
    }

    /// A field of an object, such as an option for a module. An error is about its name.
    pub fn field<T: Argument>(&mut self, object: Object, name: &str) -> Result<T, Fault> {
        let value = self.get(object, name)?;
        let result = Site::Field.read(self, value);
        if result.is_err() {
            self.blame(name);
        }
        result
    }
}

/// A value that the host holds for as long as it wants. It gives it back with [`Values::release`].
#[derive(PartialEq, Eq, Debug)]
pub struct Kept(usize);

/// The fields of an object that the host has not read yet.
pub struct Fields {
    object: Object,
    cursor: Option<Value>,
}

/// A Rust type that an argument, a field or an element is read as.
pub trait Argument: Sized {
    const KIND: Kind;

    /// Nothing when the value is of another kind, or out of range.
    fn read(values: &dyn Values, value: Value) -> Option<Self>;

    /// What it is when the script left it out, if it may.
    fn missing() -> Option<Self> {
        None
    }

    /// Whether [`Self::KIND`] is what was missing.
    fn fits(kind: Kind) -> bool {
        kind == Self::KIND
    }
}

/// What the script may leave out.
impl<T: Argument> Argument for Option<T> {
    const KIND: Kind = T::KIND;

    fn read(values: &dyn Values, value: Value) -> Option<Self> {
        T::read(values, value).map(Some)
    }

    fn missing() -> Option<Self> {
        Some(None)
    }

    fn fits(kind: Kind) -> bool {
        T::fits(kind)
    }
}

impl Argument for f64 {
    const KIND: Kind = Kind::Number;

    fn read(values: &dyn Values, value: Value) -> Option<Self> {
        values.number(value)
    }
}

impl Argument for i32 {
    const KIND: Kind = Kind::Number;

    /// Cuts a fraction off.
    fn read(values: &dyn Values, value: Value) -> Option<Self> {
        let number = values.number(value)?;
        i32::try_from(number::whole(number)).ok().filter(|_| !number.is_nan())
    }
}

impl Argument for u32 {
    const KIND: Kind = Kind::Number;

    /// Cuts a fraction off.
    fn read(values: &dyn Values, value: Value) -> Option<Self> {
        let number = values.number(value)?;
        u32::try_from(number::whole(number)).ok().filter(|_| !number.is_nan())
    }
}

impl Argument for bool {
    const KIND: Kind = Kind::Boolean;

    fn read(_: &dyn Values, value: Value) -> Option<Self> {
        match value {
            Value::TRUE => Some(true),
            Value::FALSE => Some(false),
            _ => None,
        }
    }
}

/// Any value but `undefined` and `null`.
impl Argument for Value {
    const KIND: Kind = Kind::Object;

    fn read(_: &dyn Values, value: Value) -> Option<Self> {
        Some(value)
    }
}

macro_rules! handles {
    ($($(#[$note:meta])* $name:ident = $kind:ident $(| $other:ident)*;)*) => {$(
        $(#[$note])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub struct $name(pub(crate) Value);

        impl Argument for $name {
            const KIND: Kind = Kind::$kind;

            fn read(values: &dyn Values, value: Value) -> Option<Self> {
                Self::fits(values.kind(value)).then_some(Self(value))
            }

            fn fits(kind: Kind) -> bool {
                matches!(kind, Kind::$kind $(| Kind::$other)*)
            }
        }

        impl From<$name> for Value {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    )*};
}

handles! {
    /// A text, for [`Values::text`].
    Text = Text;
    /// An `ArrayBuffer` or a typed array, for [`Values::bytes`].
    Bytes = Buffer | View;
    /// An array, for [`Values::length`] and [`Values::element`].
    List = Array;
    /// An object, for [`Values::get`] and [`Values::set`].
    Object = Object;
    /// A function, for [`Script::call`](crate::Script::call). It may be one of the host's own.
    Function = Function | Foreign;
}

/// The texts that stand for the values of a type, such as `"8n1"` for how a serial port speaks.
pub trait Choice: Copy + 'static {
    const CHOICES: &'static [(&'static str, Self)];
}

/// One of the texts of a [`Choice`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OneOf<C>(pub C);

impl<C: Choice> Argument for OneOf<C> {
    const KIND: Kind = Kind::Text;

    fn read(values: &dyn Values, value: Value) -> Option<Self> {
        let text = values.text(Text::read(values, value)?);
        C::CHOICES.iter().find(|choice| choice.0.as_bytes() == text).map(|choice| Self(choice.1))
    }
}

/// Where the host found a value.
#[derive(Clone, Copy)]
enum Site {
    Argument(u8),
    Field,
}

impl Site {
    /// Reads the value, or says what is wrong with it.
    fn read<T: Argument>(self, values: &dyn Values, value: Value) -> Result<T, Fault> {
        if value.is_nothing() {
            return T::missing().ok_or(match self {
                Self::Argument(index) => Fault::MissingArgument(index),
                Self::Field => Fault::MissingField,
            });
        }
        T::read(values, value).ok_or_else(|| {
            let (wanted, given) = (T::KIND, values.kind(value));
            match self {
                Self::Argument(index) if T::fits(given) => Fault::BadArgument(index),
                Self::Argument(index) => Fault::WrongArgument { index, wanted, given },
                Self::Field if T::fits(given) => Fault::BadField,
                Self::Field => Fault::WrongField { wanted, given },
            }
        })
    }
}

impl Values for Machine<'_> {
    fn kind(&self, value: Value) -> Kind {
        self.kind(value)
    }

    fn number(&self, value: Value) -> Option<f64> {
        self.number(value)
    }

    fn text(&self, text: Text) -> &[u8] {
        self.text(text.0).unwrap_or_default()
    }

    fn bytes(&self, bytes: Bytes) -> &[u8] {
        self.bytes(bytes.0)
    }

    fn length(&self, list: List) -> usize {
        self.array_length(list.0).unwrap_or(0)
    }

    fn element(&self, list: List, index: usize) -> Value {
        self.element(list.0, index)
    }

    fn given(&self, index: usize) -> Option<Value> {
        self.argument(index)
    }

    fn this_value(&self) -> Value {
        self.this_of_host()
    }

    fn handle(&self, value: Value, class: ClassId) -> Option<u32> {
        self.look(|machine| machine.handle(value, class.0))
    }

    fn get(&mut self, object: Object, name: &str) -> Result<Value, Fault> {
        self.make(|machine| {
            let key = machine.key_of(name)?;
            let value = machine.get(object.0, key)?;
            // The host cannot wait for a function of the script.
            if machine.getter(value).is_some() { Err(machine.unknown(key, Fault::BadField)) } else { Ok(value) }
        })
    }

    fn set(&mut self, object: Object, name: &str, value: Value) -> Result<(), Fault> {
        self.attempt(|machine| {
            let name = machine.key_of(name)?;
            match machine.set(object.0, name, value)? {
                Some(_) => Err(machine.unknown(name, Fault::BadField)),
                None => Ok(()),
            }
        })
    }

    fn fields(&self, object: Object) -> Fields {
        Fields { object, cursor: Some(Value::int(0)) }
    }

    fn next_field(&mut self, fields: &mut Fields) -> Result<Option<(Text, Value)>, Fault> {
        let Some(cursor) = fields.cursor else { return Ok(None) };
        let Some((key, value, next)) = self.look(|machine| machine.next_key(fields.object.0, cursor, Walked::ALL))
        else {
            return Ok(None);
        };
        let key = self.make(|machine| {
            machine.hold(value)?;
            machine.key_text(key)
        })?;
        fields.cursor = Some(next);
        Ok(Some((Text(key), value)))
    }

    fn global(&self) -> Object {
        Object(Value::prototype(Word::Global))
    }

    fn new_number(&mut self, number: f64) -> Result<Value, Fault> {
        self.make(|machine| machine.new_number(number))
    }

    fn new_text(&mut self, text: &[u8]) -> Result<Value, Fault> {
        self.make(|machine| machine.new_text(text))
    }

    fn new_buffer(&mut self, bytes: &[u8]) -> Result<Value, Fault> {
        self.make(|machine| {
            let buffer = machine.new_buffer(bytes.len())?;
            if let Some(block) = buffer.as_block() {
                machine.memory.write_block(block, bytes);
            }
            Ok(buffer)
        })
    }

    fn new_space(&mut self, is_text: bool, bytes: usize) -> Result<Value, Fault> {
        self.make(|machine| match is_text {
            true => machine.new_letters(Letters::Ascii, bytes).map(Value::block),
            false => machine.new_buffer(bytes),
        })
    }

    fn fill(&mut self, space: Value, from: usize, bytes: &[u8]) {
        let Some(block) = space.as_block() else { return };
        let length = self.memory.bytes(block).len();
        let count = bytes.len().min(length.saturating_sub(from));
        self.memory.write(self.memory.span(block).start + from, bytes.get(..count).unwrap_or_default());
        if from + count == length && self.memory.shape(block) == Shape::Text {
            self.memory.set_letters(block, Letters::of(self.memory.bytes(block)));
        }
    }

    fn new_object(&mut self) -> Result<Object, Fault> {
        self.make(|machine| machine.new_object(Value::prototype(Word::Object))).map(Object)
    }

    fn new_list(&mut self) -> Result<List, Fault> {
        self.make(|machine| machine.new_array()).map(List)
    }

    fn append(&mut self, list: List, value: Value) -> Result<(), Fault> {
        self.attempt(|machine| machine.append(list.0, value))
    }

    fn replace(&mut self, list: List, index: usize, value: Value) {
        if let Some(array) = list.0.as_block().filter(|_| index < self.length(list)) {
            self.memory.set(array, ARRAY_HEAD + index, value);
        }
    }

    fn new_handle(&mut self, class: ClassId, handle: u32) -> Result<Object, Fault> {
        let object = self.make(|machine| {
            let object = machine.new_object(class.into())?;
            if let Some(block) = object.as_block() {
                machine.memory.set(block, 1, class.into());
                machine.memory.set(block, 2, Value::handle(handle));
            }
            Ok(object)
        })?;
        // Not before it is sure that the host gets this one, or it would hear of the ones that were given up.
        if let Some(block) = object.as_block()
            && self.classes.get(class.0).is_some_and(|class| class.is_owned)
        {
            self.memory.set_owned(block);
        }
        Ok(Object(object))
    }

    fn keep(&mut self, value: Value) -> Result<Kept, Fault> {
        self.attempt(|machine| {
            let list = machine.list(Root::Kept)?;
            let place = machine.first_hole(list);
            machine.set(list, Value::int(place as i32), value)?;
            Ok(Kept(place))
        })
    }

    fn kept(&self, kept: &Kept) -> Value {
        self.element(self.memory.root(Root::Kept), kept.0)
    }

    fn release(&mut self, kept: Kept) {
        self.clear_element(self.memory.root(Root::Kept), kept.0);
        self.memory.is_clean = false;
    }

    fn show(&self, value: Value, write: &mut dyn FnMut(&[u8])) -> Result<(), Fault> {
        self.memory.task.begin_whole();
        let result = self.show(value, write).map_err(|Raised| self.memory.fault());
        self.memory.task.end();
        result
    }

    fn blame(&mut self, name: &str) {
        // Without the memory for it, the error is about nothing.
        let name = self.attempt(|machine| machine.new_text(name.as_bytes())).unwrap_or(Value::UNDEFINED);
        self.memory.set_root(Root::Subject, name);
    }

    fn blame_text(&mut self, text: Text) {
        self.memory.set_root(Root::Subject, text.into());
    }

    fn room(&self) -> usize {
        self.memory.room() * WORD
    }
}

/// What the host does with a script is done in one go, or not at all.
impl Machine<'_> {
    /// Looks for something, which takes no memory.
    fn look<T>(&self, act: impl FnOnce(&Self) -> Result<Option<T>, Raised>) -> Option<T> {
        self.memory.task.begin_whole();
        let result = act(self);
        self.memory.task.end();
        result.ok().flatten()
    }

    pub fn attempt<T>(&mut self, act: impl FnOnce(&mut Self) -> Result<T, Raised>) -> Result<T, Fault> {
        self.memory.begin_whole();
        let result = act(self);
        self.memory.end_whole(result)
    }

    /// Makes a value for the host, and holds it until code of the script runs again.
    fn make(&mut self, make: impl FnOnce(&mut Self) -> Result<Value, Raised>) -> Result<Value, Fault> {
        self.memory.begin_whole();
        let made = make(self);
        self.made(made)
    }

    /// The part of it that is the same for everything that is made, so that it is there once.
    #[inline(never)]
    fn made(&mut self, made: Result<Value, Raised>) -> Result<Value, Fault> {
        let held = made.and_then(|value| self.hold(value).map(|()| value));
        self.memory.end_whole(held)
    }

    fn hold(&mut self, value: Value) -> Result<(), Raised> {
        if value.is_in_memory() {
            let list = self.list(Root::Held)?;
            self.append(list, value)?;
        }
        Ok(())
    }

    /// A list among the roots, which is made when it is first needed.
    fn list(&mut self, root: Root) -> Result<Value, Raised> {
        let list = self.memory.root(root);
        if list.as_block().is_some_and(|list| self.memory.shape(list) == Shape::Array) {
            return Ok(list);
        }
        let list = self.new_array()?;
        self.memory.set_root(root, list);
        Ok(list)
    }

    fn key_of(&mut self, name: &str) -> Result<Value, Raised> {
        let name = self.new_text(name.as_bytes())?;
        self.key(name)
    }

    /// The next object that the host has to let go of: its class, and its number there.
    pub fn next_dropped(&mut self) -> Option<(ClassId, u32)> {
        if !self.memory.collection.is_over() {
            // It is putting them in a line.
            return None;
        }
        let (class, handle) = self.memory.take_gone()?;
        match (class.tag(), handle.tag()) {
            (Tag::Class(class), Tag::Handle(handle)) => Some((ClassId(class), handle)),
            _ => None,
        }
    }
}
