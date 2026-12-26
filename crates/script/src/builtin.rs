// SPDX-License-Identifier: GPL-3.0-only

//! The functions that every script has without asking a module.

use core::ops::RangeInclusive;

use crate::fault::{Fault, Raised};
use crate::machine::{Hint, Machine};
use crate::memory::{HEADROOM, Root, WORD};
use crate::number::{self, Count, Digits};
use crate::value::{Kind, Value};
use crate::word::Word;

/// The call that a function answers: `this` and the arguments, on the stack.
#[derive(Clone, Copy)]
struct Call {
    this: usize,
    count: usize,
}

/// What an argument of a function becomes when it is an object, before the function is called.
pub(crate) fn hint(word: Word, index: usize) -> Option<Hint> {
    let (number, text) = (Some(Hint::Number), Some(Hint::Text));
    let [first, second] = match word {
        Word::ToText | Word::ParseFloat => [text, None],
        Word::ParseInt | Word::IndexOf => [text, number],
        Word::Slice | Word::Splice => [number, number],
        Word::ToNumber
        | Word::IsNan
        | Word::IsFinite
        | Word::At
        | Word::CharCodeAt
        | Word::ToString
        | Word::ToFixed
        | Word::ToPrecision
        | Word::ToExponential
        | Word::ArrayBuffer => [number, None],
        Word::AggregateError => [None, text],
        word if word.is_error() => [text, None],
        _ => [None, None],
    };
    if index == 0 { first } else { second }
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

    /// An argument, or `undefined`.
    fn argument_of(&self, call: Call, index: usize) -> Value {
        self.given(call, index).unwrap_or(Value::UNDEFINED)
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

    /// An argument as a whole number, or what that is when it is not given.
    fn whole_or(&self, call: Call, index: usize, default: i64) -> Result<i64, Raised> {
        match self.given(call, index) {
            Some(value) => Ok(number::whole(self.to_number(value)?)),
            None => Ok(default),
        }
    }

    /// The first argument, if it is given: a number of this range.
    fn number_of(&self, call: Call, range: RangeInclusive<i64>) -> Result<Option<usize>, Raised> {
        if self.given(call, 0).is_none() {
            return Ok(None);
        }
        let number = self.whole_or(call, 0, 0)?;
        if range.contains(&number) { Ok(Some(number as usize)) } else { Err(self.memory.raise(Fault::BadArgument(0))) }
    }

    /// The first argument, as how long something new is to be.
    fn size_of(&self, call: Call) -> Result<usize, Raised> {
        usize::try_from(self.whole_or(call, 0, 0)?).map_err(|_| self.memory.raise(Fault::BadArgument(0)))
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
                let number = self.given(call, 0).and_then(|value| self.number(value)).map(number::whole);
                let byte = number.and_then(|number| u8::try_from(number).ok());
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
                Ok(self.argument_of(call, 0))
            }
            Word::IsNan | Word::IsFinite => {
                let number = self.to_number(self.argument_of(call, 0))?;
                Ok(Value::bool(if word == Word::IsNan { number.is_nan() } else { number.is_finite() }))
            }
            Word::ToNumber if count == 0 => Ok(Value::int(0)),
            Word::ToNumber => self.number_value(self.argument_of(call, 0)),
            Word::ToText if count == 0 => Ok(Value::known(Word::Empty)),
            Word::ToText => self.text_from(self.argument_of(call, 0)),
            Word::ToBoolean => Ok(Value::bool(self.is_true(self.argument_of(call, 0)))),
            Word::ParseInt => {
                let base = self.bits(self.argument_of(call, 1))?;
                let text = self.text_from(self.argument_of(call, 0))?;
                let number = if matches!(base, 0 | 2..=36) { self.whole_in(text, base)? } else { f64::NAN };
                self.new_number(number)
            }
            Word::ParseFloat => {
                let text = self.text_from(self.argument_of(call, 0))?;
                let number = self.float_in(text)?;
                self.new_number(number)
            }

            Word::ArrayBuffer => self.new_buffer(self.size_of(call)?),
            // One number says how long the list is.
            Word::Array => {
                let list = self.new_array()?;
                match self.given(call, 0) {
                    Some(length) if count == 1 && self.kind(length) == Kind::Number => {
                        self.set(list, Value::known(Word::Length), length)?;
                    }
                    _ => self.append_all(list.as_block().unwrap_or_default(), call.this + 2, count)?,
                }
                Ok(list)
            }
            Word::IsArray => Ok(Value::bool(self.kind(self.argument_of(call, 0)) == Kind::Array)),

            word if word.is_error() => self.make_error(word, [0, 1, 2].map(|index| self.argument_of(call, index))),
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
                let [object, key, what] = [0, 1, 2].map(|index| self.argument_of(call, index));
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

            Word::ToString | Word::ToLocaleString => {
                let this = self.memory.stack(call.this);
                if let Some((name, message)) = self.error_parts(this)? {
                    let (name, message) = (self.text_from(name)?, self.text_from(message)?);
                    return self.error_text(name, message);
                }
                let base = if word == Word::ToString { self.number_of(call, 2..=36)? } else { None };
                match (self.number(this).filter(|number| number.is_finite()), base) {
                    (Some(number), Some(base)) if base != 10 => {
                        // There can be a thousand digits.
                        self.memory.add_work(2 * Digits::WORK);
                        number::in_base(number, base as u8, |text| self.new_text(text))
                    }
                    _ => self.text_from(this),
                }
            }
            Word::ValueOf => Ok(self.memory.stack(call.this)),
            Word::ToFixed | Word::ToPrecision | Word::ToExponential => {
                let this = self.this_of(call, Kind::Number)?;
                let number = self.number(this).unwrap_or(0.0);
                if word != Word::ToFixed && !number.is_finite() {
                    return self.text_from(this);
                }
                let least = (word == Word::ToPrecision) as i64;
                let count = self.number_of(call, least..=100)?;
                self.memory.add_work(Digits::WORK);
                let count = match word {
                    Word::ToFixed if number.abs() >= 1e21 => None,
                    Word::ToFixed => Some(Count::Places(count.unwrap_or(0))),
                    Word::ToPrecision => count.map(Count::All),
                    _ => count.map(|places| Count::WithTens(places + 1)),
                };
                let digits = match count {
                    Some(count) => Digits::counted(number, count),
                    None if word == Word::ToExponential => Digits::shortest(number, true),
                    None => Digits::of(number),
                };
                self.new_text(digits.text())
            }

            Word::At => {
                let this = self.this_of(call, Kind::Text)?;
                let place = self.whole_or(call, 0, 0)?;
                let place = if place < 0 { place.saturating_add(self.text_length(this)? as i64) } else { place };
                match usize::try_from(place) {
                    Ok(place) => self.letter(this, place),
                    Err(_) => Ok(Value::UNDEFINED),
                }
            }
            Word::CharCodeAt => {
                let this = self.this_of(call, Kind::Text)?;
                let unit = match usize::try_from(self.whole_or(call, 0, 0)?) {
                    Ok(place) => self.unit_at(this, place)?,
                    Err(_) => None,
                };
                match unit {
                    Some(unit) => Ok(Value::int(unit as i32)),
                    None => self.new_number(f64::NAN),
                }
            }
            Word::IndexOf => {
                let this = self.this_of(call, Kind::Text)?;
                let wanted = self.text_from(self.argument_of(call, 0))?;
                // Unlike in `slice`, a place before the text is its start.
                let from = clamp(self.whole_or(call, 1, 0)?.max(0), self.text_length(this)?);
                self.index_of(this, wanted, from)
            }
            Word::Slice => {
                let this = self.memory.stack(call.this);
                let length = match self.kind(this) {
                    Kind::Text => self.text_length(this)?,
                    Kind::Buffer => self.bytes(this).len(),
                    given => return Err(self.memory.raise(Fault::WrongThis { wanted: Kind::Text, given })),
                };
                let start = clamp(self.whole_or(call, 0, 0)?, length);
                let end = clamp(self.whole_or(call, 1, length as i64)?, length).max(start);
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
                let start = clamp(self.whole_or(call, 0, 0)?, length);
                let taken = match count {
                    0 => 0,
                    1 => length - start,
                    _ => self.whole_or(call, 1, 0)?.clamp(0, (length - start) as i64) as usize,
                };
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
        let source = self.argument_of(call, 0);
        let bytes = size as usize;
        let length = match self.kind(source) {
            Kind::Buffer => {
                if !self.bytes(source).len().is_multiple_of(bytes) {
                    return Err(self.memory.raise(Fault::BadArgument(0)));
                }
                return self.new_view(source, size, signed);
            }
            Kind::Array => self.array_length(source).unwrap_or(0),
            _ if self.is_plain(source) => self.size_of(call)?,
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
