// SPDX-License-Identifier: GPL-3.0-only

//! Functions that stand still on their way: generators, and those that are `async`.
//!
//! Such a function is a *body*. While it stands still, its words of the stack are in a [`Shape::Frame`], and the body has
//! that. When it goes on they are on the stack again, wherever that ends now, and the body is below them. So one that
//! nobody goes on with is thrown away like anything else, also in the middle of a `try`.
//!
//! ```text
//! generator   next()  -->  frame on the stack  --yield-->  { value, done }  to who called next()
//! async       the library calls $resume, and has to wait for what that gives, up to where the body is over
//! ```
//!
//! What a promise is, and in which order things go on, is in the [library](crate::library). The body of a generator is
//! what the script has. That of an `async` function no script ever sees.
//!
//! The `return` of a generator that is asked for from outside goes through each `finally` like an error, but past each
//! `catch`. It is a box with the value, which has a detail.

use crate::code::Function;
use crate::fault::{Fault, Raised};
use crate::iteration::Help;
use crate::machine::{Call, DROPS, IS_BODY, Machine, RELAYS, Stop, number_of};
use crate::memory::{HEADROOM, OBJECT_HEAD, PIECE, Root, Shape, WORD};
use crate::object::{BODY_KIND, Found};
use crate::value::{Kind, Spot, Value};
use crate::word::Word;

/// What a body is, as its detail says: where it stands, and two bits.
pub(crate) struct Body;

impl Body {
    pub const OVER: u8 = 0;
    /// Before its first step.
    const START: u8 = 1;
    pub const AWAITS: u8 = 2;
    const YIELDS: u8 = 3;
    /// At the `yield*` of an `async` generator, which the library does.
    const DELEGATES: u8 = 4;
    /// At any other `yield*`.
    const RELAYS: u8 = 5;
    /// It waits for an iterator that an error or a `return` closes. That is on the stack, with its trace.
    pub const QUITS: u8 = 6;
    const STATE: u8 = 0xf;

    const IS: u8 = 0x80;
    /// What it gives is in an object with `done`.
    pub const WRAPS: u8 = 0x40;

    // What a body is asked. The library has the same numbers.
    pub const NEXT: i32 = 0;
    pub const THROW: i32 = 1;
    pub const RETURN: i32 = 2;
    /// The inner iterator of a `yield*` was asked, and is not asked again.
    const READY: i32 = 3;
    /// It is still to be opened.
    const OPEN: i32 = 4;
}

/// The detail of the box around what a `return` from outside gives.
const RETURNED: u8 = 1;

impl Machine<'_> {
    /// The value of a `return` from outside, if this is one.
    pub fn returned(&self, thrown: Value) -> Option<Value> {
        let boxed = self.block_of(thrown, Shape::Boxed)?;
        (self.memory.detail(boxed) == RETURNED).then(|| self.memory.get(boxed, 0))
    }

    fn new_returned(&mut self, value: Value) -> Result<Value, Raised> {
        let boxed = self.new_boxed(value)?;
        self.memory.set_detail(boxed.as_block().unwrap_or_default(), RETURNED);
        Ok(boxed)
    }

    /// `{ value, done }`
    pub fn new_result(&mut self, value: Value, is_done: bool) -> Result<Value, Raised> {
        let object = self.new_object(Value::prototype(Word::Object))?;
        let fields = [Value::known(Word::Value), value, Value::known(Word::Done), Value::bool(is_done)];
        for (index, value) in fields.into_iter().enumerate() {
            self.memory.set(object.as_block().unwrap_or_default(), OBJECT_HEAD + index, value);
        }
        Ok(object)
    }

    /// Says where a body stands, and what it has now: its frame, `true` while it runs, or `null` when it is over.
    pub fn set_body(&mut self, body: u16, state: u8, frame: Value) {
        self.memory.set(body, 0, frame);
        self.memory.set_detail(body, self.memory.detail(body) & !Body::STATE | state);
    }

    fn new_body(&mut self, wraps: bool) -> Result<Value, Raised> {
        let body = self.new_boxed(Value::NULL)?;
        let detail = Body::IS | if wraps { Body::WRAPS } else { 0 };
        self.memory.set_detail(body.as_block().unwrap_or_default(), detail);
        Ok(body)
    }

    /// Where a body stands that the library runs, and `undefined` for anything else.
    pub fn body_state(&self, body: Value) -> Value {
        let detail = self.block_of(body, Shape::Boxed).map_or(0, |body| self.memory.detail(body));
        if detail & (Body::IS | Body::WRAPS) == Body::IS {
            Value::int((detail & Body::STATE) as i32)
        } else {
            Value::UNDEFINED
        }
    }

    /// Takes the function that runs off the stack, but for so many words on the top, and puts it in its body or in a new
    /// one. It gives the flags of its call.
    fn put_aside(&mut self, state: u8, taken: usize, body: Option<Value>) -> Result<i32, Raised> {
        let start = self.this_place(self.frame);
        let words = self.memory.depth - taken - start;
        let frame = self.memory.allocate(Shape::Frame, (1 + words) * WORD)?;
        while let Some(piece) = self.memory.task.piece(words, PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                self.memory.set(frame, 1 + index, self.memory.stack(start + index));
            }
        }
        let at = self.frame - start;
        let head = [self.pc as i32 | (self.unit as i32) << 16, (self.count(self.frame) as i32) << 16];
        self.memory.set(frame, 0, Value::int(at as i32));
        for (index, word) in head.into_iter().enumerate() {
            self.memory.set(frame, 1 + at + index, Value::int(word));
        }
        let body = body.and_then(Value::as_block).or(self.body());
        let flags = self.drop_frame();
        if let Some(body) = body {
            self.set_body(body, state, Value::block(frame));
        }
        Ok(flags)
    }

    /// [`Step::Start`](crate::code::Step::Start): the call gives the generator, or has the library run the function.
    pub fn start_body(&mut self) -> Result<Option<Stop>, Raised> {
        let function = self.function(self.frame);
        let kind = self.code_part(function, BODY_KIND);
        if kind & Function::GENERATOR == 0 {
            let launch = self.help(Help::Launch)?;
            let body = self.new_body(false)?;
            let flags = self.put_aside(Body::START, 0, Some(body))?;
            self.call_with(launch, &[body], flags);
            return Ok(None);
        }
        let key = Value::known(Word::Prototype);
        if let Found::Member(_) = self.find_own(function, key)? {
            // It is made when somebody first asks, which takes a step of its own.
            self.get(function, key)?;
            self.memory.task.start_over()?;
        }
        let mut parent = self.get(function, key)?;
        if self.is_plain(parent) || self.getter(parent).is_some() {
            parent = self.generator_kind(function);
        }
        let body = self.new_body(kind & Function::ASYNC == 0)?;
        self.adopt(body, parent)?;
        let flags = self.put_aside(Body::START, 0, Some(body))?;
        self.hand(body, flags)
    }

    pub fn yield_value(&mut self) -> Result<Option<Stop>, Raised> {
        let mut value = self.below(0);
        if self.body().is_some_and(|body| self.memory.detail(body) & Body::WRAPS != 0) {
            value = self.new_result(value, false)?;
        }
        let flags = self.put_aside(Body::YIELDS, 1, None)?;
        self.hand(value, flags)
    }

    /// The step at `start` hands on what its generator is asked. Above the inner iterator are the value and what is done
    /// with it, and then nothing, but not when the step comes first.
    pub fn yield_all(&mut self, start: usize) -> Result<Option<Stop>, Raised> {
        let end = core::mem::replace(&mut self.pc, start);
        if self.below(0) != Value::EMPTY {
            if self.code_part(self.function(self.frame), BODY_KIND) & Function::ASYNC != 0 {
                self.pc = end;
                let value = self.below(0);
                let flags = self.put_aside(Body::DELEGATES, 1, None)?;
                return self.hand(value, flags);
            }
            self.memory.push(Value::UNDEFINED);
            self.memory.push(Value::int(Body::OPEN));
            self.call_help(Help::Forward, 3, RELAYS)?;
            return Ok(None);
        }
        let (record, mode) = (self.below(3), self.below(1));
        if mode != Value::int(Body::READY) {
            self.memory.pop();
            self.call_help(Help::Forward, 3, RELAYS)?;
            return Ok(None);
        }
        let [given, value, returns] = [2, 3, 4].map(|index| self.element(record, index));
        if given != Value::native(Word::End) {
            // It goes to who asked as it is.
            let flags = self.put_aside(Body::RELAYS, 3, None)?;
            return self.hand(given, flags);
        }
        if returns == Value::TRUE {
            let returned = self.new_returned(value)?;
            self.throw_now(returned, Value::UNDEFINED);
        } else {
            self.replace(4, value);
            self.pc = end;
        }
        Ok(None)
    }

    pub fn relayed(&mut self, record: Value) {
        for value in [record, Value::UNDEFINED, Value::int(Body::READY), Value::EMPTY] {
            self.memory.push(value);
        }
    }

    /// Stands still up to where the library knows what comes of the value on the stack.
    pub fn wait(&mut self, state: u8) -> Result<Option<Stop>, Raised> {
        let value = self.below(0);
        if self.body().is_some() {
            let flags = self.put_aside(state, 1, None)?;
            return self.hand(value, flags);
        }
        // This is the top of a file, which only becomes a body when it has to wait.
        let top = self.help(Help::Top)?;
        let body = self.new_body(false)?;
        self.put_aside(state, 1, Some(body))?;
        let id = self.memory.pop();
        // A script that waits for this file cannot keep it from going on.
        if let Some(call) = self.waits(self.frame) {
            self.park(call);
        }
        self.call_with(top, &[body, value, id], DROPS);
        Ok(None)
    }

    /// `next`, `throw` and `return` of a generator, and `$resume(body, value, mode)`: the body goes on, and what it gives is
    /// what this call comes to.
    pub fn resume(&mut self, word: Word, Call { count, flags }: Call) -> Result<Option<Stop>, Raised> {
        const MOST: usize = 3;
        if count > MOST {
            self.memory.depth -= count - MOST;
            self.next = Some(Call { count: MOST, flags });
            return Ok(None);
        }
        let first = self.memory.depth - count - 2;
        let is_raw = word == Word::Resume;
        let body = if is_raw { self.passed(count, 0) } else { self.memory.stack(first) };
        let value = self.passed(count, is_raw as usize);
        let mode = match word {
            Word::Next => Body::NEXT,
            Word::Throw => Body::THROW,
            Word::Return => Body::RETURN,
            _ => self.passed(count, 2).as_int().unwrap_or(Body::NEXT),
        };
        let kind = Body::IS | if is_raw { 0 } else { Body::WRAPS };
        let block = self.block_of(body, Shape::Boxed);
        let Some(block) = block.filter(|block| self.memory.detail(*block) & (Body::IS | Body::WRAPS) == kind) else {
            return Err(self.memory.raise(Fault::WrongThis { wanted: Kind::Object, given: self.kind(body) }));
        };
        let state = self.memory.detail(block) & Body::STATE;
        let frame = self.memory.get(block, 0);
        if frame == Value::TRUE {
            return Err(self.memory.raise(Fault::Running));
        }
        // One that did nothing yet has no `finally` either.
        let is_new = state == Body::START && mode != Body::NEXT;
        let Some(frame) = frame.as_block().filter(|_| !is_new) else {
            let mut given = if mode == Body::RETURN { value } else { Value::UNDEFINED };
            if mode != Body::THROW && !is_raw {
                given = self.new_result(given, true)?;
            }
            self.set_body(block, Body::OVER, Value::NULL);
            if mode == Body::THROW {
                self.memory.set_root(Root::Trace, Value::UNDEFINED);
                return Err(self.throw(value));
            }
            self.memory.depth = first;
            return self.hand(given, flags);
        };
        let returned = if mode == Body::RETURN { self.new_returned(value)? } else { Value::UNDEFINED };

        // The words that the call has go last, because a step that begins again reads them.
        let (start, words) = (first + 1, self.memory.words(frame) - 1);
        let kept = words.min(self.memory.depth - start);
        self.memory.need(words + HEADROOM)?;
        while let Some(piece) = self.memory.task.piece(words - kept, PIECE)? {
            self.memory.add_work(piece.len());
            for index in piece {
                self.memory.set_stack(start + kept + index, self.memory.get(frame, 1 + kept + index));
            }
        }
        self.memory.set_stack(first, body);
        for index in 0..kept {
            self.memory.set_stack(start + index, self.memory.get(frame, 1 + index));
        }
        let at = start + number_of(self.memory.get(frame, 0));
        let [spot, arguments] = [0, 1].map(|index| number_of(self.memory.stack(at + index)));
        let down = if self.frame == 0 { 0 } else { at - self.frame };
        let back = self.pc as i32 | (self.unit as i32) << 16 | flags | IS_BODY;
        self.memory.set_stack(at, Value::int(back));
        self.memory.set_stack(at + 1, Value::int((down | arguments) as i32));
        self.memory.depth = start + words;
        self.stand_on(at);
        self.go(Spot { unit: (spot >> 16) as u8, at: spot as u16 });
        self.memory.set(block, 0, Value::TRUE);

        match (state, mode) {
            (Body::START, _) => {}
            (Body::RELAYS, _) => {
                for value in [value, Value::int(mode), Value::EMPTY] {
                    self.memory.push(value);
                }
            }
            (Body::QUITS, _) => self.quit(value, mode),
            (_, Body::THROW) => self.throw_now(value, Value::UNDEFINED),
            (_, Body::RETURN) => self.throw_now(returned, Value::UNDEFINED),
            _ => self.memory.push(value),
        }
        Ok(None)
    }

    /// The iterator is closed. What came of that counts less than an error from before, and more than a `return`.
    fn quit(&mut self, given: Value, mode: i32) {
        let is_error = self.returned(self.below(1)).is_none();
        if is_error || mode != Body::THROW && !self.is_plain(given) {
            self.rethrow();
        } else if mode == Body::THROW {
            self.throw_now(given, Value::UNDEFINED);
        } else {
            let Raised = self.no_object(given);
            self.start_throw(Fault::NoObject);
        }
    }
}
