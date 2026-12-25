// SPDX-License-Identifier: GPL-3.0-only

//! Errors as a script sees them: an object with a message, and where it was made.
//!
//! What goes wrong in the machine is a [`Fault`], which takes no memory. It becomes such an object when a `catch` or a
//! `finally` gets it, and the object knows which fault it was. So the script can end with that fault after all.
//!
//! The prototypes of the kinds of errors are no objects in the memory: [`Tag::Prototype`]. What an object finds there is
//! here.

use core::ops::Range;

use crate::code::FILE_NAME;
use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::{Root, Shape, WORD};
use crate::number::Digits;
use crate::reader::Wrong;
use crate::value::{Kind, Spot, Tag, Value};
use crate::word::Word;

/// The first field of an error is under this key, which no script can name: the [trace](Machine::new_trace).
pub(crate) const TRACE: Value = Value::native(Word::Error);
/// The fault that a trace is of, and what that is about. Then the places come.
const FAULT: usize = 0;
const SUBJECT: usize = 1;
const PLACES: usize = 2;
/// The calls that a trace has at most, from the innermost one.
const MOST_PLACES: usize = 8;
/// The bytes of the message of a fault. What it is about is cut before this.
const MESSAGE: usize = 96;
/// The steps that are gone over in one piece to find the line of a place.
const STEPS: usize = 64;

/// A text of a few bytes on its way into the memory.
struct Short {
    bytes: [u8; MESSAGE],
    length: usize,
}

impl Short {
    fn add(&mut self, text: &[u8]) {
        for (place, byte) in self.bytes.iter_mut().skip(self.length).zip(text) {
            *place = *byte;
            self.length += 1;
        }
    }

    /// Whole letters only: the last one goes when it has fewer bytes than its first one says.
    fn text(&self) -> &[u8] {
        let text = self.bytes.get(..self.length).unwrap_or_default();
        let last = text.iter().rposition(|byte| byte & 0xc0 != 0x80).unwrap_or(0);
        let bytes = match text.get(last) {
            Some(0xf0..) => 4,
            Some(0xe0..) => 3,
            Some(0xc0..) => 2,
            _ => 1,
        };
        if text.len() < last + bytes { text.get(..last).unwrap_or_default() } else { text }
    }
}

impl Machine<'_> {
    /// Where the open calls stand, and what went wrong if it was not the script that threw something. What was wrong with a
    /// file is above the calls.
    pub fn new_trace(&mut self, fault: Option<Fault>, subject: Value) -> Result<Value, Raised> {
        let mut places = [Value::EMPTY; MOST_PLACES + 1];
        let mut count = 0;
        let wrong = Wrong::read(&self.memory).filter(|wrong| self.is_starting() && self.memory.is_unit(wrong.unit));
        if let Some(Wrong { unit, line, .. }) = wrong {
            places[0] = Value::text(Spot { unit, at: u16::try_from(line).unwrap_or(u16::MAX) });
            count = 1;
        }
        while let Some(spot) = self.place(count - wrong.is_some() as usize).filter(|_| count < MOST_PLACES) {
            places[count] = Value::function(spot);
            count += 1;
        }
        self.memory.add_work(MOST_PLACES);
        let trace = self.memory.allocate(Shape::Scope, (PLACES + count) * WORD)?;
        self.memory.set(trace, FAULT, fault.map_or(Value::EMPTY, |fault| Value::int(fault.pack() as i32)));
        self.memory.set(trace, SUBJECT, subject);
        for (index, place) in places.into_iter().take(count).enumerate() {
            self.memory.set(trace, PLACES + index, place);
        }
        Ok(Value::block(trace))
    }

    /// The trace of an error, if the value is one that was made and not only something with one for a parent.
    pub fn trace_of(&self, value: Value) -> Option<u16> {
        let object = self.block_of(value, Shape::Object)?;
        if self.memory.get(object, 1) == TRACE { self.memory.get(object, 2).as_block() } else { None }
    }

    /// The fault that an error was, and what that was about.
    pub fn fault_of(&self, trace: u16) -> Option<(Fault, Value)> {
        let fault = Fault::unpack(self.memory.get(trace, FAULT).as_int()? as u32)?;
        Some((fault, self.memory.get(trace, SUBJECT)))
    }

    /// Where one of the calls of a trace stood: the file, and the line in it.
    pub fn place_in(&self, trace: u16, index: usize) -> Option<(u8, u32)> {
        if PLACES + index >= self.memory.words(trace) {
            return None;
        }
        match self.memory.get(trace, PLACES + index).tag() {
            Tag::Function(spot) => Some((spot.unit, self.line(spot))),
            Tag::Text(spot) => Some((spot.unit, spot.at as u32)),
            _ => None,
        }
    }

    /// The object for what went wrong in the machine, or in a function of the host.
    pub fn new_error_of(&mut self, fault: Fault) -> Result<Value, Raised> {
        let mut message = Short { bytes: [0; MESSAGE], length: 0 };
        let mut subject = self.memory.root(Root::Subject);
        if self.is_starting()
            && let Some(wrong) = Wrong::read(&self.memory)
        {
            subject = self.new_text(wrong.near())?;
        }
        fault.explain(self.text(subject).unwrap_or_default(), &mut |text| message.add(text));
        let message = self.new_text(message.text())?;
        let trace = self.new_trace(Some(fault), subject)?;
        self.new_error(fault.kind(), trace, &[(Word::Message, message)])
    }

    /// An error with those of the fields that have a value.
    fn new_error(&mut self, kind: Word, trace: Value, fields: &[(Word, Value)]) -> Result<Value, Raised> {
        let count = fields.iter().filter(|field| field.1 != Value::UNDEFINED).count();
        let block = self.memory.allocate(Shape::Object, (1 + 2 * (1 + count)) * WORD)?;
        self.memory.set(block, 0, Value::prototype(kind));
        self.memory.set(block, 1, TRACE);
        self.memory.set(block, 2, trace);
        let mut at = 3;
        for &(name, value) in fields.iter().filter(|field| field.1 != Value::UNDEFINED) {
            self.memory.set(block, at, Value::known(name));
            self.memory.set(block, at + 1, value);
            at += 2;
        }
        Ok(Value::block(block))
    }

    /// `new Error(message, { cause })`, and `new AggregateError(errors, message, { cause })`.
    pub fn make_error(&mut self, kind: Word, given: [Value; 3]) -> Result<Value, Raised> {
        let [errors, message, options] = match (kind, given) {
            (Word::AggregateError, given) => given,
            (_, [message, options, _]) => [Value::UNDEFINED, message, options],
        };
        let cause = match self.kind(options) {
            Kind::Object => self.get(options, Value::known(Word::Cause))?,
            _ => Value::UNDEFINED,
        };
        let errors = match self.block_of(errors, Shape::Array) {
            Some(list) => self.new_array_from(list, 0..self.array_length(errors).unwrap_or(0))?,
            None => Value::UNDEFINED,
        };
        let message = if message == Value::UNDEFINED { message } else { self.text_from(message)? };
        let trace = self.new_trace(None, Value::UNDEFINED)?;
        self.new_error(kind, trace, &[(Word::Message, message), (Word::Cause, cause), (Word::Errors, errors)])
    }

    /// What an error has from the prototype of its kind.
    pub fn error_member(&mut self, error: Value, kind: Word, key: Word) -> Result<Value, Raised> {
        Ok(match key {
            Word::Name => Value::known(kind),
            Word::Message => Value::known(Word::Empty),
            Word::Constructor => Value::native(kind),
            Word::ToString => Value::native(Word::ToString),
            Word::Stack => match self.find_above(error, TRACE)? {
                (holder, Some(_)) => match self.trace_of(holder) {
                    Some(trace) => self.stack_text(trace)?,
                    None => Value::UNDEFINED,
                },
                _ => Value::UNDEFINED,
            },
            _ => Value::UNDEFINED,
        })
    }

    /// The name and the message of an error, or nothing if the value is none.
    pub fn error_parts(&self, value: Value) -> Result<Option<(Value, Value)>, Raised> {
        let part = |key| -> Result<Option<Value>, Raised> {
            let (holder, place) = self.find_above(value, Value::known(key))?;
            Ok(match (holder.tag(), place) {
                (Tag::Block(holder), Some(place)) => Some(self.memory.get(holder, place)),
                (Tag::Prototype(kind), _) => Some(Value::known(if key == Word::Name { kind } else { Word::Empty })),
                _ => None,
            })
        };
        if !matches!(self.climb(value, Value::EMPTY)?.tag(), Tag::Prototype(_)) {
            return Ok(None);
        }
        Ok(part(Word::Name)?.zip(part(Word::Message)?))
    }

    /// `name: message`, as a new text.
    pub fn error_text(&mut self, name: Value, message: Value) -> Result<Value, Raised> {
        let (first, second) = (self.text_length(name), self.text_length(message));
        if first == 0 || second == 0 {
            return Ok(if first == 0 { message } else { name });
        }
        let block = self.memory.allocate(Shape::Text, first + 2 + second)?;
        let start = self.memory.span(block).start;
        self.put_text(name, 0..first, start)?;
        self.memory.write(start + first, b": ");
        self.put_text(message, 0..second, start + first + 2)?;
        Ok(Value::block(block))
    }

    /// One line for each call: `(file:line)`.
    fn stack_text(&mut self, trace: u16) -> Result<Value, Raised> {
        self.find_lines(trace)?;
        let parts = |machine: &Self, index| -> Option<(Range<usize>, Digits)> {
            let (unit, line) = machine.place_in(trace, index)?;
            Some((machine.text_span(Value::text(Spot { unit, at: FILE_NAME })), Digits::whole(line as i64, 10)))
        };
        let mut length = 0;
        for index in 0..MOST_PLACES {
            length += parts(self, index).map_or(0, |(file, line)| file.len() + line.text().len() + 4);
        }
        // There is no end of a line behind the last one.
        let block = self.memory.allocate(Shape::Text, length.saturating_sub(1).max(2))?;
        let mut to = self.memory.span(block).start;
        let mut end: &[u8] = b"(";
        for index in 0..MOST_PLACES {
            let Some((file, line)) = parts(self, index) else { break };
            self.memory.write(to, end);
            to += end.len();
            let size = file.len();
            self.memory.copy_piece(file, to);
            self.memory.write(to + size, b":");
            self.memory.write(to + size + 1, line.text());
            to += size + 1 + line.text().len();
            end = b")\n(";
        }
        self.memory.write(to, b")");
        Ok(Value::block(block))
    }

    /// Writes the line in the place of each step of a trace. A file can be long, and then this is, too.
    fn find_lines(&mut self, trace: u16) -> Result<(), Raised> {
        if self.memory.task.finished().is_some() {
            return Ok(());
        }
        for index in PLACES..self.memory.words(trace) {
            let Tag::Function(spot) = self.memory.get(trace, index).tag() else { continue };
            let line = loop {
                let task = &self.memory.task;
                let from = task.started().as_int().map_or((FILE_NAME as usize, 1), |line| (task.at(), line as u32));
                let (at, line) = self.count_lines(spot, from, STEPS);
                self.memory.add_work(STEPS);
                if at >= spot.at as usize {
                    break line;
                }
                task.start(Value::int(line as i32));
                task.go_to(at)?;
            };
            let at = u16::try_from(line).unwrap_or(u16::MAX);
            self.memory.set(trace, index, Value::text(Spot { unit: spot.unit, at }));
            self.memory.task.go_on_with(Value::EMPTY)?;
        }
        self.memory.task.finish(Value::EMPTY);
        Ok(())
    }

    /// A value as a text, if it is no object.
    pub fn text_from(&mut self, value: Value) -> Result<Value, Raised> {
        if let Some(number) = self.number(value) {
            self.memory.add_work(Digits::WORK);
            return self.new_text(Digits::exact(number).text());
        }
        match value.tag() {
            Tag::Constant(word) => Ok(Value::known(word)),
            _ if self.kind(value) == Kind::Text => Ok(value),
            _ => Err(self.memory.raise(Fault::NoText)),
        }
    }
}
