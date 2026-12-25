// SPDX-License-Identifier: GPL-3.0-only

//! The functions that every script has without asking a module.

use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::{HEADROOM, Root, WORD};
use crate::number::{self, Digits};
use crate::value::{Kind, Value};
use crate::word::Word;

/// The call that a function answers: `this` and the arguments, on the stack.
#[derive(Clone, Copy)]
struct Call {
    this: usize,
    count: usize,
}

/// A place in a list or a text, counted from its end when it is negative, and never outside.
fn clamp(position: i64, length: usize) -> usize {
    let length = length as i64;
    let position = if position < 0 { position.saturating_add(length) } else { position };
    position.clamp(0, length) as usize
}

impl Machine<'_> {
    fn given(&self, call: Call, index: usize) -> Option<Value> {
        (index < call.count)
            .then(|| self.memory.stack(call.this + 2 + index))
            .filter(|value| *value != Value::UNDEFINED)
    }

    fn wanted(&self, call: Call, index: usize, wanted: Kind) -> Result<Value, Raised> {
        let value = self.given(call, index).ok_or_else(|| self.memory.raise(Fault::MissingArgument(index as u8)))?;
        let given = self.kind(value);
        if given == wanted {
            Ok(value)
        } else {
            Err(self.memory.raise(Fault::WrongArgument { index: index as u8, wanted, given }))
        }
    }

    fn number_argument(&self, call: Call, index: usize) -> Result<i64, Raised> {
        Ok(self.number(self.wanted(call, index, Kind::Number)?).unwrap_or(0.0) as i64)
    }

    fn number_or(&self, call: Call, index: usize, default: i64) -> Result<i64, Raised> {
        match self.given(call, index) {
            Some(_) => self.number_argument(call, index),
            None => Ok(default),
        }
    }

    fn this_of(&self, call: Call, wanted: Kind) -> Result<Value, Raised> {
        let this = self.memory.stack(call.this);
        let given = self.kind(this);
        if given == wanted { Ok(this) } else { Err(self.memory.raise(Fault::WrongThis { wanted, given })) }
    }

    pub fn call_native(&mut self, word: Word, count: usize) -> Result<Value, Raised> {
        let call = Call { this: self.memory.depth - count - 2, count };
        match word {
            Word::Chr => {
                let byte = self.number_argument(call, 0).ok().and_then(|number| u8::try_from(number).ok());
                Ok(byte.map_or(Value::NULL, Value::byte))
            }
            Word::Die => {
                let text = self.wanted(call, 0, Kind::Text)?;
                self.memory.set_root(Root::Subject, text);
                Err(self.memory.raise(Fault::Died))
            }
            Word::Gc => {
                if self.memory.task.finished().is_none() {
                    self.memory.task.finish(Value::EMPTY);
                    return Err(self.memory.lack(HEADROOM));
                }
                Ok(self.given(call, 0).unwrap_or(Value::UNDEFINED))
            }
            Word::IsNan => {
                let number = self.given(call, 0).and_then(|value| self.number(value));
                Ok(Value::bool(number.is_some_and(f64::is_nan)))
            }
            Word::ParseInt => {
                let text = self.wanted(call, 0, Kind::Text)?;
                let base = self.number_or(call, 1, 10)?;
                let start = self.skip(text, 0, |byte| matches!(byte, b'\t'..=b'\r' | b' '))?;
                let after = |start: usize| self.text(text).and_then(|text| text.get(start..)).unwrap_or_default();
                let (is_negative, base, digits) = number::int_head(after(start), base.clamp(0, 36) as u32);
                // Zeros say nothing, and a text can have thousands of them.
                let start = self.skip(text, start + digits, |byte| byte == b'0')?;
                self.new_number(number::int_digits(after(start), base, is_negative) as f64)
            }

            Word::ArrayBuffer => {
                let bytes = self.number_argument(call, 0)?;
                self.new_buffer(usize::try_from(bytes).map_err(|_| self.memory.raise(Fault::BadArgument(0)))?)
            }

            word if word.is_error() => {
                self.make_error(word, [0, 1, 2].map(|index| self.given(call, index).unwrap_or(Value::UNDEFINED)))
            }
            Word::Object => match self.given(call, 0) {
                None | Some(Value::NULL) => self.new_object(Value::NULL),
                Some(value) if !self.is_plain(value) => Ok(value),
                Some(_) => Err(self.memory.raise(Fault::BadArgument(0))),
            },

            Word::Create => {
                let parent = self.given(call, 0).ok_or_else(|| self.memory.raise(Fault::MissingArgument(0)))?;
                match self.kind(parent) {
                    Kind::Object if parent != Value::native(Word::Object) => self.new_object(parent),
                    given => Err(self.memory.raise(Fault::WrongArgument { index: 0, wanted: Kind::Object, given })),
                }
            }
            // The code that a bundler writes calls it for things that need nothing done, so it is never an error.
            Word::DefineProperty => {
                let given = |index| self.given(call, index).unwrap_or(Value::UNDEFINED);
                let (object, key, what) = (given(0), given(1), given(2));
                let is_field = [(object, Kind::Object), (key, Kind::Text), (what, Kind::Object)];
                if object.as_block().is_some() && is_field.iter().all(|(value, kind)| self.kind(*value) == *kind) {
                    let key = self.key(key)?;
                    let value = self.get(what, Value::known(Word::Value))?;
                    if value != Value::UNDEFINED {
                        self.set(object, key, value)?;
                    }
                }
                Ok(object)
            }

            Word::ToString => {
                if let Some((name, message)) = self.error_parts(self.memory.stack(call.this))? {
                    let (name, message) = (self.text_from(name)?, self.text_from(message)?);
                    return self.error_text(name, message);
                }
                let this = self.this_of(call, Kind::Number)?;
                let base = self.number_or(call, 0, 10)?;
                let number = self.number(this).unwrap_or(0.0);
                self.memory.add_work(Digits::WORK);
                let digits = match base {
                    10 => Digits::exact(number),
                    // A negative number is shown as the 32 bits that hold it.
                    2..=36 if (i32::MIN as f64..0.0).contains(&number) => {
                        Digits::whole(number as i32 as u32 as i64, base as u32)
                    }
                    2..=36 => Digits::whole(number as i64, base as u32),
                    _ => return Ok(Value::known(Word::Empty)),
                };
                self.new_text(digits.text())
            }

            // Both give the number of the byte, unlike in a browser.
            Word::At | Word::CharCodeAt => {
                let this = self.this_of(call, Kind::Text)?;
                let text = self.text(this).unwrap_or_default();
                let byte = text.get(clamp(self.number_argument(call, 0)?, text.len()));
                Ok(byte.map_or(Value::UNDEFINED, |byte| Value::int(*byte as i32)))
            }
            Word::IndexOf => {
                let this = self.this_of(call, Kind::Text)?;
                let wanted = self.wanted(call, 0, Kind::Text)?;
                let from = self.number_or(call, 1, 0)?;
                // Unlike in `slice`, a place before the text is its start.
                self.index_of(this, wanted, clamp(from.max(0), self.text_length(this)))
            }
            Word::Slice => {
                let this = self.memory.stack(call.this);
                let length = match self.kind(this) {
                    Kind::Text => self.text_length(this),
                    Kind::Buffer => self.bytes(this).len(),
                    given => return Err(self.memory.raise(Fault::WrongThis { wanted: Kind::Text, given })),
                };
                let start = clamp(self.number_argument(call, 0)?, length);
                let end = clamp(self.number_or(call, 1, length as i64)?, length).max(start);
                if self.kind(this) == Kind::Text {
                    return self.cut(this, start..end);
                }
                let part = self.new_buffer(end - start)?;
                if let (Some(from), Some(to)) = (this.as_block(), part.as_block()) {
                    let from = self.memory.span(from).start;
                    self.memory.copy(from + start..from + end, self.memory.span(to).start)?;
                }
                Ok(part)
            }
            Word::ToUpperCase | Word::ToLowerCase => {
                let this = self.this_of(call, Kind::Text)?;
                let is_upper = word == Word::ToUpperCase;
                match self.text(this).unwrap_or_default() {
                    [] => Ok(this),
                    [byte] if is_upper => Ok(Value::byte(byte.to_ascii_uppercase())),
                    [byte] => Ok(Value::byte(byte.to_ascii_lowercase())),
                    _ => self.change_case(this, is_upper),
                }
            }

            Word::Push => {
                let this = self.this_of(call, Kind::Array)?;
                self.append_all(this.as_block().unwrap_or_default(), call.this + 2, count)?;
                Ok(Value::int(self.array_length(this).unwrap_or(0) as i32))
            }
            // `splice(start, count, ...)`
            Word::Splice => {
                let this = self.this_of(call, Kind::Array)?;
                let length = self.array_length(this).unwrap_or(0);
                let start = clamp(self.number_argument(call, 0)?, length);
                let taken = self.number_or(call, 1, length as i64)?.clamp(0, (length - start) as i64) as usize;
                let array = this.as_block().unwrap_or_default();
                self.splice(array, start..start + taken, call.this + 4, count.saturating_sub(2))
            }

            _ => match word.view() {
                Some((size, signed)) => self.make_view(call, size, signed),
                None => Err(self.memory.raise(Fault::NotCallable)),
            },
        }
    }

    /// A typed array over a buffer, of so many elements, or with the numbers of a list.
    fn make_view(&mut self, call: Call, size: u8, signed: bool) -> Result<Value, Raised> {
        let source = self.given(call, 0).ok_or_else(|| self.memory.raise(Fault::MissingArgument(0)))?;
        let bytes = size as usize;
        let length = match self.kind(source) {
            Kind::Buffer => {
                if !self.bytes(source).len().is_multiple_of(bytes) {
                    return Err(self.memory.raise(Fault::BadArgument(0)));
                }
                return self.new_view(source, size, signed);
            }
            Kind::Array => self.array_length(source).unwrap_or(0),
            Kind::Number => {
                usize::try_from(self.number_argument(call, 0)?).map_err(|_| self.memory.raise(Fault::BadArgument(0)))?
            }
            given => return Err(self.memory.raise(Fault::WrongArgument { index: 0, wanted: Kind::Number, given })),
        };
        if length > usize::from(u16::MAX) * WORD {
            return Err(self.memory.raise(Fault::Memory));
        }
        let buffer = self.new_buffer(length * bytes)?;
        let view = self.new_view(buffer, size, signed)?;
        if let (Kind::Array, Some(array), Some(buffer)) = (self.kind(source), source.as_block(), buffer.as_block()) {
            self.write_elements(buffer, bytes, array, length)?;
        }
        Ok(view)
    }
}
