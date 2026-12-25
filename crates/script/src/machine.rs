// SPDX-License-Identifier: GPL-3.0-only

//! Runs the code of a script, a step at a time.
//!
//! Everything that a running script holds is on the stack in its memory, as [`Value`]s, so the collector sees it all:
//!
//! ```text
//! this | function | arguments | where to go on, frame before | scope | names of the function | values of the expression
//! What the host calls has one word more below `this`: the call that it came in front of, if there was one.
//! ```
//!
//! The reader has worked out where each name is, so a step finds it by its place. A name that a function inside uses is not
//! in the frame but in a [scope](crate::memory::Shape::Scope), which lives for as long as something reaches it. Only what a
//! file does not have itself is looked for by its name: at the top of the other files, and then among the global names.

use crate::code::{Count, FILE_NAME, IS_CONSTANT, IS_HIDDEN, NAME, NAMES_HEAD, Step, TEXT_HEAD, name_value};
use crate::fault::{Fault, Missing, Raised};
use crate::memory::{HEADROOM, Memory, Root, Shape, UnitWord, WORD};
use crate::object::{COMPARED, Names, Search};
use crate::value::{Kind, Spot, Tag, Value};
use crate::word::Word;

/// Why the machine stands still.
pub(crate) enum Stop {
    Paused,
    /// The script waits for a function of the host.
    Call(u8, u8),
    /// What the host started is done.
    Returned(Value),
}

/// Where the scope is in a frame, and the names of the function.
const SCOPE: usize = 2;
const LOCALS: usize = 3;
/// The frame was started by the host.
const FROM_HOST: i32 = 1 << 24;
/// What a step takes by itself, in the measure of [`Memory::add_work`].
pub(crate) const STEP: u32 = 8;
/// More arguments than the word of a frame has room for.
const MOST_ARGUMENTS: usize = 1 << 14;

/// A function on the stack that is to be called: how many arguments are above it, and the flags of its frame.
#[derive(Clone, Copy)]
struct Call {
    count: usize,
    flags: i32,
}

impl Call {
    fn to_value(call: Option<Self>) -> Value {
        call.map_or(Value::UNDEFINED, |call| Value::int(call.count as i32 | call.flags))
    }

    fn from_value(value: Value) -> Option<Self> {
        value.as_int().map(|bits| Self { count: (bits & !FROM_HOST) as usize, flags: bits & FROM_HOST })
    }
}

pub(crate) struct Machine<'m> {
    pub memory: Memory<'m>,
    pub names: &'static dyn Names,
    pc: usize,
    unit: u8,
    /// Where the frame is on the stack, or 0.
    frame: usize,
    /// What the next step calls, instead of what the code says.
    next: Option<Call>,
}

/// Where a name was found.
enum Found {
    /// At the top of a file.
    Top(Top),
    /// In an object.
    Field(u16),
}

/// A name at the top of a file: which one, where its entry is, and what is there.
#[derive(Clone, Copy)]
struct Top {
    unit: u8,
    index: usize,
    entry: usize,
    name: Value,
    flags: u8,
}

fn number_of(value: Value) -> usize {
    value.as_int().unwrap_or(0) as usize
}

impl<'m> Machine<'m> {
    pub fn new(memory: Memory<'m>, names: &'static dyn Names) -> Self {
        Self { memory, names, pc: 0, unit: 0, frame: 0, next: None }
    }

    /// The value so far below the top of the stack.
    pub fn below(&self, count: usize) -> Value {
        self.memory.stack(self.memory.depth.wrapping_sub(count + 1))
    }

    pub fn set_below(&mut self, count: usize, value: Value) {
        self.memory.set_stack(self.memory.depth.wrapping_sub(count + 1), value);
    }

    /// Takes the operands of a step away, and puts its value there.
    fn replace(&mut self, count: usize, value: Value) {
        self.memory.depth -= count - 1;
        self.set_below(0, value);
    }

    // Frames.

    /// Has the next step call a function for the host.
    pub fn enter(&mut self, function: Value, this: Value, arguments: &[Value]) -> Result<(), Raised> {
        if arguments.len() >= MOST_ARGUMENTS {
            return Err(self.memory.raise(Fault::TooLarge));
        }
        self.memory.need(arguments.len() + HEADROOM)?;
        for &value in [Call::to_value(self.next), this, function].iter().chain(arguments) {
            self.memory.push(value);
        }
        self.next = Some(Call { count: arguments.len(), flags: FROM_HOST });
        Ok(())
    }

    /// Hands to the host what a function came to that it called. The script goes on with what it was about to do.
    fn give(&mut self, value: Value) -> Stop {
        self.next = Call::from_value(self.memory.pop());
        self.memory.set_root(Root::Returned, value);
        Stop::Returned(value)
    }

    /// Runs a file.
    pub fn enter_file(&mut self, unit: u8) -> Result<(), Raised> {
        self.memory.need(HEADROOM)?;
        let start = Spot { unit, at: FILE_NAME };
        for value in [Call::to_value(self.next.take()), Value::UNDEFINED, Value::function(start)] {
            self.memory.push(value);
        }
        self.memory.set_root(Root::Result, Value::UNDEFINED);
        self.push_frame(0, FROM_HOST, Value::UNDEFINED);
        self.go(start);
        Ok(())
    }

    fn push_frame(&mut self, count: usize, flags: i32, scope: Value) {
        let frame = self.memory.depth;
        let down = if self.frame == 0 { 0 } else { frame - self.frame };
        self.memory.push(Value::int(self.pc as i32 | (self.unit as i32) << 16 | flags));
        self.memory.push(Value::int(down as i32 | (count as i32) << 16));
        self.memory.push(scope);
        self.frame = frame;
    }

    /// The frame before another one, or 0.
    fn before(&self, frame: usize) -> usize {
        match number_of(self.memory.stack(frame + 1)) & 0xffff {
            0 => 0,
            down => frame.saturating_sub(down),
        }
    }

    fn scope(&self) -> Value {
        self.memory.stack(self.frame + SCOPE)
    }

    fn set_scope(&mut self, scope: Value) {
        self.memory.set_stack(self.frame + SCOPE, scope);
    }

    fn go(&mut self, spot: Spot) {
        self.pc = spot.at as usize;
        if self.unit != spot.unit {
            self.unit = spot.unit;
        }
        self.memory.use_unit(spot.unit);
    }

    /// How many arguments the frame has.
    fn count(&self, frame: usize) -> usize {
        number_of(self.memory.stack(frame + 1)) >> 16
    }

    fn function(&self, frame: usize) -> Value {
        self.memory.stack(frame - self.count(frame) - 1)
    }

    pub fn this(&self) -> Value {
        if self.frame == 0 {
            return Value::UNDEFINED;
        }
        self.memory.stack(self.frame - self.count(self.frame) - 2)
    }

    pub fn argument(&self, index: usize) -> Option<Value> {
        let count = if self.frame == 0 { 0 } else { self.count(self.frame) };
        (index < count).then(|| self.memory.stack(self.frame - count + index))
    }

    /// Whether the script waits for the host.
    pub fn is_waiting(&self) -> bool {
        self.next.is_none() && self.frame != 0 && matches!(self.function(self.frame).tag(), Tag::Host(..))
    }

    pub fn is_idle(&self) -> bool {
        self.next.is_none() && self.frame == 0
    }

    /// Leaves the frame, with a value for who called it.
    pub fn leave(&mut self, value: Value) -> Option<Stop> {
        let back = number_of(self.memory.stack(self.frame));
        let before = self.before(self.frame);
        self.memory.depth = self.frame - self.count(self.frame) - 2;
        self.frame = before;
        self.go(Spot { unit: (back >> 16) as u8, at: back as u16 });
        if back & FROM_HOST as usize != 0 {
            return Some(self.give(value));
        }
        self.memory.push(value);
        None
    }

    /// The step that each open call stands at, from the innermost one.
    pub fn place(&self, mut index: usize) -> Option<Spot> {
        let mut spot = Spot { unit: self.unit, at: self.pc as u16 };
        let mut frame = self.frame;
        while frame != 0 {
            if !matches!(self.function(frame).tag(), Tag::Host(..)) {
                if index == 0 {
                    return Some(spot);
                }
                index -= 1;
            }
            let back = number_of(self.memory.stack(frame));
            spot = Spot { unit: (back >> 16) as u8, at: back as u16 };
            frame = self.before(frame);
        }
        None
    }

    /// The line of a step that has just run.
    pub fn line(&self, spot: Spot) -> u32 {
        let start = self.memory.unit_start(spot.unit);
        let mut code = self.memory.at(start + FILE_NAME as usize..start + spot.at as usize);
        let mut line = 1;
        while let Some((&step, after)) = code.split_first() {
            let step = Step::from_byte(step);
            let halves = |at: usize| after.get(at..at + 2).map_or(0, |half| u16::from_le_bytes([half[0], half[1]]));
            let size = step.size() + step.tail(halves(0), halves(2));
            match (step, after) {
                (Step::Line, [down, ..]) => line += *down as u32,
                (Step::Lines, [a, b, c, d, ..]) => line += u32::from_le_bytes([*a, *b, *c, *d]),
                _ => {}
            }
            code = after.get(size..).unwrap_or_default();
        }
        line
    }

    /// Calls the function below its arguments.
    fn call(&mut self, Call { count, flags }: Call) -> Result<Option<Stop>, Raised> {
        match self.below(count).tag() {
            Tag::Block(block) if self.memory.shape(block) == Shape::Function => {
                self.call_function(block, count, flags)?
            }
            Tag::Host(class, item) => {
                self.push_frame(count, flags, Value::UNDEFINED);
                return Ok(Some(Stop::Call(class, item)));
            }
            // What it calls is a step of its own, because that can be `apply` again, without an end.
            Tag::Native(Word::Apply) => self.next = Some(Call { count: self.spread(count)?, flags }),
            Tag::Native(word) => {
                let value = self.call_native(word, count)?;
                self.replace(count + 2, value);
                if flags & FROM_HOST != 0 {
                    self.memory.pop();
                    return Ok(Some(self.give(value)));
                }
            }
            _ => return Err(self.memory.raise(Fault::NotCallable)),
        }
        Ok(None)
    }

    fn call_function(&mut self, function: u16, count: usize, flags: i32) -> Result<(), Raised> {
        let spot = self.memory.get(function, 0).as_spot().ok_or_else(|| self.memory.raise(Fault::NotCallable))?;
        let body = self.memory.unit_start(spot.unit) + spot.at as usize;
        let wanted = self.memory.at(body + 1..body + 2).first().copied().unwrap_or(0) as usize;
        self.memory.need(wanted + HEADROOM)?;
        let this = self.memory.get(function, 2);
        if this != Value::EMPTY {
            self.set_below(count + 1, this);
        }
        for _ in count..wanted {
            self.memory.push(Value::EMPTY);
        }
        self.push_frame(count.max(wanted), flags, self.memory.get(function, 1));
        self.go(spot);
        Ok(())
    }

    /// Makes a function whose code is there.
    fn new_function(&mut self, at: u16, this: Value) -> Result<(), Raised> {
        let block = self.memory.allocate(Shape::Function, 3 * WORD)?;
        self.memory.set(block, 0, Value::function(Spot { unit: self.unit, at }));
        self.memory.set(block, 1, self.scope());
        self.memory.set(block, 2, this);
        self.memory.push(Value::block(block));
        Ok(())
    }

    /// `f.apply(object, list)`: puts `object`, `f` and the elements of the list in the place of the call.
    fn spread(&mut self, count: usize) -> Result<usize, Raised> {
        let base = self.memory.depth - count - 2;
        let given = |index| if index < count { self.memory.stack(base + 2 + index) } else { Value::UNDEFINED };
        let (this, list) = (given(0), given(1));
        let length = self.array_length(list).unwrap_or(0);
        if length >= MOST_ARGUMENTS {
            return Err(self.memory.raise(Fault::TooLarge));
        }
        self.memory.need(length + HEADROOM)?;
        self.memory.set_stack(base + 1, self.memory.stack(base));
        self.memory.set_stack(base, this);
        self.memory.depth = base + 2;
        self.memory.add_work(length);
        for index in 0..length {
            self.memory.push(self.element_at(list.as_block().unwrap_or_default(), index));
        }
        Ok(length)
    }

    // Names.

    /// Where the entries of the names at the top of a file are, and how many there are.
    fn tops(&self, unit: u8) -> (usize, usize) {
        let start = self.memory.unit_start(unit) + FILE_NAME as usize;
        let half = |at| self.memory.at(at..at + 2).try_into().map_or(0, u16::from_le_bytes) as usize;
        let at = start + TEXT_HEAD + half(start + 3);
        match self.memory.at(at..at + 1) {
            [step] if *step == Step::Names as u8 => (at + NAMES_HEAD, half(at + 1)),
            _ => (at, 0),
        }
    }

    fn top(&self, unit: u8, index: usize) -> Top {
        let entry = self.tops(unit).0 + index * NAME;
        let (name, flags) = match self.memory.at(entry..entry + NAME) {
            &[a, b, flags] => (name_value(u16::from_le_bytes([a, b]), unit), flags),
            _ => (Value::UNDEFINED, IS_HIDDEN),
        };
        Top { unit, index, entry, name, flags }
    }

    fn top_value(&self, unit: u8, index: usize) -> Value {
        let names = self.memory.unit_word(unit, UnitWord::Names).as_block().unwrap_or_default();
        self.memory.get(names, 1 + index)
    }

    fn set_top(&mut self, unit: u8, index: usize, value: Value) {
        if let Some(names) = self.memory.unit_word(unit, UnitWord::Names).as_block() {
            self.memory.set(names, 1 + index, value);
        }
    }

    /// Finds a name at the top of the files, but for one of them.
    fn find_top(&self, search: &mut Search, but: Option<u8>) -> Option<Top> {
        let mut first = 0;
        while let Some(unit) = self.memory.next_unit(first) {
            first = unit + 1;
            self.memory.add_work(1);
            let seen = self.memory.unit_word(unit, UnitWord::Seen).as_int().unwrap_or(0);
            if seen == 0 || but == Some(unit) {
                continue;
            }
            let (_, count) = self.tops(unit);
            self.memory.add_work(count);
            let found = (0..count).map(|index| self.top(unit, index));
            if let Some(top) = found.into_iter().find(|top| top.flags & IS_HIDDEN == 0 && self.is_it(search, top.name))
            {
                return Some(top);
            }
        }
        None
    }

    fn find(&self, name: Value) -> Result<Option<Found>, Raised> {
        let mut search = self.search(name);
        let own = self.memory.unit_word(self.unit, UnitWord::Names);
        let own = own.as_block().filter(|&names| self.memory.shape(names) == Shape::Object);
        let found = own
            .and_then(|own| self.find_name(own, &mut search))
            .or_else(|| self.find_top(&mut search, None).map(Found::Top))
            .or_else(|| self.find_name(self.memory.root(Root::Global).as_block()?, &mut search));
        self.check(&search)?;
        Ok(found)
    }

    fn find_name(&self, object: u16, search: &mut Search) -> Option<Found> {
        self.find_field(object, search).ok().map(|_| Found::Field(object))
    }

    /// What a script has under a name that is at the top of a file.
    pub fn get_top(&mut self, name: Value) -> Result<Option<Value>, Raised> {
        let mut search = self.search(name);
        let top = self.find_top(&mut search, None);
        self.check(&search)?;
        top.map(|top| self.checked(self.top_value(top.unit, top.index), top.name)).transpose()
    }

    /// Writes such a name, if there is one.
    pub fn put_top(&mut self, name: Value, value: Value) -> Result<bool, Raised> {
        let mut search = self.search(name);
        let top = self.find_top(&mut search, None);
        self.check(&search)?;
        if let Some(top) = top {
            self.write_top(top, value)?;
        }
        Ok(top.is_some())
    }

    fn write_top(&mut self, top: Top, value: Value) -> Result<(), Raised> {
        self.checked(self.top_value(top.unit, top.index), top.name)?;
        if top.flags & IS_CONSTANT != 0 {
            return Err(self.unknown(top.name, Fault::Constant));
        }
        self.set_top(top.unit, top.index, value);
        Ok(())
    }

    /// The value of a name, which has to have one.
    fn checked(&mut self, value: Value, name: Value) -> Result<Value, Raised> {
        if value == Value::EMPTY { Err(self.unknown(name, Fault::TooEarly)) } else { Ok(value) }
    }

    fn load(&mut self, name: Value) -> Result<Value, Raised> {
        self.look_up(name)?.ok_or_else(|| self.unknown(name, Fault::NotDefined))
    }

    /// The value of a name that the file does not have itself, if there is one.
    fn look_up(&mut self, name: Value) -> Result<Option<Value>, Raised> {
        match self.find(name)? {
            Some(Found::Top(top)) => self.checked(self.top_value(top.unit, top.index), name).map(Some),
            Some(Found::Field(object)) => {
                Ok(Some(self.field(object, name).map_or(Value::UNDEFINED, |at| self.memory.get(object, at))))
            }
            None => self.global(name),
        }
    }

    /// What the engine and the host have under a name.
    pub fn global(&mut self, name: Value) -> Result<Option<Value>, Raised> {
        match name.tag() {
            Tag::Known(Word::Global) => Ok(Some(self.memory.root(Root::Global))),
            Tag::Known(Word::NaN) => self.new_number(f64::NAN).map(Some),
            Tag::Known(word) if word.is_global() => Ok(Some(Value::native(word))),
            _ => self.host_member(0, name),
        }
    }

    /// Gives the value on the stack to a name.
    fn store(&mut self, name: Value) -> Result<(), Raised> {
        let value = self.below(0);
        match self.find(name)? {
            Some(Found::Top(top)) => self.write_top(top, value),
            Some(Found::Field(object)) => self.set_field(object, name, value),
            None => {
                self.load(name)?;
                let global = self.memory.root(Root::Global);
                self.set(global, name, value)
            }
        }
    }

    /// Hides the name of this file in the ones before it.
    fn publish(&mut self, index: usize) -> Result<(), Raised> {
        let mut search = self.search(self.top(self.unit, index).name);
        let top = self.find_top(&mut search, Some(self.unit));
        self.check(&search)?;
        if let Some(top) = top {
            self.memory.write(top.entry + 2, &[top.flags | IS_HIDDEN]);
            let seen = number_of(self.memory.unit_word(top.unit, UnitWord::Seen));
            self.memory.set_unit_word(top.unit, UnitWord::Seen, Value::int(seen as i32 - 1));
        }
        Ok(())
    }

    /// The scope so many scopes up.
    fn outer(&self, up: u8) -> u16 {
        let mut scope = self.scope().as_block().unwrap_or_default();
        for _ in 0..up {
            scope = self.memory.get(scope, 0).as_block().unwrap_or_default();
        }
        scope
    }

    /// Where an argument of the function is on the stack.
    fn argument_place(&self, index: u8) -> usize {
        self.frame - self.count(self.frame) + index as usize
    }

    // Steps.

    pub fn run(&mut self, budget: u32) -> Result<Stop, Raised> {
        let mut left = budget.saturating_mul(STEP);
        while left > 0 {
            self.memory.begin();
            let (start, depth, next) = (self.pc, self.memory.depth, self.next);
            match self.step() {
                Ok(Some(stop)) => return Ok(stop),
                Ok(None) => {}
                Err(Raised) => {
                    let end = core::mem::replace(&mut self.pc, start);
                    (self.memory.depth, self.next) = (depth, next);
                    if !self.memory.make_room(0) {
                        // An error is where the step ends.
                        self.pc = end;
                        return Err(Raised);
                    }
                    // The next turn does the step again, unless that was all that there was time for.
                }
            }
            left = left.saturating_sub(STEP.saturating_add(self.memory.work()));
        }
        Ok(Stop::Paused)
    }

    /// Does one step. As long as it can still give up for want of memory, it takes nothing off the stack, and changes
    /// nothing that it would find changed when it begins again.
    fn step(&mut self) -> Result<Option<Stop>, Raised> {
        self.memory.need(HEADROOM)?;
        if let Some(call) = self.next.take() {
            return self.call(call);
        }
        let at = self.pc + 1;
        let step = Step::from_byte(self.memory.code_byte(self.pc));
        self.pc = at + step.size();
        let half = self.memory.code_half(at);
        let name = name_value(half, self.unit);
        match step {
            Step::End => {
                let result = self.memory.root(Root::Result);
                return Ok(self.leave(result));
            }
            Step::Text => self.pc += self.memory.code_half(at + 2) as usize,
            Step::Line | Step::Lines => {}
            Step::Body => {
                let count = self.memory.code_byte(at + 1) as usize;
                self.memory.need(count + HEADROOM)?;
                for _ in 0..count {
                    self.memory.push(Value::UNDEFINED);
                }
            }
            Step::Names => {
                let count = half as usize;
                let names = self.memory.allocate(Shape::Scope, (1 + count) * WORD)?;
                self.memory.set_unit_word(self.unit, UnitWord::Names, Value::block(names));
                self.memory.set_unit_word(self.unit, UnitWord::Seen, Value::int(count as i32));
                self.memory.push(Value::int(count as i32));
                self.pc += count * NAME;
            }
            Step::Publish => match number_of(self.below(0)) {
                0 => {
                    self.memory.pop();
                }
                left => {
                    self.publish(left - 1)?;
                    self.set_below(0, Value::int(left as i32 - 1));
                    self.pc = at - 1;
                }
            },

            Step::Undefined => self.memory.push(Value::UNDEFINED),
            Step::Null => self.memory.push(Value::NULL),
            Step::True => self.memory.push(Value::TRUE),
            Step::False => self.memory.push(Value::FALSE),
            Step::This => {
                let this = self.this();
                self.memory.push(this);
            }
            Step::Byte => self.memory.push(Value::int(self.memory.code_byte(at) as i32)),
            Step::Whole => {
                let bytes = self.memory.code(at, 4).try_into().unwrap_or_default();
                self.memory.push(Value::int(i32::from_le_bytes(bytes)));
            }
            Step::Float => {
                let bytes = self.memory.code(at, 8).try_into().unwrap_or_default();
                let number = self.new_number(f64::from_le_bytes(bytes))?;
                self.memory.push(number);
            }
            Step::Literal => self.memory.push(name),

            Step::Local => {
                self.memory.push(self.memory.stack(self.frame + LOCALS + self.memory.code_byte(at) as usize));
            }
            Step::SetLocal => {
                let place = self.frame + LOCALS + self.memory.code_byte(at) as usize;
                self.memory.set_stack(place, self.below(0));
            }
            Step::Argument => {
                let value = self.memory.stack(self.argument_place(self.memory.code_byte(at)));
                self.memory.push(if value == Value::EMPTY { Value::UNDEFINED } else { value });
            }
            Step::SetArgument => {
                self.memory.set_stack(self.argument_place(self.memory.code_byte(at)), self.below(0));
            }
            Step::Outer | Step::SetOuter => {
                let scope = self.outer(self.memory.code_byte(at));
                let index = 1 + self.memory.code_half(at + 1) as usize;
                if step == Step::Outer {
                    self.memory.push(self.memory.get(scope, index));
                } else {
                    self.memory.set(scope, index, self.below(0));
                }
            }
            Step::File => {
                let value = self.top_value(self.unit, half as usize);
                if value == Value::EMPTY {
                    self.checked(value, self.top(self.unit, half as usize).name)?;
                }
                self.memory.push(value);
            }
            Step::SetFile => {
                let top = Top { flags: 0, ..self.top(self.unit, half as usize) };
                self.write_top(top, self.below(0))?;
            }
            Step::InitFile => self.set_top(self.unit, half as usize, self.below(0)),
            Step::Global => {
                let value = self.load(name)?;
                self.memory.push(value);
            }
            Step::SetGlobal => self.store(name)?,
            Step::TypeofGlobal => {
                let value = self.look_up(name)?.unwrap_or(Value::UNDEFINED);
                self.memory.push(Value::known(self.type_word(value)));
            }
            Step::Declare => {
                let names = self.memory.unit_word(self.unit, UnitWord::Names).as_block().unwrap_or_default();
                if self.field(names, name).is_none() {
                    self.set_field(names, name, Value::UNDEFINED)?;
                }
            }
            Step::Itself => self.memory.push(self.function(self.frame)),
            Step::Blank => {
                let place = self.frame + LOCALS + self.memory.code_byte(at) as usize;
                self.memory.set_stack(place, Value::EMPTY);
            }
            Step::Check => {
                self.checked(self.below(0), name)?;
            }
            Step::Constant => return Err(self.unknown(name, Fault::Constant)),

            Step::Enter => {
                let scope = self.memory.allocate(Shape::Scope, (1 + half as usize) * WORD)?;
                self.memory.set(scope, 0, self.scope());
                self.set_scope(Value::block(scope));
            }
            Step::Leave => {
                let scope = self.outer(self.memory.code_byte(at) - 1);
                self.set_scope(self.memory.get(scope, 0));
            }
            Step::Renew => {
                let old = self.outer(0);
                let new = self.memory.allocate(Shape::Scope, self.memory.words(old) * WORD)?;
                self.memory.copy(self.memory.span(old), self.memory.span(new).start);
                self.set_scope(Value::block(new));
            }
            Step::Given => {
                let value = self.memory.stack(self.argument_place(self.memory.code_byte(at)));
                if value != Value::EMPTY && value != Value::UNDEFINED {
                    self.pc = self.memory.code_half(at + 1) as usize;
                }
            }
            Step::Rest => {
                let first = self.argument_place(self.memory.code_byte(at));
                let end = (first..self.frame).find(|&index| self.memory.stack(index) == Value::EMPTY);
                let list = self.new_array()?;
                self.append_all(list.as_block().unwrap_or_default(), first, end.unwrap_or(self.frame) - first)?;
                self.memory.push(list);
            }

            Step::Get => {
                let value = self.get(self.below(0), name)?;
                self.set_below(0, value);
            }
            Step::GetKeep => {
                let value = self.get(self.below(0), name)?;
                self.memory.push(value);
            }
            Step::Method => {
                let value = self.get(self.below(0), name)?;
                self.memory.push(value);
                self.expect_call(value, name);
            }
            Step::Set => {
                let value = self.below(0);
                self.set(self.below(1), name, value)?;
                self.replace(2, value);
            }
            Step::Index | Step::IndexKeep | Step::MethodIndex => {
                let key = self.key_for(self.below(1), self.below(0))?;
                self.set_below(0, key);
                let value = self.get(self.below(1), key)?;
                match step {
                    Step::Index => self.replace(2, value),
                    Step::IndexKeep => self.memory.push(value),
                    _ => {
                        self.set_below(0, value);
                        self.expect_call(value, key);
                    }
                }
            }
            Step::SetIndex => {
                let key = self.key_for(self.below(2), self.below(1))?;
                self.set_below(1, key);
                let value = self.below(0);
                self.set(self.below(2), key, value)?;
                self.replace(3, value);
            }
            Step::Count => {
                let count = Count::from_byte(self.memory.code_byte(at));
                let old = self.below(0);
                let number = self.number(old).ok_or_else(|| self.memory.raise(Fault::MixedKinds))?;
                let new = self.new_number(number + if count.down { -1.0 } else { 1.0 })?;
                self.memory.push(new);
                for index in 1..=count.below as usize {
                    self.set_below(index, self.below(index + 1));
                }
                self.set_below(count.below as usize + 1, if count.gives_old { old } else { new });
            }

            Step::Negate => {
                let number = self.number(self.below(0)).unwrap_or(f64::NAN);
                let value = self.new_number(-number)?;
                self.set_below(0, value);
            }
            Step::Not => self.set_below(0, Value::bool(!self.is_true(self.below(0)))),
            Step::BitNot => {
                let number = self.number(self.below(0)).ok_or_else(|| self.memory.raise(Fault::MixedKinds))?;
                let value = self.new_number(!(number as i64) as f64)?;
                self.set_below(0, value);
            }
            Step::Typeof => self.set_below(0, Value::known(self.type_word(self.below(0)))),
            Step::Void => self.set_below(0, Value::UNDEFINED),

            Step::Add
            | Step::Multiply
            | Step::Divide
            | Step::Remainder
            | Step::Subtract
            | Step::ShiftLeft
            | Step::ShiftRight
            | Step::ShiftRightZero
            | Step::BitAnd
            | Step::BitXor
            | Step::BitOr => {
                let value = self.calculate(step, self.below(1), self.below(0))?;
                self.replace(2, value);
            }
            Step::Less | Step::LessEqual | Step::Greater | Step::GreaterEqual | Step::Equal | Step::NotEqual => {
                let value = Value::bool(self.compare(step, self.below(1), self.below(0)));
                self.replace(2, value);
            }
            // It does nothing to a number, and a script gives it nothing else until there are conversions.
            Step::Plus => {}
            Step::LooseEqual => return Err(self.memory.raise(Fault::LooseEqual)),
            Step::LooseNotEqual => return Err(self.memory.raise(Fault::LooseNotEqual)),

            Step::Jump => self.pc = half as usize,
            Step::JumpUnless => {
                let value = self.memory.pop();
                if !self.is_true(value) {
                    self.pc = half as usize;
                }
            }
            Step::And | Step::Or => {
                if self.is_true(self.below(0)) == (step == Step::Or) {
                    self.pc = half as usize;
                } else {
                    self.memory.pop();
                }
            }

            Step::Under => {
                // It is no member, so an error about it is not about the member that was asked for before it.
                self.expect_call(self.below(0), Value::UNDEFINED);
                self.memory.push(self.below(0));
                self.set_below(1, Value::UNDEFINED);
            }
            Step::Call => return self.call(Call { count: self.memory.code_byte(at) as usize, flags: 0 }),
            Step::Return => {
                let value = self.below(0);
                return Ok(self.leave(value));
            }
            Step::Function | Step::Arrow => {
                let this = if step == Step::Arrow { self.this() } else { Value::EMPTY };
                self.new_function(self.pc as u16, this)?;
                self.pc = half as usize;
            }
            Step::Closure => self.new_function(half, Value::EMPTY)?,

            Step::Array => {
                let array = self.new_array()?;
                self.memory.push(array);
            }
            Step::Append => {
                self.append(self.below(1), self.below(0))?;
                self.memory.pop();
            }
            Step::Object => {
                let object = self.new_object(Value::NULL)?;
                self.memory.push(object);
            }
            Step::Field => {
                let name = self.key(name)?;
                self.set(self.below(1), name, self.below(0))?;
                self.memory.pop();
            }

            Step::Walk => {
                let cursor = self.first_key(self.below(0)).ok_or_else(|| self.memory.raise(Fault::NoKeys))?;
                self.memory.push(cursor);
            }
            Step::NextKey => match self.next_key(self.below(1), self.below(0)) {
                Some((key, _, cursor)) => {
                    let key = self.key_text(key)?;
                    self.set_below(0, cursor);
                    self.memory.push(key);
                }
                None => self.pc = half as usize,
            },

            Step::Drop => {
                self.memory.pop();
            }
            Step::Result => {
                let value = self.memory.pop();
                self.memory.set_root(Root::Result, value);
            }
            Step::Clear => self.memory.set_root(Root::Result, Value::UNDEFINED),

            Step::Misplaced => {
                return Err(self.memory.raise(match self.memory.code_byte(at) {
                    0 => Fault::MisplacedBreak,
                    1 => Fault::MisplacedContinue,
                    _ => Fault::MisplacedReturn,
                }));
            }
            // The reader writes them already.
            _ => return Err(self.memory.raise(Fault::Unsupported(Missing::NotYet))),
        }
        Ok(None)
    }

    /// A member is about to be called. When that cannot be, the script ends there, and its name is what the error is about.
    fn expect_call(&mut self, member: Value, name: Value) {
        if !matches!(self.kind(member), Kind::Function | Kind::Foreign) {
            self.memory.set_root(Root::Subject, name);
        }
    }

    // Values.

    pub fn number(&self, value: Value) -> Option<f64> {
        match value.tag() {
            Tag::Int(number) => Some(number as f64),
            Tag::Block(block) => self.memory.number(block),
            _ => None,
        }
    }

    pub fn is_true(&self, value: Value) -> bool {
        match value.tag() {
            Tag::Constant(word) => word == Word::True,
            Tag::Known(word) => word != Word::Empty,
            Tag::Text(_) => true,
            _ => self.number(value).is_none_or(|number| number != 0.0 && !number.is_nan()),
        }
    }

    fn calculate(&mut self, step: Step, left: Value, right: Value) -> Result<Value, Raised> {
        if step == Step::Add && self.text(left).is_some() && self.text(right).is_some() {
            return self.join(left, right);
        }
        if let (Some(left), Some(right)) = (left.as_int(), right.as_int()) {
            // The common case, without the library for `f64`: this core has none in hardware.
            let (left, right) = (left as i64, right as i64);
            let number = match step {
                Step::Add => Some(left + right),
                Step::Subtract => Some(left - right),
                Step::Multiply => Some(left * right),
                _ => None,
            };
            if let Some(number) = number {
                return if Value::fits(number) {
                    Ok(Value::int(number as i32))
                } else {
                    self.new_number(number as f64)
                };
            }
        }
        let (Some(left), Some(right)) = (self.number(left), self.number(right)) else {
            return Err(self.memory.raise(Fault::MixedKinds));
        };
        let whole = (left as i64, right as i64);
        self.new_number(match step {
            Step::Add => left + right,
            Step::Subtract => left - right,
            Step::Multiply => left * right,
            Step::Divide if right == 0.0 => f64::NAN,
            Step::Divide => left / right,
            Step::Remainder if whole.1 == 0 => f64::NAN,
            Step::Remainder => whole.0.wrapping_rem(whole.1) as f64,
            Step::ShiftLeft => whole.0.wrapping_shl(whole.1 as u32) as f64,
            Step::ShiftRight => whole.0.wrapping_shr(whole.1 as u32) as f64,
            Step::ShiftRightZero => (whole.0 as u32).wrapping_shr(whole.1 as u32) as f64,
            Step::BitAnd => (whole.0 & whole.1) as f64,
            Step::BitXor => (whole.0 ^ whole.1) as f64,
            _ => (whole.0 | whole.1) as f64,
        })
    }

    fn compare(&self, step: Step, left: Value, right: Value) -> bool {
        use core::cmp::Ordering;
        let order = if let (Some(left), Some(right)) = (self.number(left), self.number(right)) {
            left.partial_cmp(&right)
        } else if let (Some(left), Some(right)) = (self.text(left), self.text(right)) {
            self.memory.add_work(left.len().min(right.len()) / COMPARED);
            Some(left.cmp(right))
        } else if left == right {
            return matches!(step, Step::Equal);
        } else {
            None
        };
        match step {
            Step::Less => order == Some(Ordering::Less),
            Step::LessEqual => matches!(order, Some(Ordering::Less | Ordering::Equal)),
            Step::Greater => order == Some(Ordering::Greater),
            Step::GreaterEqual => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
            Step::Equal => order == Some(Ordering::Equal),
            _ => order != Some(Ordering::Equal),
        }
    }
}
