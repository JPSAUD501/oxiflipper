// SPDX-License-Identifier: GPL-3.0-only

//! The functions that every script has without asking a module.

use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::{Root, WORD};
use crate::number::{self, Digits};
use crate::object::COMPARED;
use crate::value::{Kind, Value};
use crate::word::Word;

/// The call that a function answers: `this` and the arguments, on the stack.
#[derive(Clone, Copy)]
struct Call {
    this: usize,
    count: usize,
}

/// How many bytes are searched for a text in the time of one [`add_work`](crate::memory::Memory::add_work).
const SEARCHED: usize = 2;

/// A place in a list or a text, counted from its end when it is negative, and never outside.
fn clamp(position: i64, length: usize) -> usize {
    let length = length as i64;
    let position = if position < 0 { position.saturating_add(length) } else { position };
    position.clamp(0, length) as usize
}

/// Where a text is in another one, in a time that grows with the length of both and not with their product, whatever they
/// say. It is the "two-way" search of Crochemore and Perrin: the wanted text is cut in two where its right half, once it is
/// found, says how far to go on.
fn find(text: &[u8], wanted: &[u8]) -> Option<usize> {
    if wanted.len() > text.len() {
        return None;
    }
    let (cut, period) = last_suffix(wanted, false).max(last_suffix(wanted, true));
    // Whether it goes on as it starts. Then what was found of it once does not have to be looked at again.
    let repeats = wanted.get(..cut) == wanted.get(period..period + cut);
    let step = if repeats { period } else { cut.max(wanted.len() - cut) + 1 };
    let (mut at, mut known, mut index) = (0, 0, cut);
    loop {
        match (wanted.get(index), text.get(at + index)) {
            (Some(byte), Some(other)) if byte == other => index += 1,
            (Some(_), Some(_)) => {
                at += index - cut + 1;
                known = 0;
                index = cut;
            }
            (Some(_), None) => return None,
            (None, _) if known >= cut || wanted.get(known..cut) == text.get(at + known..at + cut) => return Some(at),
            (None, _) => {
                at += step;
                known = if repeats { wanted.len() - period } else { 0 };
                index = cut.max(known);
            }
        }
    }
}

/// Where the end of a text starts that comes last, or first, in the order of the alphabet, and after how many bytes that
/// end repeats itself.
fn last_suffix(text: &[u8], is_first: bool) -> (usize, usize) {
    let (mut best, mut other, mut same, mut period) = (0, 1, 0, 1);
    while let (Some(new), Some(old)) = (text.get(other + same), text.get(best + same)) {
        if new == old {
            same += 1;
            if same == period {
                other += period;
                same = 0;
            }
        } else if (new < old) != is_first {
            other += same + 1;
            same = 0;
            period = other - best;
        } else {
            best = other;
            other += 1;
            same = 0;
            period = 1;
        }
    }
    (best, period)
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
                self.memory.collect();
                Ok(self.given(call, 0).unwrap_or(Value::UNDEFINED))
            }
            Word::IsNan => {
                let number = self.given(call, 0).and_then(|value| self.number(value));
                Ok(Value::bool(number.is_some_and(f64::is_nan)))
            }
            Word::ParseInt => {
                let text = self.wanted(call, 0, Kind::Text)?;
                let base = self.number_or(call, 1, 10)?;
                let text = self.text(text).unwrap_or_default();
                self.memory.add_work(text.len() / COMPARED);
                let number = number::parse_int(text, base.clamp(0, 36) as u32);
                self.new_number(number as f64)
            }

            Word::ArrayBuffer => {
                let bytes = self.number_argument(call, 0)?;
                self.new_buffer(usize::try_from(bytes).map_err(|_| self.memory.raise(Fault::BadArgument(0)))?)
            }
            Word::Uint8Array => self.make_view(call, 1, false),
            Word::Int8Array => self.make_view(call, 1, true),
            Word::Uint16Array => self.make_view(call, 2, false),
            Word::Int16Array => self.make_view(call, 2, true),
            Word::Uint32Array => self.make_view(call, 4, false),
            Word::Int32Array => self.make_view(call, 4, true),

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
                    self.memory.set_stack(call.this + 3, key);
                    let value = self.get(what, Value::known(Word::Value))?;
                    self.memory.set_stack(call.this + 4, value);
                    if value != Value::UNDEFINED {
                        self.set(object, key, value)?;
                    }
                }
                Ok(object)
            }

            Word::ToString => {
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
                let text = self.text(this).unwrap_or_default();
                let wanted = self.text(wanted).unwrap_or_default();
                // Unlike in `slice`, a place before the text is its start.
                let from = clamp(from.max(0), text.len());
                let place = find(text.get(from..).unwrap_or_default(), wanted);
                self.memory.add_work((text.len() - from + wanted.len()) / SEARCHED);
                Ok(Value::int(place.map_or(-1, |place| (from + place) as i32)))
            }
            Word::Slice => {
                let this = self.memory.stack(call.this);
                let length = match self.kind(this) {
                    Kind::Text => self.text(this).map_or(0, <[u8]>::len),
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
                    self.memory.copy(from + start..from + end, self.memory.span(to).start);
                }
                Ok(part)
            }
            Word::ToUpperCase | Word::ToLowerCase => {
                let this = self.this_of(call, Kind::Text)?;
                let is_upper = word == Word::ToUpperCase;
                let length = match self.text(this).unwrap_or_default() {
                    [] => return Ok(this),
                    [byte] if is_upper => return Ok(Value::byte(byte.to_ascii_uppercase())),
                    [byte] => return Ok(Value::byte(byte.to_ascii_lowercase())),
                    text => text.len(),
                };
                self.memory.add_work(length / COMPARED);
                let copy = self.copy_text(this, 0..length)?;
                if let Some(block) = copy.as_block() {
                    let bytes = self.memory.bytes_mut(block);
                    if is_upper { bytes.make_ascii_uppercase() } else { bytes.make_ascii_lowercase() }
                }
                Ok(copy)
            }

            Word::Push => {
                let this = self.this_of(call, Kind::Array)?;
                self.append_all(this.as_block().unwrap_or_default(), call.this + 2, count)?;
                Ok(Value::int(self.array_length(this).unwrap_or(0) as i32))
            }
            Word::Splice => self.splice(call),

            _ => Err(self.memory.raise(Fault::NotCallable)),
        }
    }

    /// `splice(start, count, ...)`: takes elements out of a list, puts others there, and gives the ones it took.
    fn splice(&mut self, call: Call) -> Result<Value, Raised> {
        let this = self.this_of(call, Kind::Array)?;
        let length = self.array_length(this).unwrap_or(0);
        let start = clamp(self.number_argument(call, 0)?, length);
        let taken = self.number_or(call, 1, length as i64)?.clamp(0, (length - start) as i64) as usize;
        let inserted = call.count.saturating_sub(2);
        let list = self.new_array_from(this.as_block().unwrap_or_default(), start..start + taken)?;
        self.memory.push(list);
        self.move_elements(this, start + taken, start + inserted)?;
        self.memory.add_work(2 * inserted);
        for index in 0..inserted {
            self.set(this, Value::int((start + index) as i32), self.memory.stack(call.this + 4 + index))?;
        }
        Ok(self.memory.pop())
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
        self.memory.push(buffer);
        let view = self.new_view(buffer, size, signed)?;
        self.memory.pop();
        if let (Kind::Array, Some(array), Some(buffer)) = (self.kind(source), source.as_block(), buffer.as_block()) {
            self.write_elements(buffer, bytes, array, length);
        }
        Ok(view)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn a_text_is_found_where_it_is_first(text in "(a|ab|aab|c){0,30}", wanted in "(a|ab|aab|c){0,8}") {
            prop_assert_eq!(find(text.as_bytes(), wanted.as_bytes()), text.find(&wanted));
        }
    }
}
