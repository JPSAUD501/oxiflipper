// SPDX-License-Identifier: GPL-3.0-only

//! Runs the code of a script, a step at a time.
//!
//! Everything that a running script holds is on the stack in its memory, as [`Value`]s, so the collector sees it all:
//!
//! ```text
//! this | function | arguments | where to go on, frame before | scope | trap | names of the function | values
//! ```
//!
//! What the host started has one word more below `this`: the number of that call. So has what `new` started: the function
//! that its object is for, and a generator or an `async` function: its [body](crate::bodies). A function of the host has no
//! scope: see [`SCOPE`]. A `try` puts a trap among the values, which says where an error goes from there. See
//! [`Machine::throw_on`] for how it gets there. An [iterator](crate::iteration) that has to be closed is one as well.
//!
//! The reader has worked out where each name is, so a step finds it by its place. A name that a function inside uses is not
//! in the frame but in a [scope](crate::memory::Shape::Scope), which lives for as long as something reaches it. Only what a
//! file does not have itself is looked for by its name: at the top of the other files, and then among the global names.
//!
//! A constructor, and a method with an arrow in it, can have a *cell* in the place of `this`: a scope with `this`, or
//! [`Value::EMPTY`] as long as no `super()` gave it, the function, and what `new.target` is. The arrows have the same one.
//!
//! What a step does that takes long is cut in [tasks](crate::task), and so is what goes on between two steps. So a turn of
//! the machine is always short, and in between the script is its block and nothing else.

use core::cell::Cell;
use core::cmp::Ordering;

use crate::bodies::Body;
use crate::builtin::hint;
use crate::code::{
    Count, FILE_NAME, Function, GETTER, IS_CONSTANT, IS_HIDDEN, METHOD, NAME, NAMES_HEAD, SETTER, Step, TEXT_HEAD,
    name_value,
};
use crate::device::Code;
use crate::door::Classes;
use crate::fault::{Fault, Missing, Raised};
use crate::iteration::Help;
use crate::library::Part;
use crate::memory::{End, HEADROOM, Memory, PIECE, Root, Shape, UnitWord, WORD};
use crate::number::{self, Digits};
use crate::object::{BODY_KIND, FUNCTION_HOME, FUNCTION_WORDS, Keys, Kin, Lets, Search, Symbol};
use crate::text::Mark;
use crate::value::{Kind, Spot, Tag, Value};
use crate::word::Word;

/// Why the machine stands still. The first number is that of the call.
pub(crate) enum Stop {
    Paused,
    /// The script waits for a function of the host.
    Call(u32, u8, u8),
    /// What the host started is done.
    Returned(u32, Value),
    /// An error went past this call.
    Left(u32),
    /// The step waits for a part of the library.
    Needs(Part),
    /// It waits for code that is a file of its own.
    NeedsCode(Code),
    /// There is no memory for it.
    NeedsRoom,
    /// There is nothing to do until the host does something.
    Idle,
}

/// Where the scope is in a frame. For a function of the host that is the number of the call while the script waits for it,
/// [`Value::EMPTY`] when it has its answer, [`Value::NULL`] when it failed, and [`Value::TRUE`] when it gives a promise.
/// Then the answer, the [`Fault`] or the number of the call is in the place of `this`.
const SCOPE: usize = 2;
/// Where the innermost trap is, counted from the frame, or 0. For a function of the host that is `true` when the script is
/// parked there, and what it is about when it failed.
pub(crate) const TRAP: usize = 3;
/// Where the names of the function start.
const LOCALS: usize = 4;
/// The words of a trap: where to go, the scope there, and the trap before it. The error takes the place of the first one.
/// The trap of an iterator has two: a list with the iterator, and the trap before it.
const TRAP_WORDS: usize = 3;

/// What becomes of the value that a call gives, in four bits of its flags. Without any it goes on the stack.
const AFTER: i32 = 15 << 24;
/// The host started it, and gets the value.
const FROM_HOST: i32 = 1 << 24;
/// It is a part of the library, which runs below the step that needs it. Nobody hears that it is done.
const IS_PART: i32 = 2 << 24;
/// It turns an operand into a value without fields. Below `this` is a note: which operand it is, how many ways were tried,
/// and what is wanted. Below that is the call that goes on after it, or `undefined` when a step begins again.
const CONVERTS: i32 = 3 << 24;
/// Nothing is called yet: the next way to do that has to be found for the object on the stack, which is above the note. If
/// it has an argument, that is the way, and a getter gave it.
const SEEKS: i32 = 4 << 24;
/// Nobody wants the value.
pub(crate) const DROPS: i32 = 5 << 24;
/// It is an operand, whatever it is. A note and a call are below `this`, as above.
const TAKES: i32 = 6 << 24;
/// It is `this` of the constructor that called it, with `super()`.
const BINDS: i32 = 7 << 24;
/// It is an iterator that was opened.
pub(crate) const OPENS: i32 = 8 << 24;
/// It is what an iterator came to, for the step that asked it, where the script stands again.
pub(crate) const STEPS: i32 = 9 << 24;
/// Nobody wants the value. The error or the `return` goes on that is below `this`, with its trace.
const RETHROWS: i32 = 10 << 24;
/// The same after waiting for the value, if there is one. Without an argument it is there, and is waited for next.
const QUITS: i32 = 11 << 24;
/// It is what the inner iterator of a `yield*` came to.
pub(crate) const RELAYS: i32 = 12 << 24;
/// It makes an object. As long as `this` is [`Value::EMPTY`], that is still to come.
const IS_NEW: i32 = 1 << 28;
const FLAGS: i32 = AFTER | IS_NEW;
/// The frame is that of a [body](crate::bodies), which is below `this`. Only a frame has this one.
pub(crate) const IS_BODY: i32 = 1 << 29;
/// The first way that was tried, in a note, that a text is wanted, and that nobody says what is.
const TRIED: i32 = 1 << 16;
const WANTS_TEXT: i32 = 1 << 18;
const WANTS_ANY: i32 = 1 << 19;
/// What a cell has.
const CELL_THIS: usize = 0;
const CELL_FUNCTION: usize = 1;
const CELL_TARGET: usize = 2;
const CELL_WORDS: usize = 3;
/// What a step takes by itself, in the measure of [`Memory::add_work`].
pub(crate) const STEP: u32 = 8;
/// More arguments than the word of a frame has room for.
const MOST_ARGUMENTS: usize = 1 << 14;
/// The numbers that calls have, before they start again.
const MOST_CALLS: u32 = 1 << 29;
/// The words that are free when a function of the host is called, so that it can make some small things without asking.
pub(crate) const SMALL: usize = 64;
/// The number of a call that waits for its turn, `this`, the function and its arguments are behind the next such call. A
/// job has no number.
const CALL_HEAD: usize = 4;
/// Where the first and the last one are of what waits.
type Queue = [Root; 2];
const CALLS: Queue = [Root::FirstCall, Root::LastCall];
const JOBS: Queue = [Root::FirstJob, Root::LastJob];

/// A function on the stack that is to be called: how many arguments are above it, and the flags of its frame.
#[derive(Clone, Copy)]
pub(crate) struct Call {
    pub count: usize,
    pub flags: i32,
}

/// What an object is asked for first, where a value without fields is needed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hint {
    Number,
    Text,
    /// Whatever it wants to be.
    Any,
}

/// What [`Machine::carry`] writes for one that did nothing yet.
pub(crate) const NEW: [u32; 14] =
    [0, 0, 0, Value::UNDEFINED.to_bits(), 0, 0, 0, 0, 0, 0, Value::EMPTY.to_bits(), 0, 0, 0];

impl Call {
    fn to_value(call: Option<Self>) -> Value {
        call.map_or(Value::UNDEFINED, |call| Value::int(call.count as i32 | call.flags))
    }

    fn from_value(value: Value) -> Option<Self> {
        value.as_int().map(|bits| Self { count: (bits & !FLAGS) as usize, flags: bits & FLAGS })
    }

    /// The words that it has on the stack.
    fn words(self) -> usize {
        self.count + if self.flags & AFTER == SEEKS { 1 } else { 2 } + (self.flags & IS_NEW != 0) as usize
    }
}

/// The memory is its first field, and has its own small ones first: nearly everything here reads from it, and the chip
/// reaches what is near the start with a shorter instruction.
#[repr(C)]
pub(crate) struct Machine<'m> {
    pub memory: Memory<'m>,
    pub pc: usize,
    pub unit: u8,
    /// Where the frame is on the stack, or 0.
    pub frame: usize,
    /// Whether the frame is one with code, and not a call of the host or none.
    has_code: bool,
    /// What the next step calls, instead of what the code says.
    pub next: Option<Call>,
    /// The number that the last call has, to the host or from it, and that of the file which starts next, or 0.
    last_id: u32,
    file: u32,
    /// Why the script ends with the next run.
    pub fault: Option<Fault>,
    /// An error that is on its way to whoever catches it, and the frame that it has come to in its search.
    pub thrown: Option<Fault>,
    look: usize,
    pub is_over: bool,
    /// What the last step gave up for, up to when that is there.
    pub needs: Option<Part>,
    pub needs_code: Option<Code>,
    /// Whether the library has to go on with the value: to put into it what it was made of. It is only set within a step.
    pub is_unfilled: bool,

    pub classes: &'m Classes,
    /// Some members of the classes that were met: the key, the class, and the place there. It is empty after a collection,
    /// because then a key can be another one.
    pub met: [(Value, u8, u8); 8],
    /// The last place that was found in a text. It is forgotten in the same way.
    pub mark: Cell<Mark>,
}

/// Where a name was found.
enum Named {
    /// At the top of a file.
    Top(Top),
    /// In an object, and where its value is there.
    Field(u16, usize),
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

/// The name and the `length` that `bind` keeps before the arguments.
pub(crate) const BOUND_HEAD: usize = 2;

/// Nothing has this key.
const NOT_MET: (Value, u8, u8) = (Value::EMPTY, 0, 0);

pub(crate) fn number_of(value: Value) -> usize {
    value.as_int().unwrap_or(0) as usize
}

impl<'m> Machine<'m> {
    pub fn new(memory: Memory<'m>, classes: &'m Classes) -> Self {
        Self {
            memory,
            pc: 0,
            unit: 0,
            frame: 0,
            has_code: false,
            next: None,
            last_id: 0,
            file: 0,
            fault: None,
            thrown: None,
            look: 0,
            is_over: false,
            needs: None,
            needs_code: None,
            is_unfilled: false,
            classes,
            met: [NOT_MET; 8],
            mark: Cell::new(Mark::NONE),
        }
    }

    pub fn carry(&mut self, is_written: bool) {
        let (mut unit, mut next) = (self.unit as u16, Call::to_value(self.next));
        let [mut fault, mut thrown] = [self.fault, self.thrown].map(|fault| fault.map_or(0, Fault::pack));
        let mut words = self.memory.machine(is_written);
        words.size(&mut self.pc);
        words.half(&mut unit);
        words.size(&mut self.frame);
        words.value(&mut next);
        words.word(&mut self.last_id);
        words.word(&mut self.file);
        words.word(&mut fault);
        words.word(&mut thrown);
        words.size(&mut self.look);
        words.is(&mut self.is_over);
        self.mark.get_mut().carry(&mut words);
        (self.unit, self.next) = (unit as u8, Call::from_value(next));
        (self.fault, self.thrown) = (Fault::unpack(fault), Fault::unpack(thrown));
        self.stand_on(self.frame);
        if self.memory.unit_block(self.unit) != crate::memory::NONE {
            self.memory.use_unit(self.unit);
        }
    }

    /// Whether nothing is in the middle: no step, and no collection.
    pub fn is_at_rest(&self) -> bool {
        self.memory.task.is_at_rest() && self.memory.collection.is_over()
    }

    /// Whether no code of the script goes on by itself.
    #[inline(always)]
    pub fn is_still(&self) -> bool {
        !self.has_code && self.next.is_none() && self.thrown.is_none()
    }

    fn new_id(&mut self) -> u32 {
        // It fits in a value, and is never 0.
        self.last_id = self.last_id % MOST_CALLS + 1;
        self.last_id
    }

    /// The value so far below the top of the stack.
    pub fn below(&self, count: usize) -> Value {
        self.memory.stack(self.memory.depth.wrapping_sub(count + 1))
    }

    pub fn set_below(&mut self, count: usize, value: Value) {
        self.memory.set_stack(self.memory.depth.wrapping_sub(count + 1), value);
    }

    /// Takes the operands of a step away, and puts its value there.
    pub fn replace(&mut self, count: usize, value: Value) {
        self.memory.depth -= count - 1;
        self.set_below(0, value);
    }

    // Frames.

    /// Has a function called for the host as soon as no code of the script runs.
    pub fn call_later(&mut self, function: Value, this: Value, arguments: &[Value]) -> Result<u32, Raised> {
        if arguments.len() >= MOST_ARGUMENTS {
            return Err(self.memory.raise(Fault::TooLarge));
        }
        let id = self.last_id % MOST_CALLS + 1;
        self.wait_in(CALLS, [Value::int(id as i32), this, function], arguments)?;
        self.last_id = id;
        Ok(id)
    }

    /// Has a function called before anything else that waits, but after the other jobs. Nobody hears what it came to.
    pub fn add_job(&mut self, function: Value, arguments: &[Value]) -> Result<(), Raised> {
        self.wait_in(JOBS, [Value::EMPTY, Value::UNDEFINED, function], arguments)
    }

    fn wait_in(&mut self, [first, last]: Queue, head: [Value; 3], arguments: &[Value]) -> Result<(), Raised> {
        let block = self.memory.allocate(Shape::Scope, (CALL_HEAD + arguments.len()) * WORD)?;
        for (index, &value) in head.iter().chain(arguments).enumerate() {
            self.memory.set(block, 1 + index, value);
        }
        match self.memory.root(last).as_block() {
            Some(last) => self.memory.set(last, 0, Value::block(block)),
            None => self.memory.set_root(first, Value::block(block)),
        }
        self.memory.set_root(last, Value::block(block));
        Ok(())
    }

    /// Has the next step call what waits for longest, if anything does.
    fn enter(&mut self, [first, last]: Queue, flags: i32) -> Result<bool, Raised> {
        let Some(call) = self.memory.root(first).as_block() else { return Ok(false) };
        // Only the host has to be told which one it was.
        let start = if flags == FROM_HOST { 1 } else { 2 };
        let words = self.memory.words(call) - start;
        self.memory.need(words + HEADROOM)?;
        let depth = self.memory.depth;
        while let Some(piece) = self.memory.task.piece(words, PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                self.memory.set_stack(depth + index, self.memory.get(call, start + index));
            }
        }
        self.memory.depth = depth + words;
        self.next = Some(Call { count: words + start - CALL_HEAD, flags });
        let next = self.memory.get(call, 0);
        self.memory.set_root(first, next);
        if next == Value::EMPTY {
            self.memory.set_root(last, next);
        }
        Ok(true)
    }

    /// Runs the file that was read last as soon as no code of the script runs.
    pub fn start_file(&mut self) -> u32 {
        self.file = self.new_id();
        self.file
    }

    fn enter_file(&mut self, unit: u8) -> Result<(), Raised> {
        self.memory.need(HEADROOM)?;
        let start = Spot { unit, at: FILE_NAME };
        for value in [Value::int(self.file as i32), Value::UNDEFINED, Value::function(start)] {
            self.memory.push(value);
        }
        self.file = 0;
        self.memory.set_root(Root::File, Value::UNDEFINED);
        self.memory.set_root(Root::Result, Value::UNDEFINED);
        self.push_frame(0, FROM_HOST, Value::UNDEFINED);
        self.go(start);
        Ok(())
    }

    /// Runs a part of the library where the script stands. Whoever made the place for it left the room for this.
    pub fn enter_part(&mut self, file: Value) {
        // A step that calls something, or looks for a method to call, goes on with that.
        self.memory.push(Call::to_value(self.next.take()));
        self.memory.push(Value::UNDEFINED);
        self.memory.push(file);
        // No other file has this in the place of its scope.
        self.push_frame(0, IS_PART, Value::NULL);
        if let Some(start) = file.as_spot() {
            self.go(start);
        }
    }

    /// Whether what runs is the top of a part of the library.
    fn is_part(&self) -> bool {
        self.scope() == Value::NULL
    }

    /// Whether a file is to start, or could not be read.
    pub fn is_starting(&self) -> bool {
        self.file != 0
    }

    /// Hands to the host what something came to that it started.
    fn give(&mut self, value: Value) -> Stop {
        let id = number_of(self.memory.pop()) as u32;
        self.memory.set_root(Root::Returned, value);
        Stop::Returned(id, value)
    }

    fn push_frame(&mut self, count: usize, flags: i32, scope: Value) {
        let frame = self.memory.depth;
        let down = if self.frame == 0 { 0 } else { frame - self.frame };
        self.memory.push(Value::int(self.pc as i32 | (self.unit as i32) << 16 | flags));
        self.memory.push(Value::int(down as i32 | (count as i32) << 16));
        self.memory.push(scope);
        self.memory.push(Value::UNDEFINED);
        self.stand_on(frame);
    }

    pub fn stand_on(&mut self, frame: usize) {
        (self.frame, self.has_code) = (frame, frame != 0 && !self.is_host(frame));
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

    pub fn go(&mut self, spot: Spot) {
        self.pc = spot.at as usize;
        if self.unit != spot.unit {
            self.unit = spot.unit;
        }
        self.memory.use_unit(spot.unit);
    }

    /// How many arguments the frame has.
    pub fn count(&self, frame: usize) -> usize {
        number_of(self.memory.stack(frame + 1)) >> 16
    }

    pub fn function(&self, frame: usize) -> Value {
        self.memory.stack(frame - self.count(frame) - 1)
    }

    /// Whether the frame is a function of the host whose arguments are still there.
    fn is_asked(&self) -> bool {
        self.waits(self.frame).is_some()
    }

    /// `this` of a function of the host, while the script waits for it.
    pub fn this_of_host(&self) -> Value {
        if self.is_asked() { self.this() } else { Value::UNDEFINED }
    }

    /// An argument of that function.
    pub fn argument(&self, index: usize) -> Option<Value> {
        let count = if self.is_asked() { self.count(self.frame) } else { 0 };
        (index < count).then(|| self.memory.stack(self.frame - count + index))
    }

    fn this(&self) -> Value {
        self.memory.stack(self.this_place(self.frame))
    }

    /// The cell in the place of `this`, if there is one.
    fn cell(&self) -> Option<u16> {
        self.block_of(self.this(), Shape::Scope)
    }

    /// `this`, as the code of the script sees it.
    fn seen_this(&mut self) -> Result<Value, Raised> {
        match self.cell() {
            Some(cell) => self.checked(self.memory.get(cell, CELL_THIS), Value::known(Word::This)),
            None => Ok(self.this()),
        }
    }

    /// The function that the code is in, as `super` and `new.target` see it: the one around an arrow.
    fn main_function(&self) -> Value {
        self.cell().map_or(self.function(self.frame), |cell| self.memory.get(cell, CELL_FUNCTION))
    }

    /// Where `super.name` is looked for.
    fn above(&self) -> Value {
        let function = self.block_of(self.main_function(), Shape::Function);
        match function.map_or(Value::EMPTY, |function| self.memory.get(function, FUNCTION_HOME)) {
            Value::EMPTY => Value::NULL,
            home => self.parent_of(home),
        }
    }

    fn new_target(&self) -> Value {
        let is_new = number_of(self.memory.stack(self.frame)) as i32 & IS_NEW != 0;
        match self.cell() {
            Some(cell) => self.memory.get(cell, CELL_TARGET),
            None if is_new => self.memory.stack(self.this_place(self.frame) - 1),
            None => Value::UNDEFINED,
        }
    }

    fn new_cell(&mut self, this: Value, function: Value, target: Value) -> Result<Value, Raised> {
        let cell = self.memory.allocate(Shape::Scope, CELL_WORDS * WORD)?;
        for (index, value) in [this, function, target].into_iter().enumerate() {
            self.memory.set(cell, index, value);
        }
        Ok(Value::block(cell))
    }

    pub fn this_place(&self, frame: usize) -> usize {
        frame - self.count(frame) - 2
    }

    fn is_host(&self, frame: usize) -> bool {
        matches!(self.function(frame).tag(), Tag::Host(..))
    }

    /// The number of the call, if it is one of the host that has no answer yet.
    pub fn waits(&self, frame: usize) -> Option<u32> {
        if frame == 0 || !self.is_host(frame) {
            return None;
        }
        self.memory.stack(frame + SCOPE).as_int().map(|id| id as u32)
    }

    /// The frame of a call of the host that waits.
    fn waiting(&self, id: u32) -> Option<usize> {
        let mut frame = self.frame;
        while frame != 0 && self.waits(frame) != Some(id) {
            frame = self.before(frame);
        }
        Some(frame).filter(|frame| *frame != 0)
    }

    /// Gives a call of the host its answer, and says whether it waits. The script goes on with it once what was called
    /// after it is done.
    pub fn answer(&mut self, id: u32, value: Value) -> bool {
        self.end_call(id, value, Value::EMPTY).is_some()
    }

    /// The same with an error, about what the [subject](Root::Subject) says now.
    pub fn fail(&mut self, id: u32, fault: Fault) -> bool {
        let frame = self.end_call(id, Value::int(fault.pack() as i32), Value::NULL);
        if let Some(frame) = frame {
            self.memory.set_stack(frame + TRAP, self.memory.root(Root::Subject));
        }
        frame.is_some()
    }

    /// Has it give the script a promise.
    pub fn promise(&mut self, id: u32) -> bool {
        self.end_call(id, Value::int(id as i32), Value::TRUE).is_some()
    }

    fn end_call(&mut self, id: u32, value: Value, state: Value) -> Option<usize> {
        let frame = self.waiting(id)?;
        self.memory.set_stack(self.this_place(frame), value);
        self.memory.set_stack(frame + SCOPE, state);
        Some(frame)
    }

    /// What a function of the host came to that gave a promise.
    pub fn settle_later(&mut self, id: u32, result: Result<Value, Fault>) -> Result<(), Raised> {
        let (value, fault) = match result {
            Ok(value) => (value, Value::EMPTY),
            Err(fault) => (Value::UNDEFINED, Value::int(fault.pack() as i32)),
        };
        let subject = self.memory.root(Root::Subject);
        self.add_job(Value::native(Word::Settle), &[Value::int(id as i32), value, fault, subject])
    }

    /// Lets functions of the script run while it waits for this call.
    pub fn park(&mut self, id: u32) -> bool {
        let frame = self.waiting(id);
        if let Some(frame) = frame {
            self.memory.set_stack(frame + TRAP, Value::TRUE);
        }
        frame.is_some()
    }

    /// The body that the frame is of.
    pub fn body(&self) -> Option<u16> {
        let is_body = number_of(self.memory.stack(self.frame)) as i32 & IS_BODY != 0;
        is_body.then(|| self.memory.stack(self.this_place(self.frame) - 1).as_block()).flatten()
    }

    /// Takes the frame off the stack, with the function and its arguments. What is left is why it was called: the flags. A
    /// body that was in it is over.
    pub fn drop_frame(&mut self) -> i32 {
        let back = number_of(self.memory.stack(self.frame));
        let before = self.before(self.frame);
        let body = self.body();
        self.memory.depth = self.this_place(self.frame);
        if let Some(body) = body {
            self.memory.pop();
            self.set_body(body, Body::OVER, Value::NULL);
        }
        self.stand_on(before);
        self.go(Spot { unit: (back >> 16) as u8, at: back as u16 });
        back as i32 & FLAGS
    }

    /// Leaves the frame, with a value for who called it.
    fn leave(&mut self, mut value: Value) -> Result<Option<Stop>, Raised> {
        if self.body().is_some_and(|body| self.memory.detail(body) & Body::WRAPS != 0) {
            value = self.new_result(value, true)?;
        } else if number_of(self.memory.stack(self.frame)) as i32 & IS_NEW != 0 && self.is_plain(value) {
            let kind = self.code_part(self.function(self.frame), BODY_KIND);
            if value != Value::UNDEFINED && kind & Function::DERIVED != 0 {
                return Err(self.no_object(value));
            }
            value = self.seen_this()?;
        }
        let flags = self.drop_frame();
        self.hand(value, flags)
    }

    /// Hands a value to who made a call that is off the stack, but for the word below `this`.
    pub fn hand(&mut self, value: Value, flags: i32) -> Result<Option<Stop>, Raised> {
        if flags & IS_NEW != 0 {
            self.memory.pop();
        }
        match flags & AFTER {
            FROM_HOST => return Ok(Some(self.give(value))),
            IS_PART => self.next = Call::from_value(self.memory.pop()),
            DROPS => {}
            CONVERTS | TAKES => {
                let note = self.below(0).as_int().unwrap_or(0);
                let operand = (note & (TRIED - 1)) as usize;
                if flags & AFTER == TAKES || self.is_plain(value) {
                    self.memory.pop();
                    self.next = Call::from_value(self.memory.pop());
                    self.set_below(operand, value);
                } else if (note / TRIED) & 3 == 0 {
                    return Err(self.memory.raise(Fault::NotPlain));
                } else {
                    let object = self.below(operand + 2);
                    self.memory.pop();
                    self.seek_next(note, object);
                }
            }
            BINDS => {
                let Some(cell) = self.cell() else { return Err(self.memory.raise(Fault::Busy)) };
                if self.memory.get(cell, CELL_THIS) != Value::EMPTY {
                    return Err(self.unknown(Value::known(Word::Super), Fault::NotDefined));
                }
                self.memory.set(cell, CELL_THIS, value);
                self.memory.push(value);
                self.make_own(self.memory.get(cell, CELL_FUNCTION), value);
            }
            OPENS => self.opened_iterator(value),
            STEPS => self.stepped(value),
            RELAYS => self.relayed(value),
            QUITS if value != Value::native(Word::End) => {
                self.memory.push(value);
                self.next = Some(Call { count: 0, flags: QUITS });
            }
            RETHROWS | QUITS => self.rethrow(),
            _ => self.memory.push(value),
        }
        Ok(None)
    }

    /// Has the fields of a new object made that its class has, if it has some.
    fn make_own(&mut self, class: Value, object: Value) {
        if let Some(maker) = self.field_maker(class) {
            self.memory.push(object);
            self.memory.push(maker);
            self.next = Some(Call { count: 0, flags: DROPS });
        }
    }

    /// Puts what was found on the stack, or has the getter called that gives it.
    pub fn put(&mut self, found: Value, this: Value) {
        match self.getter(found) {
            None => self.memory.push(found),
            Some(getter) => {
                self.memory.push(this);
                self.memory.push(getter);
                self.next = Some(Call { count: 0, flags: 0 });
            }
        }
    }

    /// Has the setter called that something was written to, if there is one.
    fn call_setter(&mut self, setter: Option<Value>, this: Value, value: Value) {
        if let Some(setter) = setter {
            for value in [this, setter, value] {
                self.memory.push(value);
            }
            self.next = Some(Call { count: 1, flags: DROPS });
        }
    }

    /// Has an operand become what a getter gives. After that this call goes on, or the step begins again if there is none.
    fn ask(&mut self, operand: usize, this: Value, getter: Value, again: Option<Call>) {
        for value in [Call::to_value(again), Value::int(operand as i32), this, getter] {
            self.memory.push(value);
        }
        self.next = Some(Call { count: 0, flags: TAKES });
    }

    /// The step that each open call stands at, from the innermost one. Those of the library are no business of the script.
    pub fn place(&self, mut index: usize) -> Option<Spot> {
        let mut spot = Spot { unit: self.unit, at: self.pc as u16 };
        let mut frame = self.frame;
        while frame != 0 {
            if !self.is_host(frame) && !self.is_library(spot.unit) {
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
        self.count_lines(spot, (FILE_NAME as usize, 1), usize::MAX).1
    }

    /// Goes over so many steps on the way to that one, from a place where the line is known, and says how far it came.
    pub fn count_lines(&self, spot: Spot, from: (usize, u32), most: usize) -> (usize, u32) {
        let start = self.memory.unit_start(spot.unit);
        let end = spot.at as usize;
        let mut code = self.memory.at(start + from.0..start + end);
        let mut line = from.1;
        for _ in 0..most {
            let Some((&step, after)) = code.split_first() else { break };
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
        (end - code.len(), line)
    }

    /// Calls the function below its arguments.
    fn call(&mut self, call: Call) -> Result<Option<Stop>, Raised> {
        let Call { count, flags } = call;
        let function = self.below(count);
        if flags & IS_NEW != 0 && self.below(count + 1) == Value::EMPTY {
            return self.construct(call);
        }
        match function.tag() {
            Tag::Block(block) if self.memory.shape(block) == Shape::Function => {
                let [code, scope, this] = [0, 1, 2].map(|index| self.memory.get(block, index));
                match self.memory.detail(block) {
                    Kin::PLAIN => {}
                    Kin::ARROW => self.set_below(count + 1, this),
                    _ => {
                        let count = self.unbind(block, count)?;
                        self.next = Some(Call { count, flags });
                        return Ok(None);
                    }
                }
                self.call_function(code.as_spot().unwrap_or(Spot { unit: 0, at: 0 }), scope, call)?;
            }
            // One of the library, which is nothing but its code.
            Tag::Function(spot) => self.call_function(spot, Value::UNDEFINED, call)?,
            Tag::Host(class, item) => {
                self.memory.need_places()?;
                self.memory.need(SMALL + HEADROOM)?;
                let id = self.new_id();
                self.push_frame(count, flags, Value::int(id as i32));
                // What an error of the host is about, it says itself.
                self.memory.set_root(Root::Subject, Value::UNDEFINED);
                return Ok(Some(Stop::Call(id, class, item)));
            }
            // What these call is a step of its own, because that can be one of them again, without an end.
            Tag::Native(Word::Apply) => {
                let list = self.passed(count, 1);
                let first = self.memory.depth - count;
                let this = [self.passed(count, 0), self.below(count + 1)];
                self.next = Some(Call { count: self.spread(first, list, this)?, flags });
            }
            Tag::Native(Word::Call) => {
                let place = self.memory.depth - count - 2;
                let this = self.memory.task.keep(self.passed(count, 0));
                let function = self.memory.task.keep(self.below(count + 1));
                let left = count.saturating_sub(1);
                self.move_stack(place + 3, place + 2, left)?;
                self.memory.set_stack(place, this);
                self.memory.set_stack(place + 1, function);
                self.memory.depth = place + 2 + left;
                self.next = Some(Call { count: left, flags });
            }
            Tag::Native(word @ (Word::ObjectToString | Word::ErrorToString)) if !self.is_prepared(word, count) => {
                self.prepare(word, call)?;
            }
            Tag::Native(word @ (Word::Next | Word::Return | Word::Throw | Word::Resume)) => {
                return self.resume(word, call);
            }
            Tag::Native(word @ (Word::AsyncNext | Word::AsyncReturn | Word::AsyncThrow)) => {
                let ask = self.help(Help::Ask)?;
                let mode = match word {
                    Word::AsyncNext => Body::NEXT,
                    Word::AsyncReturn => Body::RETURN,
                    _ => Body::THROW,
                };
                let arguments = [self.below(count + 1), Value::int(mode), self.passed(count, 0)];
                self.memory.depth -= count + 2;
                self.call_with(ask, &arguments, flags);
            }
            Tag::Native(Word::Give) => {
                let (id, value) = (number_of(self.passed(count, 0)) as u32, self.passed(count, 1));
                self.memory.depth -= count + 2;
                self.memory.set_root(Root::Returned, value);
                self.hand(Value::UNDEFINED, flags)?;
                return Ok(Some(Stop::Returned(id, value)));
            }
            Tag::Native(Word::Settle) => {
                let settled = self.help(Help::Settled)?;
                let [id, value, fault, subject] = [0, 1, 2, 3].map(|index| self.passed(count, index));
                let fault = fault.as_int().and_then(|bits| Fault::unpack(bits as u32));
                let value = match fault {
                    Some(fault) => {
                        self.memory.set_root(Root::Subject, subject);
                        self.new_error_of(fault)?
                    }
                    None => value,
                };
                self.memory.depth -= count + 2;
                self.call_with(settled, &[id, value, Value::bool(fault.is_some())], flags);
            }

            Tag::Native(word) => {
                if matches!(word, Word::Max | Word::Min)
                    && let Some(index) = self.next_to_convert(self.memory.depth - count, count)?
                {
                    let operand = count - 1 - index;
                    if !self.converts(operand, Hint::Number, Some(call)) {
                        let number = self.number_value(self.below(operand))?;
                        self.set_below(operand, number);
                        self.next = Some(call);
                    }
                    return Ok(None);
                }
                for (index, operand) in (0..count).rev().enumerate().take(3) {
                    if let Some(hint) = hint(word, index)
                        && self.converts(operand, hint, Some(call))
                    {
                        return Ok(None);
                    }
                }
                let errors = self.passed(count, 0);
                if word == Word::AggregateError && self.kind(errors) != Kind::Array {
                    // They can come from anything that a loop goes over.
                    let gather = self.help(Help::Gather)?;
                    let list = self.new_array()?;
                    self.memory.push(Call::to_value(Some(call)));
                    self.memory.push(Value::int(count as i32 - 1));
                    self.call_with(gather, &[list, errors], TAKES);
                    return Ok(None);
                }
                let (this, given) = (self.below(count + 1), errors);
                if flags & IS_NEW == 0 && (word == Word::DataView || word.table().is_some()) {
                    return Err(self.unknown(Value::known(word), Fault::NeedsNew));
                }
                let mut value = self.call_native(word, count)?;
                let is_unfilled = core::mem::take(&mut self.is_unfilled);
                if flags & IS_NEW != 0 {
                    if self.is_plain(value) {
                        value = self.new_boxed(value)?;
                    }
                    if this != Value::UNDEFINED {
                        self.adopt(value, this)?;
                    }
                }
                if is_unfilled && let Some(part) = Part::that_fills(word) {
                    let Some(fill) = self.method(part, Value::known(Word::Fill))? else {
                        return Err(self.unknown(Value::known(word), Fault::NotDefined));
                    };
                    self.memory.depth -= count + 2;
                    for value in [value, fill, given] {
                        self.memory.push(value);
                    }
                    self.next = Some(Call { count: 1, flags });
                    return Ok(None);
                }
                self.memory.depth -= count + 2;
                return self.hand(value, flags);
            }
            _ => return Err(self.unknown(self.memory.root(Root::Subject), Fault::NotCallable)),
        }
        Ok(None)
    }

    fn call_function(&mut self, spot: Spot, scope: Value, Call { count, flags }: Call) -> Result<(), Raised> {
        let body = self.memory.unit_start(spot.unit) + spot.at as usize;
        let [wanted, kind] = [1, BODY_KIND].map(|index| self.memory.byte_at(body + index));
        // `Date` is one that can be called without it, and sees that itself.
        let is_new = flags & IS_NEW != 0;
        let is_date = || self.memory.part(Part::Dates).as_spot().is_some_and(|dates| dates.unit == spot.unit);
        if kind & Function::CONSTRUCTOR != 0 && !is_new && !is_date() {
            let name = self.name_of(self.below(count))?;
            return Err(self.unknown(name, Fault::NeedsNew));
        }
        let wanted = wanted as usize;
        self.memory.need(wanted + HEADROOM)?;
        for _ in count..wanted {
            self.memory.push(Value::EMPTY);
        }
        let count = count.max(wanted);
        self.push_frame(count, flags, scope);
        self.go(spot);
        if kind & (Function::CONSTRUCTOR | Function::DERIVED) == Function::CONSTRUCTOR && is_new {
            self.make_own(self.function(self.frame), self.this());
        }
        Ok(())
    }

    /// Whether the function whose code is there makes the objects of a class.
    fn is_class(&self, at: u16) -> bool {
        self.code_part(Value::function(Spot { unit: self.unit, at }), BODY_KIND) & Function::CONSTRUCTOR != 0
    }

    /// Makes a function whose code is there.
    fn new_function(&mut self, at: u16, kin: u8, this: Value) -> Result<(), Raised> {
        let block = self.memory.allocate(Shape::Function, FUNCTION_WORDS * WORD)?;
        self.memory.set(block, 0, Value::function(Spot { unit: self.unit, at }));
        self.memory.set(block, 1, if self.is_part() { Value::UNDEFINED } else { self.scope() });
        self.memory.set(block, 2, this);
        self.memory.set_detail(block, kin);
        self.memory.push(Value::block(block));
        Ok(())
    }

    /// Finds `this` for a function that `new` or `super()` calls. The function that the object is for is below that.
    fn construct(&mut self, Call { count, flags }: Call) -> Result<Option<Stop>, Raised> {
        let (function, target) = (self.below(count), self.below(count + 2));
        if !self.is_maker(function) {
            return Err(self.unknown(Value::UNDEFINED, Fault::NotConstructor));
        }
        let mut count = count;
        if let Some(bound) = self.bound(function) {
            let inner = self.memory.get(bound, 0);
            count = self.unbind(bound, count)?;
            self.set_below(count + 1, Value::EMPTY);
            if target == function {
                self.set_below(count + 2, inner);
            }
        } else if self.code_part(function, BODY_KIND) & Function::DERIVED != 0 {
            let cell = self.new_cell(Value::EMPTY, function, target)?;
            self.set_below(count + 1, cell);
        } else {
            let kind = if let Tag::Native(word) = function.tag() { Some(word) } else { None };
            let is_own = kind.is_some() && target == function;
            let parent = if is_own { Value::UNDEFINED } else { self.get(target, Value::known(Word::Prototype))? };
            let is_parent = !self.is_plain(parent) && self.getter(parent).is_none();
            let parent = if is_parent { parent } else { Value::prototype(kind.unwrap_or(Word::Object)) };
            match kind {
                _ if is_own => self.set_below(count + 1, Value::UNDEFINED),
                Some(word) if word != Word::Object => self.set_below(count + 1, parent),
                _ => {
                    let object = self.new_object(parent)?;
                    if kind.is_some() {
                        self.memory.depth -= count + 2;
                        return self.hand(object, flags);
                    }
                    self.set_below(count + 1, object);
                }
            }
        }
        self.next = Some(Call { count, flags });
        Ok(None)
    }

    /// Has the next step call a function that is not on the stack yet, with a few arguments.
    pub fn call_with(&mut self, function: Value, arguments: &[Value], flags: i32) {
        self.memory.push(Value::UNDEFINED);
        self.memory.push(function);
        for &value in arguments {
            self.memory.push(value);
        }
        self.next = Some(Call { count: arguments.len(), flags });
    }

    /// An argument of a call that has so many on the stack.
    pub fn passed(&self, count: usize, index: usize) -> Value {
        if index < count { self.below(count - 1 - index) } else { Value::UNDEFINED }
    }

    /// Moves so many words of the stack, up or down.
    fn move_stack(&mut self, from: usize, to: usize, count: usize) -> Result<(), Raised> {
        while let Some(piece) = self.memory.task.piece(count, PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                let index = if to > from { count - 1 - index } else { index };
                self.memory.set_stack(to + index, self.memory.stack(from + index));
            }
        }
        Ok(())
    }

    /// Puts what `bind` got in the place of the function that it made: the function, `this` and the first arguments. It
    /// says how many arguments there are now.
    fn unbind(&mut self, bound: u16, count: usize) -> Result<usize, Raised> {
        let [function, list, this] = [0, 1, 2].map(|index| self.memory.get(bound, index));
        let more = self.array_length(list).unwrap_or(BOUND_HEAD) - BOUND_HEAD;
        if count + more >= MOST_ARGUMENTS {
            return Err(self.memory.raise(Fault::TooLarge));
        }
        self.memory.need(more + HEADROOM)?;
        let first = self.memory.depth - count;
        self.move_stack(first, first + more, count)?;
        self.put_elements(list, BOUND_HEAD, first, more)?;
        self.memory.depth += more;
        self.memory.set_stack(first - 1, function);
        self.memory.set_stack(first - 2, this);
        Ok(count + more)
    }

    /// Puts so many elements of a list on the stack, from one on.
    fn put_elements(&mut self, list: Value, from: usize, to: usize, count: usize) -> Result<(), Raised> {
        while let Some(piece) = self.memory.task.piece(count, PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                let element = self.element_at(list.as_block().unwrap_or_default(), from + index);
                self.memory.set_stack(to + index, element);
            }
        }
        Ok(())
    }

    /// Puts the elements of a list on the stack from a place on, where the last word is now, and `below` them two others. It
    /// says how many elements there are.
    fn spread(&mut self, first: usize, list: Value, below: [Value; 2]) -> Result<usize, Raised> {
        // The elements are written over all three.
        let list = self.memory.task.keep(list);
        let below = below.map(|value| self.memory.task.keep(value));
        let length = self.array_length(list).unwrap_or(0);
        if length >= MOST_ARGUMENTS {
            return Err(self.memory.raise(Fault::TooLarge));
        }
        self.memory.need(length + HEADROOM)?;
        self.put_elements(list, 0, first, length)?;
        self.memory.set_stack(first - 2, below[0]);
        self.memory.set_stack(first - 1, below[1]);
        self.memory.depth = first + length;
        Ok(length)
    }

    /// `super(...)`: what is called, and which function the object is for.
    fn parent_call(&mut self) -> Result<[Value; 2], Raised> {
        let parent = self.parent_of(self.main_function());
        if self.is_maker(parent) {
            Ok([parent, self.new_target()])
        } else {
            Err(self.unknown(Value::known(Word::Super), Fault::NotConstructor))
        }
    }

    /// Whether what the `toString` of an object or of an error reads is there, in the place of the arguments.
    fn is_prepared(&self, word: Word, count: usize) -> bool {
        count == if word == Word::ErrorToString { 3 } else { 2 } && self.below(count - 1) == Value::EMPTY
    }

    /// Reads the next part of that. It can have a getter.
    fn prepare(&mut self, word: Word, Call { count, flags }: Call) -> Result<(), Raised> {
        let this = self.below(count + 1);
        if count == 0 || self.below(count - 1) != Value::EMPTY {
            if word == Word::ErrorToString && self.is_plain(this) {
                return Err(self.no_object(this));
            }
            self.memory.depth -= count;
            // No script can give this one.
            self.memory.push(Value::EMPTY);
            self.next = Some(Call { count: 1, flags });
            return Ok(());
        }
        let key = match (word, count) {
            (Word::ObjectToString, _) => Value::symbol(Word::ToStringTag),
            (_, 1) => Value::known(Word::Name),
            _ => Value::known(Word::Message),
        };
        let value = if this.is_nothing() { Value::UNDEFINED } else { self.get(this, key)? };
        self.memory.push(value);
        self.next = Some(Call { count: count + 1, flags });
        if let Some(getter) = self.getter(value) {
            self.set_below(0, Value::UNDEFINED);
            self.ask(0, this, getter, self.next);
        }
        Ok(())
    }

    /// `value instanceof class`. The step begins again after what it asks of the script, and then the answer is in the place
    /// of the class, and nothing in that of the value.
    fn is_made_by(&mut self, start: usize) -> Result<(), Raised> {
        let (value, class) = (self.below(1), self.below(0));
        if value == Value::EMPTY {
            self.replace(2, Value::bool(self.is_true(class)));
            return Ok(());
        }
        if self.is_plain(class) {
            return Err(self.unknown(Value::UNDEFINED, Fault::NotCallable));
        }
        let method = self.get(class, Value::symbol(Word::HasInstance))?;
        if !method.is_nothing() {
            self.memory.need(2 * HEADROOM)?;
            self.set_below(1, Value::EMPTY);
            for word in [Value::UNDEFINED, Value::int(0), class, method, value] {
                self.memory.push(word);
            }
            self.pc = start;
            self.next = Some(Call { count: 1, flags: TAKES });
            if let Some(getter) = self.getter(method) {
                self.ask(1, class, getter, self.next);
            }
            return Ok(());
        }
        if let Some(bound) = self.bound(class) {
            self.set_below(0, self.memory.get(bound, 0));
            self.pc = start;
            return Ok(());
        }
        if !self.is_function(class) {
            return Err(self.unknown(Value::UNDEFINED, Fault::NotCallable));
        }
        let mut is_one = false;
        if !self.is_plain(value) {
            let prototype = self.get(class, Value::known(Word::Prototype))?;
            if self.is_plain(prototype) || self.getter(prototype).is_some() {
                return Err(self.no_object(prototype));
            }
            is_one = self.climb(value, prototype)? == prototype;
        }
        self.replace(2, Value::bool(is_one));
        Ok(())
    }

    /// Has an operand that is an object of any kind turned into a plain value, by a function that can be one of the script.
    /// After that this call goes on, or the step begins again if there is none. It says whether the operand is one.
    fn converts(&mut self, operand: usize, hint: Hint, again: Option<Call>) -> bool {
        let object = self.below(operand);
        if self.is_plain(object) {
            return false;
        }
        self.memory.push(Call::to_value(again));
        let wants = match hint {
            Hint::Number => 0,
            Hint::Text => WANTS_TEXT,
            Hint::Any => WANTS_ANY,
        };
        self.memory.push(Value::int(operand as i32 | wants));
        self.memory.push(object);
        self.next = Some(Call { count: 0, flags: SEEKS });
        true
    }

    /// The same for the key or the number that a step is about.
    fn converts_for(&mut self, step: Step) -> Result<bool, Raised> {
        let (operand, hint) = match step {
            Step::Count | Step::Plus | Step::Negate | Step::BitNot => (0, Hint::Number),
            Step::Index | Step::IndexKeep | Step::MethodIndex | Step::Delete | Step::GetSuper | Step::MethodSuper => {
                (0, Hint::Text)
            }
            _ => (1, Hint::Text),
        };
        let other = self.below(1 - operand);
        // What cannot have a field is told before its key is asked for a text.
        if step == Step::In && self.is_plain(other) {
            return Err(self.no_object(other));
        }
        if self.is_plain(self.below(operand)) {
            // A typed list takes numbers.
            let is_view = step == Step::SetIndex && self.kind(self.below(2)) == Kind::View;
            return Ok(is_view && self.converts(0, Hint::Number, None));
        }
        if matches!(step, Step::Index | Step::IndexKeep | Step::MethodIndex | Step::Delete) && other.is_nothing() {
            return Err(self.unknown(Value::UNDEFINED, Fault::NoMember));
        }
        Ok(self.converts(operand, hint, None))
    }

    /// The same for the first one of so many operands, for a step that begins again.
    fn converts_some(&mut self, operands: usize, hint: Hint) -> bool {
        self.memory.add_work(operands / 4);
        (0..operands).rev().any(|operand| self.converts(operand, hint, None))
    }

    /// Finds what turns the object on the stack into a plain value: `Symbol.toPrimitive`, and then `valueOf` and `toString`,
    /// the one that is wanted first.
    fn seek(&mut self, count: usize) -> Result<Option<Stop>, Raised> {
        let (note, object) = (self.below(count + 1).as_int().unwrap_or(0), self.below(count));
        let way = (note / TRIED) & 3;
        let name = match (way, note & WANTS_TEXT != 0) {
            (0, _) => Value::symbol(Word::ToPrimitive),
            (1, false) | (2, true) => Value::known(Word::ValueOf),
            (1, true) | (2, false) => Value::known(Word::ToString),
            _ => return Err(self.memory.raise(Fault::NotPlain)),
        };
        let method = if count == 0 { self.get(object, name)? } else { self.below(0) };
        if let Some(getter) = self.getter(method) {
            self.memory.push(Value::EMPTY);
            self.ask(0, object, getter, Some(Call { count: 1, flags: SEEKS }));
            return Ok(None);
        }
        if !self.is_function(method) {
            if way == 0 && !method.is_nothing() {
                return Err(self.unknown(Value::UNDEFINED, Fault::NotCallable));
            }
            self.memory.depth -= count + 2;
            self.seek_next(note, object);
            return Ok(None);
        }
        self.memory.depth -= count;
        self.memory.push(method);
        if way == 0 {
            self.memory.push(Value::known(match note & (WANTS_TEXT | WANTS_ANY) {
                0 => Word::Number,
                WANTS_TEXT => Word::String,
                _ => Word::Default,
            }));
        }
        self.next = Some(Call { count: (way == 0) as usize, flags: CONVERTS });
        Ok(None)
    }

    /// The next way is looked for.
    fn seek_next(&mut self, note: i32, object: Value) {
        self.memory.push(Value::int(note + TRIED));
        self.memory.push(object);
        self.next = Some(Call { count: 0, flags: SEEKS });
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

    pub fn top_value(&self, unit: u8, index: usize) -> Value {
        let names = self.memory.unit_word(unit, UnitWord::Names).as_block().unwrap_or_default();
        self.memory.get(names, 1 + index)
    }

    fn set_top(&mut self, unit: u8, index: usize, value: Value) {
        if let Some(names) = self.memory.unit_word(unit, UnitWord::Names).as_block() {
            self.memory.set(names, 1 + index, value);
        }
    }

    /// Finds a name at the top of the files, but for one of them.
    fn find_top(&self, name: Value, but: Option<u8>) -> Result<Option<Top>, Raised> {
        let found = self.memory.task.once(|| self.look_in_files(name, but))?;
        Ok(found.as_int().map(|place| self.top((place >> 16) as u8, (place & 0xffff) as usize)))
    }

    fn look_in_files(&self, name: Value, but: Option<u8>) -> Result<Value, Raised> {
        let search = self.search(name);
        let task = &self.memory.task;
        let (mut first, mut start) = ((task.at() >> 16) as u8, task.at() & 0xffff);
        while let Some(unit) = self.memory.next_unit(first) {
            self.memory.add_work(1);
            let seen = self.memory.unit_word(unit, UnitWord::Seen).as_int().unwrap_or(0);
            if seen > 0 && but != Some(unit) {
                let place = self.look_in_file(unit, if unit == first { start } else { 0 }, &search, IS_HIDDEN)?;
                if place != Value::EMPTY {
                    return Ok(place);
                }
            }
            (first, start) = (unit + 1, 0);
        }
        Ok(Value::EMPTY)
    }

    /// Goes through the names at the top of a file, but for those of a kind.
    fn look_in_file(&self, unit: u8, first: usize, search: &Search, but: u8) -> Result<Value, Raised> {
        for index in first..self.tops(unit).1 {
            self.memory.add_work(1);
            let place = (unit as usize) << 16 | index;
            self.memory.task.go_to(place)?;
            let top = self.top(unit, index);
            if top.flags & but == 0 && self.is_it(search, top.name)? {
                return Ok(Value::int(place as i32));
            }
        }
        Ok(Value::EMPTY)
    }

    /// What a part of the library has under a name.
    pub fn exported(&self, unit: u8, name: Value) -> Result<Option<Value>, Raised> {
        let found = self.memory.task.once(|| {
            let first = self.memory.task.at() & 0xffff;
            self.look_in_file(unit, first, &self.search(name), IS_CONSTANT)
        })?;
        Ok(found.as_int().map(|place| self.top_value(unit, (place & 0xffff) as usize)))
    }

    /// The name with this number among those. What the part has for itself is `undefined`, and behind the last one is
    /// nothing.
    pub fn exported_name(&self, unit: u8, index: usize) -> Option<Value> {
        let is_there = index < self.tops(unit).1;
        is_there
            .then(|| self.top(unit, index))
            .map(|top| if top.flags & IS_CONSTANT == 0 { top.name } else { Value::UNDEFINED })
    }

    fn find_name(&self, name: Value) -> Result<Option<Named>, Raised> {
        let names = self.memory.unit_word(self.unit, UnitWord::Names).as_block();
        if let Some(own) = names.filter(|&names| self.memory.shape(names) == Shape::Object)
            && let Some(place) = self.find_field(own, name)?
        {
            return Ok(Some(Named::Field(own, place)));
        }
        if let Some(top) = self.find_top(name, None)? {
            return Ok(Some(Named::Top(top)));
        }
        let global = self.memory.root(Root::Global).as_block().unwrap_or_default();
        Ok(self.find_field(global, name)?.map(|place| Named::Field(global, place)))
    }

    /// What a script has under a name that is at the top of a file.
    pub fn get_top(&mut self, name: Value) -> Result<Option<Value>, Raised> {
        let top = self.find_top(name, None)?;
        top.map(|top| self.checked(self.top_value(top.unit, top.index), top.name)).transpose()
    }

    /// Writes such a name, if there is one.
    pub fn put_top(&mut self, name: Value, value: Value) -> Result<bool, Raised> {
        let top = self.find_top(name, None)?;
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

    /// The value of a name that the file does not have itself, if there is one, or the slot with its getter.
    fn look_up(&mut self, name: Value) -> Result<Option<Value>, Raised> {
        // No name of a script hides one from the library.
        if self.is_library(self.unit) {
            return match name.tag() {
                Tag::Known(Word::Expressions) => self.method(Part::Expressions, name),
                Tag::Known(Word::Written) => self.method(Part::Written, name),
                Tag::Known(word) if word.is_of_the_library() => Ok(Some(Value::native(word))),
                _ => self.global(name),
            };
        }
        match self.find_name(name)? {
            Some(Named::Top(top)) => self.checked(self.top_value(top.unit, top.index), name).map(Some),
            Some(Named::Field(object, place)) => Ok(Some(self.opened(self.memory.get(object, place)))),
            None => self.global(name),
        }
    }

    /// What the engine and the host have under a name.
    pub fn global(&mut self, name: Value) -> Result<Option<Value>, Raised> {
        match name.tag() {
            Tag::Known(Word::Global) => Ok(Some(Value::prototype(Word::Global))),
            Tag::Known(Word::GlobalThis) => Ok(Some(self.memory.root(Root::Global))),
            Tag::Known(Word::NaN) => self.new_number(f64::NAN).map(Some),
            Tag::Known(Word::Infinity) => self.new_number(f64::INFINITY).map(Some),
            Tag::Known(Word::Math) => Ok(Some(Value::prototype(Word::Math))),
            Tag::Known(word) if word.is_global() => match Part::of_global(word) {
                Some(part) => self.method(part, name),
                None => Ok(Some(Value::native(word))),
            },
            _ => self.host_member(0, name),
        }
    }

    /// Gives the value on the stack to a name.
    fn store(&mut self, name: Value) -> Result<(), Raised> {
        let value = self.below(0);
        let global = self.memory.root(Root::Global);
        match self.find_name(name)? {
            Some(Named::Top(top)) => return self.write_top(top, value),
            Some(Named::Field(object, place)) => {
                if self.block_of(self.memory.get(object, place), Shape::Slot).is_none() && self.memory.level(object) < 3
                {
                    self.memory.set(object, place, value);
                    return Ok(());
                }
            }
            None if self.global(name)?.is_none() => return Err(self.unknown(name, Fault::NotDefined)),
            // From here on it is one of the script, and hides what the engine or the host has.
            None => {}
        }
        let setter = self.set(global, name, value)?;
        self.call_setter(setter, global, value);
        Ok(())
    }

    /// Hides the name of this file in the ones before it.
    fn publish(&mut self, index: usize) -> Result<(), Raised> {
        let top = self.find_top(self.top(self.unit, index).name, Some(self.unit))?;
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

    // Errors.

    /// Something went wrong where the script stands, and from here on it is an error that looks for who catches it.
    pub fn start_throw(&mut self, fault: Fault) {
        if fault.can_be_caught() {
            (self.thrown, self.look) = (Some(fault), self.frame);
        } else {
            self.fault = Some(fault);
        }
    }

    /// The script ends for a reason that is no error of its own.
    pub fn forget_error(&mut self) {
        self.thrown = None;
        self.memory.set_root(Root::Trace, Value::UNDEFINED);
    }

    /// The trap that an error in this frame goes to, or 0.
    fn trap(&self, frame: usize) -> usize {
        if self.is_host(frame) { 0 } else { number_of(self.memory.stack(frame + TRAP)) }
    }

    pub fn set_trap(&mut self, trap: Value) {
        self.memory.set_stack(self.frame + TRAP, trap);
    }

    /// This is thrown where the script stands now, which is not where the step began.
    pub fn throw_now(&mut self, value: Value, trace: Value) {
        self.memory.set_root(Root::Thrown, value);
        self.memory.set_root(Root::Trace, trace);
        self.start_throw(Fault::Thrown);
    }

    /// Goes on with what was thrown before an iterator was closed, which is on the stack with its trace.
    pub fn rethrow(&mut self) {
        let trace = self.memory.pop();
        let value = self.memory.pop();
        self.throw_now(value, trace);
    }

    /// Goes on with an error, in turns:
    ///
    /// 1. It looks for a trap from frame to frame, and changes nothing. If there is none, the script ends with every frame
    ///    still there.
    /// 2. What went wrong in the machine becomes an object. What is no error gets a trace beside it, because a `finally`
    ///    throws it again.
    /// 3. The frames above the trap end, one after the other, and the host hears of its calls among them.
    /// 4. The script goes on at the trap. If that is of an iterator, this one is closed, and then the error goes on.
    ///
    /// The `return` of a generator goes the same way when somebody asked for it from outside, but only within its frame and
    /// past every `catch`: see [`Machine::returned`].
    fn throw_on(&mut self, fault: Fault) -> Result<Option<Stop>, Raised> {
        let thrown = self.memory.root(Root::Thrown);
        let returned = if fault == Fault::Thrown { self.returned(thrown) } else { None };
        if let Some(value) = returned.filter(|_| self.trap(self.frame) == 0) {
            self.thrown = None;
            let result = self.leave(value);
            if result.is_err() && !matches!(self.memory.end(), End::Wrong(_)) {
                self.thrown = Some(fault);
            }
            return result;
        }
        while self.look != 0 && self.trap(self.look) == 0 {
            self.look = self.before(self.look);
            self.memory.add_work(1);
            if self.memory.task.is_over() {
                return Ok(None);
            }
        }
        if self.look == 0 {
            return Err(self.uncaught(fault));
        }
        self.memory.is_clean = false;
        if fault != Fault::Thrown {
            let error = self.new_error_of(fault)?;
            self.memory.set_root(Root::Thrown, error);
            self.thrown = Some(Fault::Thrown);
            return Ok(None);
        }
        let value = thrown;
        let has_trace = returned.is_some() || self.trace_of(value).is_some();
        if self.memory.root(Root::Trace) == Value::UNDEFINED && !has_trace {
            let trace = self.new_trace(None, Value::UNDEFINED)?;
            self.memory.set_root(Root::Trace, trace);
            return Ok(None);
        }

        if self.file != 0 {
            self.memory.set_root(Root::File, Value::UNDEFINED);
            self.memory.forget_wrong();
            return Ok(Some(Stop::Left(core::mem::take(&mut self.file))));
        }
        if let Some(call) = self.next.take() {
            // It did not get a frame yet.
            return Ok(self.left_call(call.flags, call.words()));
        }
        if self.frame != self.look {
            if let Some(id) = self.waits(self.frame) {
                self.memory.set_stack(self.frame + SCOPE, Value::EMPTY);
                return Ok(Some(Stop::Left(id)));
            }
            let flags = self.drop_frame();
            return Ok(self.left_call(flags, (flags & IS_NEW != 0) as usize));
        }

        let trap = self.frame + self.trap(self.frame);
        let [place, scope, before] = [0, 1, 2].map(|index| self.memory.stack(trap + index));
        let Some(place) = place.as_int() else {
            // It is what an iterator is in.
            let is_async = self.array_length(place) == Some(3);
            let close = self.help(match (is_async, returned.is_some()) {
                (false, false) => Help::Quit,
                (false, true) => Help::Close,
                (true, false) => Help::QuitAsync,
                (true, true) => Help::CloseAsync,
            })?;
            self.memory.need(HEADROOM)?;
            self.memory.depth = trap;
            self.set_trap(scope);
            self.memory.push(value);
            self.memory.push(self.memory.root(Root::Trace));
            self.call_with(close, &[place], if is_async { QUITS } else { RETHROWS });
            self.forget_error();
            return Ok(None);
        };
        let is_finally = Step::from_byte(self.memory.code_byte(place as usize)) == Step::Aside;
        self.set_trap(before);
        if returned.is_some() && !is_finally {
            return Ok(None);
        }
        self.memory.depth = trap;
        self.set_scope(scope);
        self.memory.push(value);
        self.pc = place as usize;
        self.thrown = None;
        for root in [Root::Thrown, Root::Subject] {
            self.memory.set_root(root, Value::UNDEFINED);
        }
        if !is_finally {
            self.memory.set_root(Root::Trace, Value::UNDEFINED);
        }
        Ok(None)
    }

    /// The call of the host that ends with one that has these flags and so many words on the stack: that one itself, or the
    /// one that waits for what it gives.
    fn left_call(&self, mut flags: i32, mut words: usize) -> Option<Stop> {
        while matches!(flags & AFTER, CONVERTS | SEEKS | TAKES) {
            let call = Call::from_value(self.below(words + 1))?;
            (flags, words) = (call.flags, words + 2 + call.words());
        }
        (flags & AFTER == FROM_HOST).then(|| Stop::Left(number_of(self.below(words)) as u32))
    }

    /// Nobody catches it. What became an object on its way through a `finally` is what it was before.
    fn uncaught(&mut self, fault: Fault) -> Raised {
        let trace = self.trace_of(self.memory.root(Root::Thrown)).filter(|_| fault == Fault::Thrown);
        let Some(trace) = trace else { return self.memory.raise(fault) };
        self.memory.set_root(Root::Trace, Value::block(trace));
        let (fault, subject) = self.fault_of(trace).unwrap_or((fault, Value::UNDEFINED));
        self.memory.set_root(Root::Subject, subject);
        self.thrown = Some(fault);
        self.memory.raise(fault)
    }

    // Steps.

    /// Runs for about so many steps. Each turn does a part of a collection, or a step, or a part of one that takes long.
    pub fn run(&mut self, budget: u32) -> Result<Stop, Fault> {
        let mut left = budget.saturating_mul(STEP);
        if self.memory.collection.is_over() && self.memory.root(Root::Held) != Value::UNDEFINED {
            // The host is done with what it made, or made it for nobody.
            self.memory.set_root(Root::Held, Value::UNDEFINED);
            self.memory.is_clean = false;
        }
        while left > 0 {
            self.memory.begin();
            if !self.memory.collection.is_over() {
                if let Some(stop) = self.collect() {
                    return Ok(stop);
                }
            } else if self.is_over {
                return Ok(Stop::Idle);
            } else {
                let (start, depth, next) = (self.pc, self.memory.depth, self.next);
                let result = match self.thrown {
                    Some(fault) => self.throw_on(fault),
                    None if self.is_still() => self.go_on(),
                    None => self.step(),
                };
                match result {
                    Ok(None) => self.memory.task.end(),
                    Ok(Some(stop)) => {
                        self.memory.task.end();
                        return Ok(stop);
                    }
                    Err(Raised) => {
                        let end = core::mem::replace(&mut self.pc, start);
                        (self.memory.depth, self.next) = (depth, next);
                        match self.memory.end() {
                            // The next turn begins the step again, and goes on where this one ended.
                            End::Again => {}
                            End::Lack(words) => self.memory.start_collection(words, 0, false),
                            End::Wrong(fault) => {
                                if let Some(code) = self.needs_code {
                                    self.memory.task.end();
                                    return Ok(Stop::NeedsCode(code));
                                }
                                if let Some(part) = self.needs {
                                    self.memory.task.end();
                                    return Ok(Stop::Needs(part));
                                }
                                // An error is where the step ends.
                                self.pc = end;
                                if self.thrown.is_some() {
                                    return Err(fault);
                                }
                                if !fault.can_be_caught() {
                                    self.forget_error();
                                    return Err(fault);
                                }
                                self.memory.task.end();
                                if fault != Fault::Thrown {
                                    self.memory.set_root(Root::Trace, Value::UNDEFINED);
                                }
                                self.start_throw(fault);
                            }
                        }
                    }
                }
            }
            left = left.saturating_sub(STEP.saturating_add(self.memory.work()));
        }
        Ok(Stop::Paused)
    }

    /// Goes on with the collection. It stops when that was one for the host, and is over: then the host does what it wanted
    /// the room for before the script takes it.
    fn collect(&mut self) -> Option<Stop> {
        self.memory.collect_some();
        if !self.memory.collection.is_over() {
            return None;
        }
        self.met = [NOT_MET; 8];
        self.mark.set(Mark::NONE);
        if self.memory.collection.is_asked {
            return Some(Stop::Paused);
        }
        (!self.memory.has_room()).then_some(Stop::NeedsRoom)
    }

    /// No code runs: goes on with what the host did, and with what waits, the jobs first.
    fn go_on(&mut self) -> Result<Option<Stop>, Raised> {
        if self.file != 0
            && let Some(file) = self.memory.root(Root::File).as_spot()
        {
            self.enter_file(file.unit)?;
            return Ok(None);
        }
        self.memory.need(HEADROOM)?;
        if self.frame != 0 {
            let detail = self.memory.stack(self.frame + TRAP);
            // What was called while the script waited left them, so they come before what follows that wait.
            let has_jobs = detail == Value::TRUE && self.memory.root(Root::FirstJob) != Value::EMPTY;
            match self.scope() {
                Value::EMPTY if !has_jobs => {
                    let answer = self.this();
                    let flags = self.drop_frame();
                    return self.hand(answer, flags);
                }
                Value::TRUE => {
                    let promised = self.help(Help::Promised)?;
                    let id = self.this();
                    let flags = self.drop_frame();
                    self.call_with(promised, &[id], flags);
                    return Ok(None);
                }
                Value::NULL => {
                    self.memory.set_root(Root::Subject, detail);
                    let fault = self.this().as_int().and_then(|bits| Fault::unpack(bits as u32));
                    return Err(self.memory.raise(fault.unwrap_or(Fault::Busy)));
                }
                _ if detail != Value::TRUE => return Ok(Some(Stop::Idle)),
                _ => {}
            }
        }
        if self.enter(JOBS, DROPS)? {
            return Ok(None);
        }
        let last = self.memory.root(Root::Last);
        if last != Value::UNDEFINED {
            self.memory.set_root(Root::Last, Value::UNDEFINED);
            self.call_with(last, &[], DROPS);
            return Ok(None);
        }
        Ok(if self.enter(CALLS, FROM_HOST)? { None } else { Some(Stop::Idle) })
    }

    /// Does one step, or as much of it as a turn has time for. As long as it can still give up, it takes nothing off the
    /// stack, and changes nothing that decides about its [tasks](crate::task).
    fn step(&mut self) -> Result<Option<Stop>, Raised> {
        self.memory.is_clean = false;
        self.memory.need(HEADROOM)?;
        if let Some(call) = self.next.take() {
            if call.flags & AFTER == SEEKS {
                return self.seek(call.count);
            }
            if call.flags & AFTER == QUITS && call.count == 0 {
                return self.wait(Body::QUITS);
            }
            return self.call(call);
        }
        let at = self.pc + 1;
        let step = Step::from_byte(self.memory.code_byte(self.pc));
        self.pc = at + step.size();
        // What it needs from the bytes behind it: the first two as one number, or only the first one.
        let half = self.memory.code_half(at);
        let byte = half as u8;
        let name = name_value(half, self.unit);
        match step {
            Step::End => {
                let result = self.memory.root(Root::Result);
                return self.leave(result);
            }
            Step::Text | Step::WideText | Step::RawText => self.pc += self.memory.code_half(at + 2) as usize,
            Step::Texts => self.pc += byte as usize * 4,
            Step::Line | Step::Lines => {}
            Step::Body => {
                let count = (half >> 8) as usize;
                self.memory.need(count + HEADROOM)?;
                for _ in 0..count {
                    self.memory.push(Value::UNDEFINED);
                }
            }
            Step::Names => {
                let count = half as usize;
                let names = self.memory.allocate(Shape::Scope, (1 + count) * WORD)?;
                self.memory.set_unit_word(self.unit, UnitWord::Names, Value::block(names));
                // No script sees those of the library, and they hide none of its own.
                let seen = if self.is_part() { 0 } else { count };
                self.memory.set_unit_word(self.unit, UnitWord::Seen, Value::int(seen as i32));
                self.memory.push(Value::int(seen as i32));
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
                let this = self.seen_this()?;
                self.memory.push(this);
            }
            Step::Byte => self.memory.push(Value::int(byte as i32)),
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
                self.memory.push(self.memory.stack(self.frame + LOCALS + byte as usize));
            }
            Step::SetLocal => {
                let place = self.frame + LOCALS + byte as usize;
                self.memory.set_stack(place, self.below(0));
            }
            Step::Argument => {
                let value = self.memory.stack(self.argument_place(byte));
                self.memory.push(if value == Value::EMPTY { Value::UNDEFINED } else { value });
            }
            Step::SetArgument => {
                self.memory.set_stack(self.argument_place(byte), self.below(0));
            }
            Step::Outer | Step::SetOuter => {
                let scope = self.outer(byte);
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
                self.put(value, self.memory.root(Root::Global));
            }
            Step::SetGlobal => self.store(name)?,
            Step::TypeofGlobal => {
                let value = self.look_up(name)?.unwrap_or(Value::UNDEFINED);
                self.memory.push(Value::known(self.type_word(value)));
            }
            Step::Declare => {
                let names = self.memory.unit_word(self.unit, UnitWord::Names).as_block().unwrap_or_default();
                if self.find_field(names, name)?.is_none() {
                    self.add_field(names, name, Value::UNDEFINED)?;
                }
            }
            Step::Itself => self.memory.push(self.function(self.frame)),
            Step::Blank => {
                let place = self.frame + LOCALS + byte as usize;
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
                let scope = self.outer(byte - 1);
                self.set_scope(self.memory.get(scope, 0));
            }
            Step::Renew => {
                let old = self.outer(0);
                let new = self.memory.allocate(Shape::Scope, self.memory.words(old) * WORD)?;
                self.memory.copy(self.memory.span(old), self.memory.span(new).start)?;
                self.set_scope(Value::block(new));
            }
            Step::Given => {
                let value = self.memory.stack(self.argument_place(byte));
                if value != Value::EMPTY && value != Value::UNDEFINED {
                    self.pc = self.memory.code_half(at + 1) as usize;
                }
            }
            Step::Rest => {
                let first = self.argument_place(byte);
                // Those that the caller left out are the last ones.
                let mut end = self.frame;
                while end > first && self.memory.stack(end - 1) == Value::EMPTY {
                    end -= 1;
                }
                let list = self.new_array()?;
                self.append_all(list.as_block().unwrap_or_default(), first, end - first)?;
                self.memory.push(list);
            }

            // The key is a text or a number, whatever becomes of the rest, and so are the operands of these.
            Step::Index
            | Step::IndexKeep
            | Step::MethodIndex
            | Step::Delete
            | Step::GetSuper
            | Step::MethodSuper
            | Step::SetIndex
            | Step::FieldIndex
            | Step::In
            | Step::SetSuper
            | Step::GetterIndex
            | Step::SetterIndex
            | Step::ClassMethodIndex
            | Step::Count
            | Step::Plus
            | Step::Negate
            | Step::BitNot
                if self.converts_for(step)? =>
            {
                self.pc = at - 1;
            }
            Step::Get
            | Step::GetKeep
            | Step::Method
            | Step::Index
            | Step::IndexKeep
            | Step::MethodIndex
            | Step::GetSuper
            | Step::MethodSuper => {
                let is_named = matches!(step, Step::Get | Step::GetKeep | Step::Method);
                let key = if is_named { name } else { self.key(self.below(0))? };
                let (this, value) = if matches!(step, Step::GetSuper | Step::MethodSuper) {
                    let this = self.seen_this()?;
                    (this, self.get_from(self.above(), this, key)?)
                } else {
                    let object = self.below(!is_named as usize);
                    (object, self.get(object, key)?)
                };
                match step {
                    Step::Index => self.memory.depth -= 2,
                    Step::Get | Step::GetSuper | Step::MethodIndex => self.memory.depth -= 1,
                    Step::IndexKeep => self.set_below(0, key),
                    Step::MethodSuper => self.set_below(0, this),
                    _ => {}
                }
                if matches!(step, Step::Method | Step::MethodIndex | Step::MethodSuper) {
                    self.expect_call(value, key);
                }
                self.put(value, this);
            }
            Step::Set | Step::SetIndex | Step::SetSuper => {
                let value = self.below(0);
                let key = if step == Step::Set { name } else { self.key(self.below(1))? };
                let (target, setter) = if step == Step::SetSuper {
                    let this = self.seen_this()?;
                    (this, self.set_from(self.above(), this, key, value)?)
                } else {
                    let target = self.below(if step == Step::Set { 1 } else { 2 });
                    (target, self.set(target, key, value)?)
                };
                self.replace(if step == Step::SetIndex { 3 } else { 2 }, value);
                self.call_setter(setter, target, value);
            }
            Step::Delete => {
                let key = self.key(self.below(0))?;
                self.delete(self.below(1), key)?;
                self.replace(2, Value::TRUE);
            }
            Step::In => {
                let key = self.key(self.below(1))?;
                let value = Value::bool(self.has(self.below(0), key)?);
                self.replace(2, value);
            }
            Step::Field
            | Step::FieldIndex
            | Step::Getter
            | Step::Setter
            | Step::GetterIndex
            | Step::SetterIndex
            | Step::ClassMethod
            | Step::ClassMethodIndex => {
                let is_named = matches!(step, Step::Field | Step::Getter | Step::Setter | Step::ClassMethod);
                let key = self.key(if is_named { name } else { self.below(1) })?;
                let (target, value) = (self.below(1 + !is_named as usize), self.below(0));
                let is_of_class = matches!(step, Step::ClassMethod | Step::ClassMethodIndex);
                let what = match step {
                    Step::ClassMethod => self.memory.code_byte(at + 2),
                    Step::ClassMethodIndex => byte,
                    Step::Field | Step::FieldIndex => METHOD,
                    Step::Getter | Step::GetterIndex => GETTER,
                    _ => SETTER,
                };
                let shown = if is_of_class { 0 } else { Lets::SHOW };
                if what == METHOD {
                    self.define_plain(target, key, value, Lets::HIDDEN | shown)?;
                } else {
                    self.define_accessor(target, key, value, what == SETTER, Lets::CHANGE | shown)?;
                }
                if is_of_class {
                    self.set_home(target, value);
                }
                self.memory.depth -= 1 + !is_named as usize;
            }

            Step::PrivateKey => {
                let key = self.new_symbol(name, Symbol::PRIVATE)?;
                self.memory.push(key);
            }
            Step::GetPrivate | Step::GetPrivateKeep | Step::MethodPrivate => {
                let object = self.below(1);
                let (fields, place) = self.private(object, self.below(0))?;
                let value = self.memory.get(fields, place);
                let found = self.opened(value);
                if found == Value::UNDEFINED && found != value && self.is_accessor(value) {
                    return Err(self.memory.raise(Fault::NotWritable));
                }
                match step {
                    Step::GetPrivate => self.memory.depth -= 2,
                    Step::MethodPrivate => {
                        self.memory.pop();
                        self.expect_call(found, Value::UNDEFINED);
                    }
                    _ => {}
                }
                self.put(found, object);
            }
            Step::SetPrivate => {
                let (target, value) = (self.below(2), self.below(0));
                let setter = self.set_private(target, self.below(1), value)?;
                self.replace(3, value);
                self.call_setter(setter, target, value);
            }
            Step::AddPrivate => {
                self.add_private(self.below(2), self.below(1), self.below(0), byte)?;
                self.memory.depth -= 2;
            }
            Step::HasPrivate => {
                let object = self.below(0);
                if self.is_plain(object) {
                    return Err(self.no_object(object));
                }
                let is_there = self.find_private(object, self.below(1))?.is_some();
                self.replace(2, Value::bool(is_there));
            }

            Step::Count => {
                let count = Count::from_byte(byte);
                let old = self.number_value(self.below(0))?;
                let new = self.calculate(if count.down { Step::Subtract } else { Step::Add }, old, Value::int(1))?;
                self.memory.push(new);
                for index in 1..=count.below as usize {
                    self.set_below(index, self.below(index + 1));
                }
                self.set_below(count.below as usize + 1, if count.gives_old { old } else { new });
            }

            Step::Plus => {
                let value = self.number_value(self.below(0))?;
                self.set_below(0, value);
            }
            Step::Negate => {
                let number = self.to_number(self.below(0))?;
                let value = self.new_number(-number)?;
                self.set_below(0, value);
            }
            Step::Not => self.set_below(0, Value::bool(!self.is_true(self.below(0)))),
            Step::BitNot => {
                let bits = self.bits(self.below(0))?;
                let value = self.new_whole(!bits as i32 as i64)?;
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
            | Step::BitOr
            | Step::Power => {
                let (left, right) = (self.below(1), self.below(0));
                if self.converts_some(2, if step == Step::Add { Hint::Any } else { Hint::Number }) {
                    self.pc = at - 1;
                } else if step == Step::Add && [left, right].iter().any(|value| self.kind(*value) == Kind::Text) {
                    self.join_operands(2, at - 1)?;
                } else {
                    let value = self.calculate(step, left, right)?;
                    self.replace(2, value);
                }
            }
            Step::Join => {
                if self.converts_some(byte as usize, Hint::Text) {
                    self.pc = at - 1;
                } else {
                    self.join_operands(byte as usize, at - 1)?;
                }
            }
            Step::Less | Step::LessEqual | Step::Greater | Step::GreaterEqual => {
                if self.converts_some(2, Hint::Number) {
                    self.pc = at - 1;
                } else {
                    let value = Value::bool(self.compare(step, self.below(1), self.below(0))?);
                    self.replace(2, value);
                }
            }
            Step::Equal | Step::NotEqual => {
                let is_same = self.is_same(self.below(1), self.below(0))?;
                self.replace(2, Value::bool(is_same == (step == Step::Equal)));
            }
            Step::LooseEqual | Step::LooseNotEqual => {
                let (left, right) = (self.below(1), self.below(0));
                // An object is only turned into something else next to what is none.
                let is_mixed = self.is_plain(left) != self.is_plain(right);
                if is_mixed && !left.is_nothing() && !right.is_nothing() {
                    self.converts_some(2, Hint::Any);
                    self.pc = at - 1;
                } else {
                    let is_same = self.is_nearly_same(left, right)?;
                    self.replace(2, Value::bool(is_same == (step == Step::LooseEqual)));
                }
            }
            Step::InstanceOf => self.is_made_by(at - 1)?,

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
            Step::Nullish | Step::Defined => {
                let value = self.below(0);
                if value == Value::UNDEFINED || step == Step::Nullish && value == Value::NULL {
                    self.memory.pop();
                } else {
                    self.pc = half as usize;
                }
            }
            Step::Optional | Step::OptionalCall => {
                if self.below(0).is_nothing() {
                    self.replace(if step == Step::Optional { 1 } else { 2 }, Value::UNDEFINED);
                    self.pc = half as usize;
                }
            }
            Step::Some => {
                let value = self.below(0);
                if value.is_nothing() {
                    return Err(self.no_object(value));
                }
            }

            Step::Under => {
                // It is no member, so an error about it is not about the member that was asked for before it.
                self.expect_call(self.below(0), Value::UNDEFINED);
                self.memory.push(self.below(0));
                self.set_below(1, Value::UNDEFINED);
            }
            Step::Call => return self.call(Call { count: byte as usize, flags: 0 }),
            Step::CallAll => {
                let count = self.spread(self.memory.depth - 1, self.below(0), [self.below(2), self.below(1)])?;
                self.next = Some(Call { count, flags: 0 });
            }
            Step::NewAll => {
                // The function stays below as what the object is for.
                let place = self.memory.depth - 2;
                let count = self.spread(place + 3, self.below(0), [Value::EMPTY, self.below(1)])?;
                self.next = Some(Call { count, flags: IS_NEW });
            }
            Step::Gather => {
                let count = byte as usize;
                let list = self.new_array()?;
                self.append_all(list.as_block().unwrap_or_default(), self.memory.depth - count, count)?;
                self.memory.depth -= count;
                self.memory.push(list);
            }
            Step::New | Step::SuperCall => {
                let count = byte as usize;
                self.memory.add_work(count / 4);
                // `new` has its function there already.
                let has_function = step == Step::New;
                let ([function, target], flags) = match has_function {
                    true => ([self.below(count); 2], IS_NEW),
                    false => (self.parent_call()?, IS_NEW | BINDS),
                };
                let more = if has_function { 2 } else { 3 };
                for _ in 0..more {
                    self.memory.push(Value::EMPTY);
                }
                for index in 0..count {
                    self.set_below(index, self.below(index + more));
                }
                for (index, value) in [function, Value::EMPTY, target].into_iter().enumerate() {
                    self.set_below(count + index, value);
                }
                self.next = Some(Call { count, flags });
            }
            Step::SuperCallAll => {
                let [function, target] = self.parent_call()?;
                let target = self.memory.task.keep(target);
                let place = self.memory.depth - 1;
                let count = self.spread(place + 3, self.below(0), [Value::EMPTY, function])?;
                self.memory.set_stack(place, target);
                self.next = Some(Call { count, flags: IS_NEW | BINDS });
            }
            Step::NewTarget => self.memory.push(self.new_target()),
            Step::Return => {
                let value = self.below(0);
                return self.leave(value);
            }
            Step::Function => {
                self.new_function(self.pc as u16, Kin::PLAIN, Value::EMPTY)?;
                self.pc = half as usize;
            }
            Step::Arrow => {
                let mut this = self.this();
                let function = self.function(self.frame);
                let has_cell = self.block_of(function, Shape::Function).is_some_and(|block| {
                    self.memory.detail(block) == Kin::PLAIN
                        && (self.new_target() != Value::UNDEFINED
                            || self.memory.get(block, FUNCTION_HOME) != Value::EMPTY)
                });
                let is_new = has_cell && self.cell().is_none();
                if self.memory.task.keep(Value::bool(is_new)) == Value::TRUE {
                    this = self.new_cell(this, function, self.new_target())?;
                }
                self.new_function(self.pc as u16, Kin::ARROW, this)?;
                self.memory.set_stack(self.this_place(self.frame), this);
                self.pc = half as usize;
            }
            Step::Closure if self.is_part() && !self.is_class(half) => {
                self.memory.push(Value::function(Spot { unit: self.unit, at: half }));
            }
            Step::Closure => self.new_function(half, Kin::PLAIN, Value::EMPTY)?,

            Step::Array => {
                let array = self.new_array()?;
                self.memory.push(array);
            }
            Step::Append => {
                self.append(self.below(1), self.below(0))?;
                self.memory.pop();
            }
            Step::AppendAll => {
                let (list, value) = (self.below(1), self.below(0));
                if self.kind(value) == Kind::Array && self.is_listed(value)? {
                    self.append_list(list, value)?;
                    self.memory.pop();
                } else {
                    self.call_help(Help::Gather, 2, 0)?;
                }
            }
            Step::Object => {
                let object = self.new_object(Value::prototype(Word::Object))?;
                self.memory.push(object);
            }
            Step::Fields => self.call_help(Help::Fields, 2, 0)?,
            Step::FieldsBut => self.call_help(Help::FieldsBut, byte as usize + 1, 0)?,
            Step::Tagged => {
                let texts = self.template(half)?;
                self.memory.push(texts);
            }
            Step::Proto => {
                let (object, parent) = (self.below(1), self.below(0));
                if parent == Value::NULL || !self.is_plain(parent) {
                    self.set_parent(object, parent)?;
                }
                self.memory.pop();
            }
            Step::Home => self.set_home(self.below(1), self.below(0)),
            Step::Class => {
                let function = self.below(0);
                let prototype = self.make_class(function.as_block().unwrap_or_default(), self.below(1))?;
                self.set_below(1, function);
                self.set_below(0, prototype);
            }
            Step::ClassFields => {
                self.set_field_maker(self.below(1), self.below(0));
                self.memory.pop();
            }

            // The library makes one itself, for the keys that it wants.
            Step::Walk if self.block_of(self.below(0), Shape::Scope).is_some() => self.memory.push(self.below(0)),
            Step::Walk => {
                let walk = self.new_walk(self.below(0), Keys::ABOVE)?;
                self.memory.push(walk);
            }
            Step::NextKey => match self.walk_on(self.below(0).as_block().unwrap_or_default())? {
                Some(Value::NULL) => self.pc = half as usize,
                Some(key) => self.memory.push(key),
                None => self.pc = at - 1,
            },

            Step::Iterate => self.iterate(byte != 0)?,
            Step::Next | Step::NextPromise | Step::NextResult => self.advance(step, at - 1, 0)?,
            Step::Element | Step::Others => self.advance(step, at - 1, byte as usize)?,
            Step::CloseIterator => self.close_iterator(false)?,
            Step::CloseAsync => self.close_iterator(true)?,
            Step::Closed => {
                let value = self.below(0);
                if self.is_plain(value) {
                    return Err(self.no_object(value));
                }
                self.memory.pop();
            }

            Step::Start => return self.start_body(),
            Step::Yield => return self.yield_value(),
            Step::YieldAll => return self.yield_all(at - 1),
            // Nothing was closed.
            Step::Await if self.below(0) == Value::native(Word::End) => {}
            Step::Await => return self.wait(Body::AWAITS),

            Step::Drop => {
                self.memory.pop();
            }
            Step::Copy => self.memory.push(self.below(0)),
            Step::Reach => self.memory.push(self.below(byte as usize)),
            Step::Swap => {
                let value = self.below(0);
                self.set_below(0, self.below(1));
                self.set_below(1, value);
            }
            Step::Turn => {
                let value = self.below(0);
                self.set_below(0, self.below(1));
                self.set_below(1, self.below(2));
                self.set_below(2, value);
                // The two can be an iterator.
                let trap = self.trap(self.frame);
                if self.frame + trap == self.memory.depth - 3 {
                    self.set_trap(Value::int(trap as i32 + 1));
                }
            }
            Step::Nothing => self.memory.push(Value::EMPTY),
            Step::Result => {
                let value = self.memory.pop();
                self.memory.set_root(Root::Result, value);
            }
            Step::Clear => self.memory.set_root(Root::Result, Value::UNDEFINED),

            Step::Throw => {
                self.memory.set_root(Root::Trace, Value::UNDEFINED);
                return Err(self.throw(self.below(0)));
            }
            Step::Try => {
                let trap = self.memory.depth - self.frame;
                for value in [Value::int(half as i32), self.scope(), self.memory.stack(self.frame + TRAP)] {
                    self.memory.push(value);
                }
                self.memory.set_stack(self.frame + TRAP, Value::int(trap as i32));
            }
            Step::EndTry => {
                let trap = self.frame + self.trap(self.frame);
                self.memory.set_stack(self.frame + TRAP, self.memory.stack(trap + TRAP_WORDS - 1));
                // The value that a `return` gives is above it.
                for index in trap + TRAP_WORDS..self.memory.depth {
                    self.memory.set_stack(index - TRAP_WORDS, self.memory.stack(index));
                }
                self.memory.depth -= TRAP_WORDS;
            }
            Step::Aside => {
                self.memory.push(Value::int(self.pc as i32));
                self.pc = half as usize;
            }
            Step::Back => {
                self.pc = number_of(self.below(0));
                if Step::from_byte(self.memory.code_byte(self.pc)) == Step::Throw {
                    // The error only came by here, so it is where it was.
                    self.pc += 1;
                    return Err(self.throw(self.below(1)));
                }
                self.memory.pop();
            }

            Step::Misplaced => {
                return Err(self.memory.raise(match byte {
                    0 => Fault::MisplacedBreak,
                    1 => Fault::MisplacedContinue,
                    _ => Fault::MisplacedReturn,
                }));
            }
            Step::Regex => {
                let Some(class) = self.method(Part::Expressions, Value::known(Word::RegExp))? else {
                    return Err(self.unknown(Value::known(Word::RegExp), Fault::Unsupported(Missing::NotYet)));
                };
                let flags = name_value(self.memory.code_half(at + 2), self.unit);
                for value in [class, Value::EMPTY, class, name, flags] {
                    self.memory.push(value);
                }
                self.next = Some(Call { count: 2, flags: IS_NEW });
            }
            // The reader writes them already.
            _ => return Err(self.memory.raise(Fault::Unsupported(Missing::NotYet))),
        }
        Ok(None)
    }

    pub fn throw(&mut self, value: Value) -> Raised {
        self.memory.set_root(Root::Thrown, value);
        self.memory.raise(Fault::Thrown)
    }

    /// Something that is no object stands where one has to be.
    pub fn no_object(&mut self, value: Value) -> Raised {
        let name = if let Tag::Constant(word) = value.tag() { Value::known(word) } else { Value::UNDEFINED };
        self.memory.set_root(Root::Subject, name);
        self.memory.raise(Fault::NoObject)
    }

    /// A member is about to be called. When that cannot be, the script ends there, and its name is what the error is about.
    fn expect_call(&mut self, member: Value, name: Value) {
        if !self.is_function(member) {
            self.memory.set_root(Root::Subject, name);
        }
    }

    // Values.

    /// Whether a value is no object of any kind.
    pub fn is_plain(&self, value: Value) -> bool {
        matches!(
            self.kind(value),
            Kind::Undefined | Kind::Null | Kind::Boolean | Kind::Number | Kind::Text | Kind::Symbol
        )
    }

    pub fn number(&self, value: Value) -> Option<f64> {
        match value.tag() {
            Tag::Int(number) => Some(number as f64),
            Tag::Block(block) => self.memory.number(block),
            _ => None,
        }
    }

    pub fn is_true(&self, value: Value) -> bool {
        match value.tag() {
            Tag::Int(number) => number != 0,
            Tag::Constant(word) => word == Word::True,
            Tag::Known(word) => word != Word::Empty,
            Tag::Text(_) => true,
            _ => self.number(value).is_none_or(|number| number != 0.0 && !number.is_nan()),
        }
    }

    /// The number that a plain value is, as a value.
    pub fn number_value(&mut self, value: Value) -> Result<Value, Raised> {
        if self.kind(value) == Kind::Number {
            return Ok(value);
        }
        let number = self.to_number(value)?;
        self.new_number(number)
    }

    /// An operation on two plain values that are no texts to be joined.
    fn calculate(&mut self, step: Step, left: Value, right: Value) -> Result<Value, Raised> {
        // This core has no `f64` in hardware, so two whole numbers go without the library for it where they can.
        if let (Some(left), Some(right)) = (left.as_int(), right.as_int()) {
            let (left, right) = (left as i64, right as i64);
            let whole = match step {
                Step::Add => Some(left + right),
                Step::Subtract => Some(left - right),
                // What is -0 is no whole number.
                Step::Multiply => Some(left * right).filter(|whole| *whole != 0 || left | right >= 0),
                Step::Remainder => left.checked_rem(right).filter(|rest| *rest != 0 || left >= 0),
                _ => None,
            };
            if let Some(whole) = whole {
                return self.new_whole(whole);
            }
        }
        if matches!(step, Step::Add | Step::Subtract | Step::Multiply | Step::Divide | Step::Remainder | Step::Power) {
            let (left, right) = (self.to_number(left)?, self.to_number(right)?);
            let number = match step {
                Step::Add => left + right,
                Step::Subtract => left - right,
                Step::Multiply => left * right,
                Step::Divide => left / right,
                Step::Remainder => {
                    // It goes a bit at a time over the distance of the two powers.
                    self.memory.add_work(Digits::WORK);
                    number::remainder(left, right)
                }
                _ => self.power(left, right)?,
            };
            return self.new_number(number);
        }
        let (left, right) = (self.bits(left)?, self.bits(right)?);
        self.new_whole(match step {
            Step::ShiftLeft => left.wrapping_shl(right) as i32 as i64,
            Step::ShiftRight => (left as i32).wrapping_shr(right) as i64,
            Step::ShiftRightZero => left.wrapping_shr(right) as i64,
            Step::BitAnd => (left & right) as i32 as i64,
            Step::BitXor => (left ^ right) as i32 as i64,
            _ => (left | right) as i32 as i64,
        })
    }

    /// Joins so many plain operands. Those that are no texts become some first, one at a time: the step begins again then.
    fn join_operands(&mut self, count: usize, start: usize) -> Result<(), Raised> {
        self.memory.add_work(count / 4);
        let other = (0..count).rev().find(|operand| self.kind(self.below(*operand)) != Kind::Text);
        if let Some(operand) = other {
            let text = self.text_from(self.below(operand))?;
            self.set_below(operand, text);
            self.pc = start;
        } else {
            let text = self.join(self.memory.depth - count, count)?;
            self.replace(count, text);
        }
        Ok(())
    }

    /// Whether one of two plain values comes before the other, or is the same.
    fn compare(&mut self, step: Step, left: Value, right: Value) -> Result<bool, Raised> {
        let order = if let (Some(left), Some(right)) = (left.as_int(), right.as_int()) {
            Some(left.cmp(&right))
        } else if self.kind(left) == Kind::Text && self.kind(right) == Kind::Text {
            Some(self.compare_texts(left, right)?)
        } else {
            self.to_number(left)?.partial_cmp(&self.to_number(right)?)
        };
        Ok(match step {
            Step::Less => order == Some(Ordering::Less),
            Step::LessEqual => matches!(order, Some(Ordering::Less | Ordering::Equal)),
            Step::Greater => order == Some(Ordering::Greater),
            _ => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
        })
    }

    /// `left === right`
    fn is_same(&mut self, left: Value, right: Value) -> Result<bool, Raised> {
        if let (Some(left), Some(right)) = (self.number(left), self.number(right)) {
            return Ok(left == right);
        }
        if left == right {
            return Ok(true);
        }
        Ok(self.kind(left) == Kind::Text && self.kind(right) == Kind::Text && self.is_same_text(left, right)?)
    }

    /// `left == right`, once an object is not beside something that is none.
    fn is_nearly_same(&mut self, left: Value, right: Value) -> Result<bool, Raised> {
        if left.is_nothing() || right.is_nothing() {
            return Ok(left.is_nothing() && right.is_nothing());
        }
        let is_symbol = [left, right].iter().any(|value| self.kind(*value) == Kind::Symbol);
        if self.kind(left) == self.kind(right) || !self.is_plain(left) || is_symbol {
            return self.is_same(left, right);
        }
        Ok(self.to_number(left)? == self.to_number(right)?)
    }
}
