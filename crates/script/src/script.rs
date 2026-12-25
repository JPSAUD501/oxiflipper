// SPDX-License-Identifier: GPL-3.0-only

use crate::code::TEXT_HEAD;
use crate::fault::{Failure, Fault, Raised};
use crate::host::{Argument, Bytes, Function, Host, List, Member, Object, Site, Table, Text};
use crate::machine::{Machine, Stop};
use crate::memory::{Memory, Root, WORD};
use crate::parser::Parser;
use crate::value::{Kind, Spot, Tag, Value};

/// What [`Script::run`] came to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event<F, E> {
    /// The steps are used up. The script goes on with the next run.
    Paused,
    /// The script calls a function of the host, and waits for [`Script::answer`] or [`Script::fail`].
    Call(F),
    /// The file, or the function that the host called, is done.
    Returned(Value),
    /// No script reaches an object of the host any more: the function of its class that hears of it, and its number.
    Dropped(F, u32),
    /// The script is over. [`Script::place`] and [`Script::subject`] say where and what.
    Failed(Failure<E>),
    /// There is nothing to run until the host answers, or calls a function.
    Idle,
}

/// Where a call stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place<'s> {
    pub file: &'s [u8],
    pub line: u32,
}

/// A value that the host holds for as long as it wants. It gives it back with [`Script::release`].
#[derive(PartialEq, Eq, Debug)]
pub struct Kept(usize);

/// A script and everything that it made, in one block of memory. To stop it, the host lets go of it, and of the objects
/// that it did not hear of in an [`Event::Dropped`] yet.
///
/// A value that the host makes, or gets from here, lives until the next [run](Self::run), and an argument until its call is
/// answered. For longer the host [keeps](Self::keep) it.
pub struct Script<'m, H: Host> {
    machine: Machine<'m>,
    /// The file that is read, or the one that made no sense.
    parser: Option<Parser>,
    unit: u8,
    /// What the host did, for the next run to tell.
    pending: Option<Result<Stop, Failure<H::Fault>>>,
    is_over: bool,
    /// The last field that was not as the host wants it.
    field: Option<&'static str>,
}

impl<'m, H: Host> Script<'m, H> {
    /// A script takes up to 256 KB. With less than 1 KB it does not get far, and with more one [run](Self::run) can take
    /// longer.
    pub fn new(memory: &'m mut [u8]) -> Result<Self, Fault> {
        let machine = Machine::new(Memory::new(memory), Table::<H>::NAMES);
        let mut script = Self { machine, parser: None, unit: 0, pending: None, is_over: false, field: None };
        let global = script.attempt(0, Value::UNDEFINED, |machine| machine.new_object(Value::NULL))?;
        script.machine.memory.set_root(Root::Global, global);
        Ok(script)
    }

    /// Ends the script, and gives its memory back for another one.
    pub fn end(self) -> &'m mut [u8] {
        self.machine.memory.end()
    }

    /// Lets the script go on after an [`Event::Failed`]: what ran is over, and the names and all that they have are still
    /// there. For whoever runs one line after the other.
    pub fn forgive(&mut self) {
        (self.parser, self.pending, self.field, self.is_over) = (None, None, None, false);
        self.machine.forget_calls();
    }

    // Files.

    /// Starts to read a file, whose name is for errors.
    pub fn open(&mut self, name: &[u8]) -> Result<(), Fault> {
        let (unit, parser) = self.attempt(name.len(), Value::UNDEFINED, |machine| {
            let unit = machine.memory.add_unit(TEXT_HEAD + name.len())?;
            Ok((unit, Parser::new(&mut machine.memory, name)?))
        })?;
        self.unit = unit;
        self.parser = Some(parser);
        self.machine.memory.set_root(Root::File, Value::text(Spot { unit, at: 0 }));
        Ok(())
    }

    /// The next bytes of the file, which can come in pieces of any size. It reads for about as long as [`Self::run`] takes
    /// for so many steps, and says how many of the bytes it took. The host gives the others again, and no byte that was
    /// taken. It can be none, when what it did was to look for memory.
    ///
    /// Between two pieces the host can [call](Self::call) a function, and goes on with the file when that has returned.
    #[must_use]
    pub fn read(&mut self, bytes: &[u8], steps: u32) -> usize {
        match &mut self.parser {
            Some(parser) => {
                self.machine.memory.use_unit(self.unit);
                parser.read(&mut self.machine.memory, bytes, steps)
            }
            None => bytes.len(),
        }
    }

    /// Runs the file that was read to its end. Its names go to the object, and are looked for there first. Without one
    /// they are for every file. What was wrong with the file is the next event.
    pub fn start(&mut self, names: Option<Object>) {
        let Some(parser) = &mut self.parser else { return };
        let names = names.map_or(self.machine.memory.root(Root::Global), Value::from);
        self.machine.memory.use_unit(self.unit);
        let result = parser.finish(&mut self.machine.memory).and_then(|()| {
            self.parser = None;
            self.machine.memory.set_root(Root::File, Value::UNDEFINED);
            self.machine.enter_file(self.unit, names)
        });
        if let Err(Raised) = result {
            self.pending = Some(Err(self.machine.memory.fault().into()));
        }
    }

    // Running.

    /// Runs the script for about so many steps, and comes back, whatever the script is.
    ///
    /// A step takes up to a thousand instructions of the chip. What takes longer, such as joining two long texts, counts for
    /// as many steps as that is, but it is not cut in two. So a run can go past its end by one such thing. The longest that
    /// was found makes a view of a list of fractions that fills the memory: 32 instructions for each byte of it. With 48 KB
    /// that is 1.6 million, or 32 ms at 64 MHz, which is just inside a frame, and with more memory it is not. The
    /// instructions were counted on a model of this core, and the time assumes 1.3 cycles for each.
    ///
    /// Looking for memory is a turn of its own and takes about half as long. No call of a script does it twice, and none
    /// that was measured takes longer than that one.
    pub fn run(&mut self, steps: u32) -> Event<H::Function, H::Fault> {
        self.machine.memory.set_root(Root::Held, Value::UNDEFINED);
        if let Some((function, handle)) = self.next_dropped() {
            return Event::Dropped(function, handle);
        }
        let result = match self.pending.take() {
            Some(result) => result,
            None if self.is_over || self.machine.is_idle() || self.machine.is_waiting() => return Event::Idle,
            None => self.machine.run(steps).map_err(|Raised| self.machine.memory.fault().into()),
        };
        match result {
            Ok(Stop::Paused) => Event::Paused,
            Ok(Stop::Returned(value)) => Event::Returned(value),
            Ok(Stop::Call(class, item)) => {
                match H::CLASSES.get(class as usize).and_then(|class| class.members.get(item as usize)) {
                    Some((_, Member::Function(function))) => Event::Call(*function),
                    _ => Event::Idle,
                }
            }
            Err(failure) => {
                let is_field =
                    |fault| matches!(fault, Fault::MissingField | Fault::WrongField { .. } | Fault::BadField);
                if !matches!(failure, Failure::Script(fault) if is_field(fault)) {
                    self.field = None;
                }
                self.is_over = true;
                Event::Failed(failure)
            }
        }
    }

    fn next_dropped(&mut self) -> Option<(H::Function, u32)> {
        while self.machine.memory.gone > 0 {
            let memory = &mut self.machine.memory;
            let block = memory.next_gone()?;
            let (class, handle) = (memory.get(block, 1).tag(), memory.get(block, 2).tag());
            memory.forget(block);
            if let (Tag::Class(class), Tag::Handle(handle)) = (class, handle)
                && let Some(function) = H::CLASSES.get(class as usize).and_then(|class| class.dropped)
            {
                return Some((function, handle));
            }
        }
        None
    }

    /// Finds everything that the script does not reach any more. The machine does it when memory runs out, and a host
    /// that waits for an [`Event::Dropped`] can do it earlier.
    pub fn collect(&mut self) {
        self.machine.memory.collect();
    }

    /// Gives the script what the function that it called came to, now or any time later. It does nothing while no function
    /// waits, also when one that the host [called](Self::call) in the meantime has not returned.
    pub fn answer(&mut self, value: impl Into<Value>) {
        if self.machine.is_waiting() {
            self.pending = self.machine.leave(value.into()).map(Ok);
        }
    }

    /// Ends the script because of the function that it called.
    pub fn fail(&mut self, failure: impl Into<Failure<H::Fault>>) {
        self.pending = Some(Err(failure.into()));
    }

    /// Calls a function of the script, also while the script waits for an answer or is paused. The next runs run it and
    /// nothing else, up to its [`Event::Returned`]. Between two calls there is a run.
    pub fn call(&mut self, function: Function, this: Value, arguments: &[Value]) {
        let enter = |machine: &mut Machine| machine.enter(function.into(), this, arguments);
        if let Err(fault) = self.attempt(arguments.len() * WORD, Value::UNDEFINED, enter) {
            self.pending = Some(Err(fault.into()));
        }
    }

    // Errors.

    /// Where the script stands: the line that runs, the one that called its function, and so on.
    pub fn place(&self, index: usize) -> Option<Place<'_>> {
        let (spot, line) = match &self.parser {
            Some(parser) if index == 0 => (Spot { unit: self.unit, at: 0 }, parser.wrong_line()),
            _ => {
                let spot = self.machine.place(index - self.parser.is_some() as usize)?;
                (spot, self.machine.line(spot))
            }
        };
        let file = self.machine.text(Value::text(Spot { at: 0, ..spot })).unwrap_or_default();
        Some(Place { file, line })
    }

    /// What a [`Fault`] is about.
    pub fn subject(&self) -> &[u8] {
        match (&self.parser, self.field) {
            (Some(parser), _) => parser.near(),
            (_, Some(field)) => field.as_bytes(),
            _ => self.machine.text(self.machine.memory.root(Root::Subject)).unwrap_or_default(),
        }
    }

    // Reading values.

    /// An argument of the call that the script waits for. The first one is number 0.
    pub fn argument<T: Argument>(&self, index: u8) -> Result<T, Fault> {
        let value = self.machine.argument(index as usize).unwrap_or(Value::UNDEFINED);
        Site::Argument(index).read(self, value)
    }

    /// Every argument of the call, for a function that takes any number of them.
    pub fn arguments(&self) -> impl Iterator<Item = Value> + '_ {
        (0..).map_while(|index| self.machine.argument(index))
    }

    /// The number of the object that the function was called on.
    pub fn this(&self, class: H::Class) -> Result<u32, Fault> {
        let this = self.machine.this();
        let wrong = || Fault::WrongThis { wanted: Kind::Object, given: self.kind(this) };
        self.handle(this, class).ok_or_else(wrong)
    }

    /// The number that [`Self::new_handle`] gave to an object of this class.
    pub fn handle(&self, value: Value, class: H::Class) -> Option<u32> {
        self.machine.handle(value, Self::class(class))
    }

    pub fn kind(&self, value: Value) -> Kind {
        self.machine.kind(value)
    }

    pub(crate) fn number(&self, value: Value) -> Option<f64> {
        self.machine.number(value)
    }

    pub fn text(&self, text: Text) -> &[u8] {
        self.machine.text(text.0).unwrap_or_default()
    }

    pub fn bytes(&self, bytes: Bytes) -> &[u8] {
        self.machine.bytes(bytes.0)
    }

    pub fn length(&self, list: List) -> usize {
        self.machine.array_length(list.0).unwrap_or(0)
    }

    /// An element of a list, or `undefined`.
    pub fn element(&self, list: List, index: usize) -> Value {
        self.machine.element(list.0, index)
    }

    /// Reads a value as a Rust type, such as an element of a list.
    pub fn read_as<T: Argument>(&self, value: Value) -> Option<T> {
        if value.is_nothing() { T::missing() } else { T::read(self, value) }
    }

    /// A field of an object, such as an option for a module.
    pub fn field<T: Argument>(&mut self, object: Object, name: &'static str) -> Result<T, Fault> {
        let value = self.make(name.len(), |machine| {
            let name = machine.key_of(name)?;
            machine.get(object.0, name)
        })?;
        let result = Site::Field.read(self, value);
        if result.is_err() {
            self.field = Some(name);
        }
        result
    }

    /// The fields of an object that are its own, from the newest to the oldest one, for [`Self::next_field`].
    pub fn fields(&self, object: Object) -> Fields {
        Fields { object, cursor: self.machine.first_key(object.0) }
    }

    /// The next field and its value. An object can have thousands, and the host says how many of them it reads at a time.
    pub fn next_field(&mut self, fields: &mut Fields) -> Result<Option<(Text, Value)>, Fault> {
        let object = fields.object.0;
        let Some((key, value, next)) = fields.cursor.and_then(|cursor| self.machine.next_key(object, cursor)) else {
            return Ok(None);
        };
        let key = self.make(0, |machine| {
            let key = machine.key_text(key)?;
            machine.hold(value)?;
            Ok(key)
        })?;
        fields.cursor = Some(next);
        Ok(Some((Text(key), value)))
    }

    /// Writes a value as `print` shows it. An object has no text.
    pub fn show(&self, value: Value, write: &mut dyn FnMut(&[u8])) -> Result<(), Fault> {
        self.told(self.machine.show(value, write))
    }

    // Making values.

    pub fn new_number(&mut self, number: f64) -> Result<Value, Fault> {
        self.make(0, |machine| machine.new_number(number))
    }

    pub fn new_text(&mut self, text: &[u8]) -> Result<Value, Fault> {
        self.make(text.len(), |machine| machine.new_text(text))
    }

    /// An `ArrayBuffer` with these bytes.
    pub fn new_buffer(&mut self, bytes: &[u8]) -> Result<Value, Fault> {
        let value = self.make(bytes.len(), |machine| machine.new_buffer(bytes.len()))?;
        if let Some(block) = value.as_block() {
            let place = self.machine.memory.span(block).start;
            self.machine.memory.write(place, bytes);
        }
        Ok(value)
    }

    pub fn new_list(&mut self) -> Result<List, Fault> {
        self.make(0, |machine| machine.new_array()).map(List)
    }

    pub fn append(&mut self, list: List, value: Value) -> Result<(), Fault> {
        self.attempt(0, list.0, |machine| machine.append(list.0, value))
    }

    pub fn new_object(&mut self) -> Result<Object, Fault> {
        self.make(0, |machine| machine.new_object(Value::NULL)).map(Object)
    }

    /// The names that every file of the script sees.
    pub fn global(&self) -> Object {
        Object(self.machine.memory.root(Root::Global))
    }

    pub fn set(&mut self, object: Object, name: &str, value: Value) -> Result<(), Fault> {
        self.attempt(name.len(), object.0, |machine| {
            let name = machine.key_of(name)?;
            machine.set(object.0, name, value)
        })
    }

    fn class(class: H::Class) -> u8 {
        // The first class has the global names and makes no object, so a class that is not in the list is an empty one.
        H::CLASSES.iter().position(|other| other.name == class).map_or(u8::MAX, |index| index as u8)
    }

    /// A module as an object. It takes no memory of the script, and so the script cannot write to it.
    pub fn module(&self, class: H::Class) -> Value {
        Value::class(Self::class(class))
    }

    /// An object with the members of a class, and a number by which the host knows it, of 25 bits.
    pub fn new_handle(&mut self, class: H::Class, handle: u32) -> Result<Object, Fault> {
        let class = Self::class(class);
        let is_owned = H::CLASSES.get(class as usize).is_some_and(|class| class.dropped.is_some());
        let object = self.make(0, |machine| machine.new_handle(class, handle))?;
        // Not before it is sure that the host gets this one, or it would hear of the ones that were given up.
        if let Some(block) = object.as_block().filter(|_| is_owned) {
            self.machine.memory.set_owned(block);
        }
        Ok(Object(object))
    }

    /// Holds a value until its [release](Self::release), such as a function to call when a button is pressed.
    pub fn keep(&mut self, value: Value) -> Result<Kept, Fault> {
        self.attempt(0, self.machine.memory.root(Root::Kept), |machine| machine.keep(value)).map(Kept)
    }

    pub fn kept(&self, kept: &Kept) -> Value {
        self.machine.element(self.machine.memory.root(Root::Kept), kept.0)
    }

    /// Lets go of a value, also of the one that [`Self::kept`] gave.
    pub fn release(&mut self, kept: Kept) {
        self.machine.clear_element(self.machine.memory.root(Root::Kept), kept.0);
    }

    /// The bytes that are free without collecting.
    pub fn room(&self) -> usize {
        self.machine.memory.room() * WORD
    }

    fn told<T>(&self, result: Result<T, Raised>) -> Result<T, Fault> {
        result.map_err(|Raised| self.machine.memory.fault())
    }

    /// Makes a value for the host, and holds it up to the next run.
    fn make(&mut self, bytes: usize, make: impl Fn(&mut Machine) -> Result<Value, Raised>) -> Result<Value, Fault> {
        self.attempt(bytes, self.machine.memory.root(Root::Held), |machine| {
            let value = make(machine)?;
            machine.hold(value)?;
            Ok(value)
        })
    }

    /// Does something for the host, and again when there was no room at first. What it makes comes to about so many bytes,
    /// and the block that grows for it may have to move: after a collection there is room for that, or there is none.
    fn attempt<T>(
        &mut self,
        bytes: usize,
        grows: Value,
        act: impl Fn(&mut Machine) -> Result<T, Raised>,
    ) -> Result<T, Fault> {
        let most = bytes.div_ceil(WORD) + grows.as_block().map_or(0, |block| self.machine.memory.words(block)) + SMALL;
        let depth = self.machine.memory.depth;
        self.machine.memory.begin();
        let mut result = act(&mut self.machine);
        if result.is_err() {
            self.machine.memory.depth = depth;
            if self.machine.memory.make_room(most) {
                self.machine.memory.begin();
                result = act(&mut self.machine);
            }
        }
        self.told(result)
    }
}

/// The words of all the small things that one call of the host makes.
const SMALL: usize = 64;

/// The fields of an object that the host has not read yet.
pub struct Fields {
    object: Object,
    cursor: Option<Value>,
}

/// The part of the door that is the same for every host.
impl Machine<'_> {
    /// Holds what the host has, up to the next run.
    fn hold(&mut self, value: Value) -> Result<(), Raised> {
        if matches!(value.tag(), Tag::Block(_) | Tag::Text(_) | Tag::Function(_)) {
            let list = self.list(Root::Held)?;
            self.append(list, value)?;
        }
        Ok(())
    }

    /// A list among the roots, which is made when it is first needed.
    fn list(&mut self, root: Root) -> Result<Value, Raised> {
        if self.memory.root(root) == Value::UNDEFINED {
            let list = self.new_array()?;
            self.memory.set_root(root, list);
        }
        Ok(self.memory.root(root))
    }

    fn key_of(&mut self, name: &str) -> Result<Value, Raised> {
        let name = self.new_text(name.as_bytes())?;
        self.key(name)
    }

    fn new_handle(&mut self, class: u8, handle: u32) -> Result<Value, Raised> {
        let value = self.new_object(Value::class(class))?;
        if let Some(block) = value.as_block() {
            self.memory.set(block, 1, Value::class(class));
            self.memory.set(block, 2, Value::handle(handle));
        }
        Ok(value)
    }

    fn keep(&mut self, value: Value) -> Result<usize, Raised> {
        let list = self.list(Root::Kept)?;
        let place = self.first_hole(list);
        self.set(list, Value::int(place as i32), value)?;
        Ok(place)
    }
}

#[cfg(test)]
mod tests {
    use std::format;
    use std::vec;

    use super::*;
    use crate::host::Class;

    struct Nobody;

    impl Host for Nobody {
        type Function = ();
        type Class = ();
        type Fault = ();
        const CLASSES: &'static [Class<(), ()>] = &[];
    }

    /// Reads a file one byte at a time, and says what the longest one took.
    fn longest_byte(script: &mut Script<Nobody>, source: &str) -> u32 {
        script.open(b"a.js").expect("there is memory");
        let mut longest = 0;
        for byte in source.as_bytes() {
            while script.read(&[*byte], 1) == 0 {
                longest = longest.max(script.machine.memory.work());
            }
            longest = longest.max(script.machine.memory.work());
        }
        longest
    }

    /// One token can close hundreds of things, and each of them writes code. With hardly any memory left, that was a
    /// collection for each.
    #[test]
    fn a_token_collects_once_however_much_it_closes() {
        const SIZE: usize = 16 * 1024;
        for closed in (300..1000).step_by(50) {
            // From a memory that is too full for the file to one that has room for it.
            for full in (0..SIZE).step_by(212) {
                let mut memory = vec![0; SIZE];
                let mut script = Script::<Nobody>::new(&mut memory).expect("there is memory");
                let Ok(bytes) = script.new_buffer(&vec![0; full]) else { continue };
                let Ok(_kept) = script.keep(bytes) else { continue };
                let longest = longest_byte(&mut script, &format!("{}1;;", "x*=".repeat(closed)));
                assert!(longest < SIZE as u32, "{closed} closed with {full} bytes in use: {longest}");
            }
        }
    }
}
