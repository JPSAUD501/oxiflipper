// SPDX-License-Identifier: GPL-3.0-only

//! Runs the code of a script, a step at a time.
//!
//! Everything that a running script holds is on the stack in its memory, as [`Value`]s, so the collector sees it all:
//!
//! ```text
//! this | function | arguments | where to go on, frame before | scope | trap | names of the function | values
//! ```
//!
//! What the host started has one word more below `this`: the number of that call. A function of the host has no scope: see
//! [`SCOPE`]. A `try` puts a trap among the values, which says where an error goes from there. See [`Machine::throw_on`] for
//! how it gets there.
//!
//! The reader has worked out where each name is, so a step finds it by its place. A name that a function inside uses is not
//! in the frame but in a [scope](crate::memory::Shape::Scope), which lives for as long as something reaches it. Only what a
//! file does not have itself is looked for by its name: at the top of the other files, and then among the global names.
//!
//! What a step does that takes long is cut in [tasks](crate::task), and so is what goes on between two steps. So a turn of
//! the machine is always short, and in between the script is its block and nothing else.

use core::cell::Cell;
use core::cmp::Ordering;

use crate::builtin::hint;
use crate::code::{Count, FILE_NAME, IS_CONSTANT, IS_HIDDEN, NAME, NAMES_HEAD, Step, TEXT_HEAD, name_value};
use crate::door::Classes;
use crate::fault::{Fault, Missing, Raised};
use crate::library::Part;
use crate::memory::{End, HEADROOM, Memory, PIECE, Root, Shape, UnitWord, WORD};
use crate::number::{self, Digits};
use crate::object::{FUNCTION_WORDS, Search, Walked};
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
    /// There is nothing to do until the host does something.
    Idle,
}

/// Where the scope is in a frame. For a function of the host that is the number of the call while the script waits for it,
/// [`Value::EMPTY`] when it has its answer, and [`Value::NULL`] when it failed. Then the answer or the [`Fault`] is in the
/// place of `this`.
const SCOPE: usize = 2;
/// Where the innermost trap is, counted from the frame, or 0. For a function of the host that is `true` when the script is
/// parked there, and what it is about when it failed.
const TRAP: usize = 3;
/// Where the names of the function start.
const LOCALS: usize = 4;
/// The words of a trap: where to go, the scope there, and the trap before it. The error takes the place of the first one.
const TRAP_WORDS: usize = 3;

/// The frame was started by the host.
const FROM_HOST: i32 = 1 << 24;
/// It makes an object, which is its `this`.
const IS_NEW: i32 = 1 << 25;
/// It turns an operand into a value without fields. Below `this` is a note: which operand it is, how many ways were tried,
/// and whether a text is wanted. Below that is the call that goes on after it, or `undefined` when a step begins again.
const CONVERTS: i32 = 1 << 26;
/// Nothing is called yet: the next way to do that has to be found for the object on the stack, which is above the note.
const SEEKS: i32 = 1 << 27;
/// It is a part of the library, which runs below the step that needs it. Nobody hears that it is done.
const IS_PART: i32 = 1 << 28;
const FLAGS: i32 = FROM_HOST | IS_NEW | CONVERTS | SEEKS | IS_PART;
/// The first way that was tried, in a note, and that a text is wanted.
const TRIED: i32 = 1 << 16;
const WANTS_TEXT: i32 = 1 << 18;
/// What a step takes by itself, in the measure of [`Memory::add_work`].
pub(crate) const STEP: u32 = 8;
/// More arguments than the word of a frame has room for.
const MOST_ARGUMENTS: usize = 1 << 14;
/// The words that are free when a function of the host is called, so that it can make some small things without asking.
pub(crate) const SMALL: usize = 64;
/// The number of a call that waits for its turn, `this`, the function and its arguments are behind the next such call.
const CALL_HEAD: usize = 4;

/// A function on the stack that is to be called: how many arguments are above it, and the flags of its frame.
#[derive(Clone, Copy)]
struct Call {
    count: usize,
    flags: i32,
}

/// What an object is asked for first, where a value without fields is needed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hint {
    Number,
    Text,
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
}

pub(crate) struct Machine<'m> {
    pub memory: Memory<'m>,
    pc: usize,
    unit: u8,
    /// Where the frame is on the stack, or 0.
    frame: usize,
    /// Whether the frame is one with code, and not a call of the host or none.
    has_code: bool,
    /// What the next step calls, instead of what the code says.
    next: Option<Call>,
    /// The number that the last call has, to the host or from it, and that of the file which starts next, or 0.
    last_id: u32,
    file: u32,
    /// Why the script ends with the next run.
    pub fault: Option<Fault>,
    /// An error that is on its way to whoever catches it, and the frame that it has come to in its search.
    pub thrown: Option<Fault>,
    look: usize,
    pub is_over: bool,
    /// What the last step gave up for.
    pub needs: Option<Part>,

    pub classes: &'m Classes,
    /// Some members of the classes that were met: the key, the class, and the place there. It is empty after a collection,
    /// because then a key can be another one.
    pub met: [(Value, u8, u8); 8],
    /// The last place that was found in a text. It is forgotten in the same way.
    pub mark: Cell<Mark>,
}

/// Where a name was found.
enum Found {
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

/// Nothing has this key.
const NOT_MET: (Value, u8, u8) = (Value::EMPTY, 0, 0);

fn number_of(value: Value) -> usize {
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
        self.last_id = self.last_id % (1 << 29) + 1;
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
    fn replace(&mut self, count: usize, value: Value) {
        self.memory.depth -= count - 1;
        self.set_below(0, value);
    }

    // Frames.

    /// Has a function called for the host as soon as no code of the script runs.
    pub fn call_later(&mut self, function: Value, this: Value, arguments: &[Value]) -> Result<u32, Raised> {
        if arguments.len() >= MOST_ARGUMENTS {
            return Err(self.memory.raise(Fault::TooLarge));
        }
        let block = self.memory.allocate(Shape::Scope, (CALL_HEAD + arguments.len()) * WORD)?;
        let id = self.new_id();
        for (index, &value) in [Value::int(id as i32), this, function].iter().chain(arguments).enumerate() {
            self.memory.set(block, 1 + index, value);
        }
        match self.memory.root(Root::LastCall).as_block() {
            Some(last) => self.memory.set(last, 0, Value::block(block)),
            None => self.memory.set_root(Root::FirstCall, Value::block(block)),
        }
        self.memory.set_root(Root::LastCall, Value::block(block));
        Ok(id)
    }

    /// Has the next step call what waits for longest.
    fn enter(&mut self, call: u16) -> Result<(), Raised> {
        let words = self.memory.words(call) - 1;
        self.memory.need(words + HEADROOM)?;
        let depth = self.memory.depth;
        while let Some(piece) = self.memory.task.piece(words, PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                self.memory.set_stack(depth + index, self.memory.get(call, 1 + index));
            }
        }
        self.memory.depth = depth + words;
        self.next = Some(Call { count: words + 1 - CALL_HEAD, flags: FROM_HOST });
        let next = self.memory.get(call, 0);
        self.memory.set_root(Root::FirstCall, next);
        if next == Value::EMPTY {
            self.memory.set_root(Root::LastCall, next);
        }
        Ok(())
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

    /// Runs a part of the library where the script stands. Whoever reads a file leaves the room for this.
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

    fn stand_on(&mut self, frame: usize) {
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

    /// Whether the frame is a function of the host whose arguments are still there.
    fn is_asked(&self) -> bool {
        self.frame != 0 && !self.has_code && self.scope() != Value::EMPTY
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

    fn this_place(&self, frame: usize) -> usize {
        frame - self.count(frame) - 2
    }

    fn is_host(&self, frame: usize) -> bool {
        matches!(self.function(frame).tag(), Tag::Host(..))
    }

    /// The number of the call, if it is one of the host that has no answer yet.
    fn waits(&self, frame: usize) -> Option<u32> {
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
        self.end_call(id, value, Value::EMPTY)
    }

    /// The same with an error, about what the [subject](Root::Subject) says now.
    pub fn fail(&mut self, id: u32, fault: Fault) -> bool {
        self.end_call(id, Value::int(fault.pack() as i32), Value::NULL)
    }

    fn end_call(&mut self, id: u32, value: Value, state: Value) -> bool {
        let Some(frame) = self.waiting(id) else { return false };
        self.memory.set_stack(self.this_place(frame), value);
        self.memory.set_stack(frame + SCOPE, state);
        self.memory.set_stack(frame + TRAP, self.memory.root(Root::Subject));
        true
    }

    /// Lets functions of the script run while it waits for this call.
    pub fn park(&mut self, id: u32) -> bool {
        let frame = self.waiting(id);
        if let Some(frame) = frame {
            self.memory.set_stack(frame + TRAP, Value::TRUE);
        }
        frame.is_some()
    }

    /// Takes the frame off the stack, with the function and its arguments. What is left is why it was called: the flags.
    fn drop_frame(&mut self) -> i32 {
        let back = number_of(self.memory.stack(self.frame));
        let before = self.before(self.frame);
        self.memory.depth = self.this_place(self.frame);
        self.stand_on(before);
        self.go(Spot { unit: (back >> 16) as u8, at: back as u16 });
        back as i32 & FLAGS
    }

    /// Leaves the frame, with a value for who called it.
    fn leave(&mut self, value: Value) -> Option<Stop> {
        let this = self.this();
        let flags = self.drop_frame();
        self.hand(if flags & IS_NEW != 0 && self.is_plain(value) { this } else { value }, flags)
    }

    /// Hands a value to who made a call that is off the stack.
    fn hand(&mut self, value: Value, flags: i32) -> Option<Stop> {
        if flags & FROM_HOST != 0 {
            return Some(self.give(value));
        }
        if flags & IS_PART != 0 {
            self.next = Call::from_value(self.memory.pop());
            return None;
        }
        if flags & CONVERTS == 0 {
            self.memory.push(value);
            return None;
        }
        let note = self.below(0).as_int().unwrap_or(0);
        let operand = (note & (TRIED - 1)) as usize;
        if self.is_plain(value) {
            self.memory.pop();
            self.next = Call::from_value(self.memory.pop());
            self.set_below(operand, value);
        } else {
            self.set_below(0, Value::int(note + TRIED));
            self.memory.push(self.below(operand + 2));
            self.next = Some(Call { count: 0, flags: SEEKS });
        }
        None
    }

    /// The step that each open call stands at, from the innermost one.
    pub fn place(&self, mut index: usize) -> Option<Spot> {
        let mut spot = Spot { unit: self.unit, at: self.pc as u16 };
        let mut frame = self.frame;
        while frame != 0 {
            if !self.is_host(frame) {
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
    fn call(&mut self, Call { count, flags }: Call) -> Result<Option<Stop>, Raised> {
        match self.below(count).tag() {
            Tag::Block(block) if self.memory.shape(block) == Shape::Function => {
                let [code, scope, this] = [0, 1, 2].map(|index| self.memory.get(block, index));
                if this != Value::EMPTY {
                    self.set_below(count + 1, this);
                }
                self.call_function(code.as_spot().unwrap_or(Spot { unit: 0, at: 0 }), scope, count, flags)?
            }
            // One of the library, which is nothing but its code.
            Tag::Function(spot) => self.call_function(spot, Value::UNDEFINED, count, flags)?,
            Tag::Host(class, item) => {
                self.memory.need_places()?;
                self.memory.need(SMALL + HEADROOM)?;
                let id = self.new_id();
                self.push_frame(count, flags, Value::int(id as i32));
                // What an error of the host is about, it says itself.
                self.memory.set_root(Root::Subject, Value::UNDEFINED);
                return Ok(Some(Stop::Call(id, class, item)));
            }
            // What it calls is a step of its own, because that can be `apply` again, without an end.
            Tag::Native(Word::Apply) => self.next = Some(Call { count: self.spread(count)?, flags }),
            Tag::Native(word) => {
                for (index, operand) in (0..count).rev().enumerate().take(2) {
                    if let Some(hint) = hint(word, index)
                        && self.converts(operand, hint, Some(Call { count, flags }))
                    {
                        return Ok(None);
                    }
                }
                let value = self.call_native(word, count)?;
                self.memory.depth -= count + 2;
                return Ok(self.hand(value, flags));
            }
            _ => return Err(self.unknown(self.memory.root(Root::Subject), Fault::NotCallable)),
        }
        Ok(None)
    }

    fn call_function(&mut self, spot: Spot, scope: Value, count: usize, flags: i32) -> Result<(), Raised> {
        let body = self.memory.unit_start(spot.unit) + spot.at as usize;
        let wanted = self.memory.at(body + 1..body + 2).first().copied().unwrap_or(0) as usize;
        self.memory.need(wanted + HEADROOM)?;
        for _ in count..wanted {
            self.memory.push(Value::EMPTY);
        }
        self.push_frame(count.max(wanted), flags, scope);
        self.go(spot);
        Ok(())
    }

    /// Makes a function whose code is there.
    fn new_function(&mut self, at: u16, this: Value) -> Result<(), Raised> {
        let block = self.memory.allocate(Shape::Function, FUNCTION_WORDS * WORD)?;
        self.memory.set(block, 0, Value::function(Spot { unit: self.unit, at }));
        self.memory.set(block, 1, if self.is_part() { Value::UNDEFINED } else { self.scope() });
        self.memory.set(block, 2, this);
        self.memory.push(Value::block(block));
        Ok(())
    }

    /// `new f(...)`: puts a new object below the function, as its `this`, and has it called.
    fn construct(&mut self, count: usize) -> Result<(), Raised> {
        let function = self.below(count);
        let (this, flags) = match function.tag() {
            Tag::Block(block) if self.memory.shape(block) == Shape::Function && !self.is_arrow(block) => {
                let parent = self.get(function, Value::known(Word::Prototype))?;
                let parent = if self.kind(parent) == Kind::Object { parent } else { Value::NULL };
                (self.new_object(parent)?, IS_NEW)
            }
            // These make a new object in any case.
            Tag::Native(Word::Object | Word::Array | Word::ArrayBuffer) => (Value::UNDEFINED, 0),
            Tag::Native(word) if word.is_error() || word.view().is_some() => (Value::UNDEFINED, 0),
            Tag::Native(Word::ToNumber | Word::ToText | Word::ToBoolean) => {
                self.memory.set_root(Root::Subject, function);
                return Err(self.memory.raise(Fault::Unsupported(Missing::NotYet)));
            }
            _ => {
                self.memory.set_root(Root::Subject, Value::UNDEFINED);
                return Err(self.memory.raise(Fault::NotConstructor));
            }
        };
        self.memory.add_work(count / 4);
        self.memory.push(this);
        for index in 0..=count {
            self.set_below(index, self.below(index + 1));
        }
        self.set_below(count + 1, this);
        self.next = Some(Call { count, flags });
        Ok(())
    }

    /// `value instanceof class`
    fn is_made_by(&mut self, value: Value, class: Value) -> Result<bool, Raised> {
        match class.tag() {
            Tag::Block(block) if self.memory.shape(block) == Shape::Function && !self.is_arrow(block) => {
                let prototype = self.get(class, Value::known(Word::Prototype))?;
                Ok(prototype.as_block().is_some() && self.climb(value, prototype)? == prototype && value != prototype)
            }
            Tag::Native(word) if word.is_error() => {
                let above = self.climb(value, Value::prototype(word))?;
                // Every kind of error is an `Error`, and so is the prototype of each.
                let is_one = |kind| kind == word || word == Word::Error;
                let is_itself = matches!(value.tag(), Tag::Prototype(kind) if kind == word);
                Ok(matches!(above.tag(), Tag::Prototype(kind) if is_one(kind)) && !is_itself)
            }
            Tag::Native(Word::Object) => Ok(!self.is_plain(value)),
            Tag::Native(Word::Array) => Ok(self.kind(value) == Kind::Array),
            Tag::Native(Word::ArrayBuffer) => Ok(self.kind(value) == Kind::Buffer),
            Tag::Native(word) if word.view().is_some() => Ok(self.is_view(value, word)),
            _ => Err(self.memory.raise(Fault::NotCallable)),
        }
    }

    /// Has an operand that is an object of any kind turned into a plain value, by a function that can be one of the script.
    /// After that this call goes on, or the step begins again if there is none. It says whether the operand is one.
    fn converts(&mut self, operand: usize, hint: Hint, again: Option<Call>) -> bool {
        let object = self.below(operand);
        if self.is_plain(object) {
            return false;
        }
        self.memory.push(Call::to_value(again));
        self.memory.push(Value::int(operand as i32 | if hint == Hint::Text { WANTS_TEXT } else { 0 }));
        self.memory.push(object);
        self.next = Some(Call { count: 0, flags: SEEKS });
        true
    }

    /// The same for the first one of so many operands, for a step that begins again.
    fn converts_some(&mut self, operands: usize, hint: Hint) -> bool {
        self.memory.add_work(operands / 4);
        (0..operands).rev().any(|operand| self.converts(operand, hint, None))
    }

    /// Finds what turns the object on the stack into a plain value: `valueOf` and `toString`, the one that is wanted first.
    fn seek(&mut self) -> Result<Option<Stop>, Raised> {
        let (note, object) = (self.below(1).as_int().unwrap_or(0), self.below(0));
        let name = match ((note / TRIED) & 3, note & WANTS_TEXT != 0) {
            (0, false) | (1, true) => Word::ValueOf,
            (0, true) | (1, false) => Word::ToString,
            _ => return Err(self.memory.raise(Fault::NotPlain)),
        };
        let method = match self.kind(object) {
            Kind::Object | Kind::Array | Kind::Function => self.get(object, Value::known(name))?,
            _ => Value::UNDEFINED,
        };
        let flags = if self.type_word(method) == Word::Function {
            self.memory.push(method);
            CONVERTS
        } else if name == Word::ToString && method == Value::UNDEFINED {
            let text = self.text_from(object)?;
            self.memory.pop();
            return Ok(self.hand(text, CONVERTS));
        } else {
            self.set_below(1, Value::int(note + TRIED));
            SEEKS
        };
        self.next = Some(Call { count: 0, flags });
        Ok(None)
    }

    /// `f.apply(object, list)`: puts `object`, `f` and the elements of the list in the place of the call.
    fn spread(&mut self, count: usize) -> Result<usize, Raised> {
        let base = self.memory.depth - count - 2;
        let given = |index| if index < count { self.memory.stack(base + 2 + index) } else { Value::UNDEFINED };
        // The elements are written over both.
        let (this, list) = (self.memory.task.keep(given(0)), self.memory.task.keep(given(1)));
        let length = self.array_length(list).unwrap_or(0);
        if length >= MOST_ARGUMENTS {
            return Err(self.memory.raise(Fault::TooLarge));
        }
        self.memory.need(length + HEADROOM)?;
        while let Some(piece) = self.memory.task.piece(length, PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                let element = self.element_at(list.as_block().unwrap_or_default(), index);
                self.memory.set_stack(base + 2 + index, element);
            }
        }
        self.memory.set_stack(base + 1, self.memory.stack(base));
        self.memory.set_stack(base, this);
        self.memory.depth = base + 2 + length;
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

    fn find(&self, name: Value) -> Result<Option<Found>, Raised> {
        let names = self.memory.unit_word(self.unit, UnitWord::Names).as_block();
        if let Some(own) = names.filter(|&names| self.memory.shape(names) == Shape::Object)
            && let Ok(place) = self.find_field(own, name)?
        {
            return Ok(Some(Found::Field(own, place)));
        }
        if let Some(top) = self.find_top(name, None)? {
            return Ok(Some(Found::Top(top)));
        }
        let global = self.memory.root(Root::Global).as_block().unwrap_or_default();
        Ok(self.find_field(global, name)?.ok().map(|place| Found::Field(global, place)))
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

    /// The value of a name that the file does not have itself, if there is one.
    fn look_up(&mut self, name: Value) -> Result<Option<Value>, Raised> {
        match self.find(name)? {
            Some(Found::Top(top)) => self.checked(self.top_value(top.unit, top.index), name).map(Some),
            Some(Found::Field(object, place)) => Ok(Some(self.memory.get(object, place))),
            None => self.global(name),
        }
    }

    /// What the engine and the host have under a name.
    pub fn global(&mut self, name: Value) -> Result<Option<Value>, Raised> {
        match name.tag() {
            Tag::Known(Word::Global) => Ok(Some(self.memory.root(Root::Global))),
            Tag::Known(Word::NaN) => self.new_number(f64::NAN).map(Some),
            Tag::Known(Word::Infinity) => self.new_number(f64::INFINITY).map(Some),
            Tag::Known(word) if word.is_global() => Ok(Some(Value::native(word))),
            _ => self.host_member(0, name),
        }
    }

    /// Gives the value on the stack to a name.
    fn store(&mut self, name: Value) -> Result<(), Raised> {
        let value = self.below(0);
        match self.find(name)? {
            Some(Found::Top(top)) => self.write_top(top, value),
            Some(Found::Field(object, place)) => {
                self.memory.set(object, place, value);
                Ok(())
            }
            None if self.global(name)?.is_none() => Err(self.unknown(name, Fault::NotDefined)),
            // From here on it is one of the script, and hides what the engine or the host has.
            None => self.set_field(self.memory.root(Root::Global).as_block().unwrap_or_default(), name, value),
        }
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

    /// Goes on with an error, in turns:
    ///
    /// 1. It looks for a trap from frame to frame, and changes nothing. If there is none, the script ends with every frame
    ///    still there.
    /// 2. What went wrong in the machine becomes an object. What is no error gets a trace beside it, because a `finally`
    ///    throws it again.
    /// 3. The frames above the trap end, one after the other, and the host hears of its calls among them.
    /// 4. The script goes on at the trap.
    fn throw_on(&mut self, fault: Fault) -> Result<Option<Stop>, Raised> {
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
        let value = self.memory.root(Root::Thrown);
        if self.memory.root(Root::Trace) == Value::UNDEFINED && self.trace_of(value).is_none() {
            let trace = self.new_trace(None, Value::UNDEFINED)?;
            self.memory.set_root(Root::Trace, trace);
            return Ok(None);
        }

        if self.file != 0 {
            self.memory.set_root(Root::File, Value::UNDEFINED);
            self.memory.forget_wrong();
            return Ok(Some(Stop::Left(core::mem::take(&mut self.file))));
        }
        if let Some(Call { count, flags }) = self.next.take() {
            // It did not get a frame yet. What is looked for has only its object there.
            return Ok(self.left_call(flags, if flags & SEEKS != 0 { 1 } else { count + 2 }));
        }
        if self.frame != self.look {
            if let Some(id) = self.waits(self.frame) {
                self.memory.set_stack(self.frame + SCOPE, Value::EMPTY);
                return Ok(Some(Stop::Left(id)));
            }
            let flags = self.drop_frame();
            return Ok(self.left_call(flags, 0));
        }

        let trap = self.frame + self.trap(self.frame);
        let [place, scope, before] = [0, 1, 2].map(|index| self.memory.stack(trap + index));
        self.memory.depth = trap;
        self.set_scope(scope);
        self.memory.set_stack(self.frame + TRAP, before);
        self.memory.push(value);
        self.pc = number_of(place);
        self.thrown = None;
        for root in [Root::Thrown, Root::Subject] {
            self.memory.set_root(root, Value::UNDEFINED);
        }
        if Step::from_byte(self.memory.code_byte(self.pc)) != Step::Aside {
            self.memory.set_root(Root::Trace, Value::UNDEFINED);
        }
        Ok(None)
    }

    /// The call of the host that ends with one that has these flags and so many words on the stack: that one itself, or the
    /// one that waits for it to turn an argument into a plain value.
    fn left_call(&self, flags: i32, words: usize) -> Option<Stop> {
        let (flags, words) = match Call::from_value(self.below(words + 1)) {
            Some(call) if flags & (CONVERTS | SEEKS) != 0 => (call.flags, words + 2 + call.count + 2),
            _ => (flags, words),
        };
        (flags & FROM_HOST != 0).then(|| Stop::Left(number_of(self.below(words)) as u32))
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
                if self.collect()? {
                    return Ok(Stop::Paused);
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

    /// Goes on with the collection. It says whether that was one for the host, and is over: then the host does what it
    /// wanted the room for before the script takes it.
    fn collect(&mut self) -> Result<bool, Fault> {
        self.memory.collect_some();
        if !self.memory.collection.is_over() {
            return Ok(false);
        }
        self.met = [NOT_MET; 8];
        self.mark.set(Mark::NONE);
        if self.memory.collection.is_asked || self.memory.has_room() {
            Ok(self.memory.collection.is_asked)
        } else {
            self.forget_error();
            Err(Fault::Memory)
        }
    }

    /// No code runs: goes on with what the host did.
    fn go_on(&mut self) -> Result<Option<Stop>, Raised> {
        if self.file != 0
            && let Some(file) = self.memory.root(Root::File).as_spot()
        {
            self.enter_file(file.unit)?;
            return Ok(None);
        }
        if self.frame != 0 {
            let detail = self.memory.stack(self.frame + TRAP);
            match self.scope() {
                Value::EMPTY => return Ok(self.leave(self.this())),
                Value::NULL => {
                    self.memory.set_root(Root::Subject, detail);
                    let fault = self.this().as_int().and_then(|bits| Fault::unpack(bits as u32));
                    return Err(self.memory.raise(fault.unwrap_or(Fault::Busy)));
                }
                _ if detail != Value::TRUE => return Ok(Some(Stop::Idle)),
                _ => {}
            }
        }
        match self.memory.root(Root::FirstCall).as_block() {
            Some(call) => self.enter(call).map(|()| None),
            None => Ok(Some(Stop::Idle)),
        }
    }

    /// Does one step, or as much of it as a turn has time for. As long as it can still give up, it takes nothing off the
    /// stack, and changes nothing that decides about its [tasks](crate::task).
    fn step(&mut self) -> Result<Option<Stop>, Raised> {
        self.memory.is_clean = false;
        self.memory.need(HEADROOM)?;
        if let Some(call) = self.next.take() {
            if call.flags & SEEKS != 0 {
                return self.seek();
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
                return Ok(self.leave(result));
            }
            Step::Text | Step::WideText | Step::RawText => self.pc += self.memory.code_half(at + 2) as usize,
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
                let this = self.this();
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
                self.memory.push(value);
            }
            Step::SetGlobal => self.store(name)?,
            Step::TypeofGlobal => {
                let value = self.look_up(name)?.unwrap_or(Value::UNDEFINED);
                self.memory.push(Value::known(self.type_word(value)));
            }
            Step::Declare => {
                let names = self.memory.unit_word(self.unit, UnitWord::Names).as_block().unwrap_or_default();
                if self.find_field(names, name)?.is_err() {
                    self.set_field(names, name, Value::UNDEFINED)?;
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
            Step::In if self.is_plain(self.below(0)) => return Err(self.no_object(self.below(0))),
            // What has no members is told before its key is asked for a text.
            Step::Index | Step::IndexKeep | Step::MethodIndex | Step::Delete
                if self.below(1).is_nothing() && !self.is_plain(self.below(0)) =>
            {
                return Err(self.unknown(Value::UNDEFINED, Fault::NoMember));
            }
            // The key is a text or a number, whatever becomes of the rest.
            Step::Index | Step::IndexKeep | Step::MethodIndex | Step::Delete if self.converts(0, Hint::Text, None) => {
                self.pc = at - 1;
            }
            Step::SetIndex | Step::FieldIndex | Step::In if self.converts(1, Hint::Text, None) => self.pc = at - 1,
            Step::SetIndex if self.kind(self.below(2)) == Kind::View && self.converts(0, Hint::Number, None) => {
                self.pc = at - 1;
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
            Step::FieldIndex => {
                let key = self.key(self.below(1))?;
                self.set(self.below(2), key, self.below(0))?;
                self.memory.depth -= 2;
            }
            Step::Index | Step::IndexKeep | Step::MethodIndex => {
                let key = self.key(self.below(0))?;
                let value = self.get(self.below(1), key)?;
                match step {
                    Step::Index => self.replace(2, value),
                    Step::IndexKeep => {
                        self.set_below(0, key);
                        self.memory.push(value);
                    }
                    _ => {
                        self.set_below(0, value);
                        self.expect_call(value, key);
                    }
                }
            }
            Step::SetIndex => {
                let key = self.key(self.below(1))?;
                let value = self.below(0);
                self.set(self.below(2), key, value)?;
                self.replace(3, value);
            }
            Step::Count | Step::Plus | Step::Negate | Step::BitNot if self.converts(0, Hint::Number, None) => {
                self.pc = at - 1;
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
                if self.converts_some(2, Hint::Number) {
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
                    self.converts_some(2, Hint::Number);
                    self.pc = at - 1;
                } else {
                    let is_same = self.is_nearly_same(left, right)?;
                    self.replace(2, Value::bool(is_same == (step == Step::LooseEqual)));
                }
            }
            Step::InstanceOf => {
                let value = Value::bool(self.is_made_by(self.below(1), self.below(0))?);
                self.replace(2, value);
            }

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
            Step::New => self.construct(byte as usize)?,
            Step::Return => {
                let value = self.below(0);
                return Ok(self.leave(value));
            }
            Step::Function | Step::Arrow => {
                let this = if step == Step::Arrow { self.this() } else { Value::EMPTY };
                self.new_function(self.pc as u16, this)?;
                self.pc = half as usize;
            }
            Step::Closure if self.is_part() => {
                self.memory.push(Value::function(Spot { unit: self.unit, at: half }));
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

            // The cursor, and how many keys there are now: a loop that adds some does not come to them.
            Step::Walk => {
                let walk = self.memory.allocate(Shape::Scope, 3 * WORD)?;
                let Walked { elements, fields } = self.walked(self.below(0));
                for (index, count) in [0, elements, fields].into_iter().enumerate() {
                    self.memory.set(walk, index, Value::int(count as i32));
                }
                self.memory.push(Value::block(walk));
            }
            Step::NextKey => {
                let walk = self.below(0).as_block().unwrap_or_default();
                let [elements, fields] = [1, 2].map(|index| number_of(self.memory.get(walk, index)));
                let next = self.next_key(self.below(1), self.memory.get(walk, 0), Walked { elements, fields })?;
                match next {
                    Some((key, _, cursor)) => {
                        let key = self.key_text(key)?;
                        self.memory.set(walk, 0, cursor);
                        self.memory.push(key);
                    }
                    None => self.pc = half as usize,
                }
            }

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
            // The reader writes them already.
            _ => return Err(self.memory.raise(Fault::Unsupported(Missing::NotYet))),
        }
        Ok(None)
    }

    fn throw(&mut self, value: Value) -> Raised {
        self.memory.set_root(Root::Thrown, value);
        self.memory.raise(Fault::Thrown)
    }

    /// Something that is no object stands where one has to be.
    fn no_object(&mut self, value: Value) -> Raised {
        let name = if let Tag::Constant(word) = value.tag() { Value::known(word) } else { Value::UNDEFINED };
        self.memory.set_root(Root::Subject, name);
        self.memory.raise(Fault::NoObject)
    }

    /// A member is about to be called. When that cannot be, the script ends there, and its name is what the error is about.
    fn expect_call(&mut self, member: Value, name: Value) {
        if !matches!(self.kind(member), Kind::Function | Kind::Foreign) {
            self.memory.set_root(Root::Subject, name);
        }
    }

    // Values.

    /// Whether a value is no object of any kind.
    pub fn is_plain(&self, value: Value) -> bool {
        matches!(self.kind(value), Kind::Undefined | Kind::Null | Kind::Boolean | Kind::Number | Kind::Text)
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

    fn power(&mut self, base: f64, power: f64) -> Result<f64, Raised> {
        let whole = number::whole(power);
        if power.is_nan() || power.abs() == f64::INFINITY && base.abs() == 1.0 {
            return Ok(f64::NAN);
        }
        if power.abs() < 1e18 && whole as f64 != power {
            self.memory.set_root(Root::Subject, Value::UNDEFINED);
            return Err(self.memory.raise(Fault::Unsupported(Missing::NotYet)));
        }
        self.memory.add_work(Digits::WORK);
        // A number as large as this is even.
        let base = if power.abs() >= 9_007_199_254_740_992.0 { base.abs() } else { base };
        let times = |mut base: f64| {
            let (mut left, mut all) = (whole.unsigned_abs(), 1.0);
            while left > 0 {
                if left & 1 == 1 {
                    all *= base;
                }
                base *= base;
                left >>= 1;
            }
            all
        };
        let all = times(base);
        Ok(match power < 0.0 {
            false => all,
            // The result can still be a number, though a very small one.
            true if all.abs() == f64::INFINITY => times(1.0 / base),
            true => 1.0 / all,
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
        if self.kind(left) == self.kind(right) || !self.is_plain(left) {
            return self.is_same(left, right);
        }
        Ok(self.to_number(left)? == self.to_number(right)?)
    }
}
