// SPDX-License-Identifier: GPL-3.0-only

//! The functions that every script has without asking a module.

use core::ops::RangeInclusive;

use crate::fault::{Fault, Missing, Raised};
use crate::machine::{Hint, Machine};
use crate::memory::{HEADROOM, Root, Shape};
use crate::number::{self, Count, Digits};
use crate::object::{Lets, Own, Symbol};
use crate::text::OBJECT;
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
    let hints = match word {
        Word::ToText
        | Word::ParseFloat
        | Word::Symbol
        | Word::For
        | Word::HasOwnProperty
        | Word::PropertyIsEnumerable => [text, None, None],
        Word::ParseInt | Word::IndexOf => [text, number, None],
        Word::Slice | Word::Splice => [number, number, None],
        Word::ToNumber
        | Word::IsNan
        | Word::IsFinite
        | Word::At
        | Word::CharCodeAt
        | Word::ToString
        | Word::ToFixed
        | Word::ToPrecision
        | Word::ToExponential
        | Word::ArrayBuffer => [number, None, None],
        Word::AggregateError | Word::Own | Word::Define => [None, text, None],
        Word::Peek | Word::Poke => [None, number, number],
        word if word.view().is_some() => [None, number, number],
        Word::ErrorToString => [None, text, text],
        Word::Curve => [None, number, number],
        word if word.is_of_math() => [number, None, None],
        word if word.is_error() => [text, None, None],
        _ => [None, None, None],
    };
    hints.get(index).copied().flatten()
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

    fn this_of(&self, call: Call, wanted: Kind) -> Result<Value, Raised> {
        let this = self.unboxed(self.memory.stack(call.this));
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
            Word::ToText => match self.argument_of(call, 0) {
                symbol if self.kind(symbol) == Kind::Symbol => self.symbol_text(symbol),
                value => self.text_from(value),
            },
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

            Word::ArrayBuffer => self.new_buffer(self.size_from(self.argument_of(call, 0))?),
            Word::IsView => Ok(Value::bool(self.block_of(self.argument_of(call, 0), Shape::View).is_some())),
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
                None | Some(Value::NULL) => self.new_object(Value::prototype(Word::Object)),
                Some(value) if !self.is_plain(value) => Ok(value),
                Some(value) => self.new_boxed(value),
            },
            Word::FunctionType => Err(self.unknown(Value::known(word), Fault::Unsupported(Missing::Eval))),
            Word::Bind => {
                let function = self.memory.stack(call.this);
                if !self.is_function(function) {
                    return Err(self.unknown(Value::UNDEFINED, Fault::NotCallable));
                }
                let mut of_function = [Value::UNDEFINED; 2];
                for (place, word) in of_function.iter_mut().zip([Word::Name, Word::Length]) {
                    *place = self.own(function, Value::known(word))?.map_or(Value::UNDEFINED, |own| own.value);
                }
                let [name, length] = of_function;
                let name = self.wrapped(b"bound ", name, b"")?;
                let given = count.saturating_sub(1);
                let length = Value::int((length.as_int().unwrap_or(0) - given as i32).max(0));
                self.new_bound([function, self.argument_of(call, 0), name, length], call.this + 3, given)
            }

            Word::Symbol => {
                let description = match self.given(call, 0) {
                    Some(value) => self.text_from(value)?,
                    None => Value::UNDEFINED,
                };
                self.new_symbol(description, 0)
            }
            Word::For => {
                let name = self.key(self.argument_of(call, 0))?;
                let symbols = self.root_object(Root::Symbols)?;
                if let Some(place) = self.find_field(symbols, name)? {
                    return Ok(self.memory.get(symbols, place));
                }
                let text = self.key_text(name)?;
                let symbol = self.new_symbol(text, Symbol::SHARED)?;
                self.add_field(symbols, name, symbol)?;
                Ok(symbol)
            }
            Word::KeyFor => {
                let symbol = self.wanted(call, 0, Kind::Symbol)?;
                match symbol.as_block().filter(|block| self.memory.detail(*block) & Symbol::SHARED != 0) {
                    Some(block) => Ok(self.memory.get(block, 0)),
                    None => Ok(Value::UNDEFINED),
                }
            }

            Word::HasOwnProperty | Word::PropertyIsEnumerable => {
                let key = self.key(self.argument_of(call, 0))?;
                let this = self.memory.stack(call.this);
                if this.is_nothing() {
                    return Err(self.unknown(key, Fault::NoMember));
                }
                let own = self.own(this, key)?;
                Ok(Value::bool(own.is_some_and(|own| word == Word::HasOwnProperty || own.lets & Lets::SHOW != 0)))
            }
            Word::IsPrototypeOf => {
                let (this, value) = (self.memory.stack(call.this), self.argument_of(call, 0));
                match self.is_plain(value) {
                    false if this.is_nothing() => Err(self.no_object(this)),
                    is_plain => Ok(Value::bool(!is_plain && !self.is_plain(this) && self.climb(value, this)? == this)),
                }
            }

            Word::Clock | Word::Curve => self.do_math(word, call.this + 2, count),
            word if word.is_of_math() => self.do_math(word, call.this + 2, count),
            Word::Add | Word::Clear | Word::Delete | Word::Get | Word::Has | Word::Set => {
                let [key, value] = [0, 1].map(|index| self.argument_of(call, index));
                self.use_table(word, self.memory.stack(call.this), key, value)
            }

            // What only the library calls.
            Word::Own => {
                let key = self.key(self.argument_of(call, 1))?;
                self.describe(self.argument_of(call, 0), key)
            }
            // `$define(object, key, value or getter, setter, bits)`
            Word::Define => {
                let object = self.argument_of(call, 0);
                let key = self.key(self.argument_of(call, 1))?;
                let [value, setter, lets] = [2, 3, 4].map(|index| self.argument_of(call, index));
                let lets = lets.as_int().unwrap_or(0) as u8;
                self.define(object, key, Own { value, setter, lets }, false)?;
                Ok(object)
            }
            Word::Walk => {
                let keys = self.argument_of(call, 1).as_int().unwrap_or(0);
                self.new_walk(self.argument_of(call, 0), keys as u8)
            }
            Word::Level => {
                let object = self.argument_of(call, 0);
                if let Some(level) = self.given(call, 1).and_then(Value::as_int) {
                    self.close(object, level as u8)?;
                }
                Ok(Value::int(self.level(object) as i32))
            }
            // `$job(function, up to four arguments)`
            Word::Job => {
                let arguments = [1, 2, 3, 4].map(|index| self.argument_of(call, index));
                let count = count.saturating_sub(1).min(arguments.len());
                self.add_job(self.argument_of(call, 0), arguments.get(..count).unwrap_or_default())?;
                Ok(Value::UNDEFINED)
            }
            Word::Last => {
                self.memory.set_root(Root::Last, self.argument_of(call, 0));
                Ok(Value::UNDEFINED)
            }
            Word::State => Ok(self.body_state(self.argument_of(call, 0))),
            // `$help(place)`: how one file of the library has a function of another one.
            Word::Help => self.help_at(self.argument_of(call, 0).as_int().unwrap_or(0) as usize),
            Word::Parent => Ok(self.parent_of(self.argument_of(call, 0))),
            Word::Link => {
                let object = self.argument_of(call, 0);
                self.set_parent(object, self.argument_of(call, 1))?;
                Ok(object)
            }

            Word::Pattern | Word::Match | Word::Read => {
                let given = [0, 1, 2, 3].map(|index| self.argument_of(call, index));
                self.call_expressions(word, call.this, given)
            }
            // `$change(text or bytes, how)`
            Word::Change => {
                let how = self.argument_of(call, 1).as_int().unwrap_or(0);
                self.change_for(self.argument_of(call, 0), how)
            }
            // What makes the values of the kind of this one, whatever the script did to it.
            Word::Kin => Ok(match self.argument_of(call, 0) {
                value if self.is_plain(value) || self.is_of_the_host(value) => Value::UNDEFINED,
                value if self.trace_of(value).is_some() => Value::native(Word::Error),
                value => Value::native(self.maker(value)),
            }),
            Word::Step => self.step_on(self.argument_of(call, 0)),
            // `$seat(view, buffer)`
            Word::Seat => {
                let view = self.argument_of(call, 0);
                self.seat_all(view, self.argument_of(call, 1));
                Ok(view)
            }
            // `$copy(view, list or view, from which element on)`
            Word::Copy => {
                let [view, from, first] = [0, 1, 2].map(|index| self.argument_of(call, index));
                self.write_elements(view, from, first.as_int().unwrap_or(0) as usize).map(Value::bool)
            }
            // `$peek(view, at, kind, is little)` and `$poke(view, at, value, kind, is little)`
            Word::Peek | Word::Poke => {
                let is_new = word == Word::Poke;
                let more = is_new as usize;
                let [view, at, kind, is_little] = [0, 1, 2 + more, 3 + more].map(|index| self.argument_of(call, index));
                let new = is_new.then(|| self.argument_of(call, 2));
                self.look_at(view, at, kind.as_int().unwrap_or(0) as u8, self.is_true(is_little), new)
            }
            Word::Parse => self.parse_json(self.argument_of(call, 0)),

            Word::ObjectToString => {
                let this = self.memory.stack(call.this);
                let tag = match self.argument_of(call, 1) {
                    tag if self.kind(tag) == Kind::Text => tag,
                    _ if this == Value::UNDEFINED => Value::known(Word::TagUndefined),
                    _ if this == Value::NULL => Value::known(Word::TagNull),
                    _ if self.trace_of(this).is_some() => Value::known(Word::Error),
                    _ => Value::known(self.maker(this)),
                };
                self.wrapped(OBJECT, tag, b"]")
            }
            Word::ErrorToString => {
                let name = self.given(call, 1).unwrap_or(Value::known(Word::Error));
                let message = self.given(call, 2).unwrap_or(Value::known(Word::Empty));
                let (name, message) = (self.text_from(name)?, self.text_from(message)?);
                self.error_text(name, message)
            }
            Word::ToString => {
                let this = self.unboxed(self.memory.stack(call.this));
                if self.kind(this) == Kind::Symbol {
                    return self.symbol_text(this);
                }
                let base = self.number_of(call, 2..=36)?;
                match (self.number(this).filter(|number| number.is_finite()), base) {
                    (Some(number), Some(base)) if base != 10 => {
                        if !number::is_whole(number) {
                            self.is_unfilled = true;
                            return Ok(this);
                        }
                        // There can be a thousand digits.
                        self.memory.add_work(2 * Digits::WORK);
                        number::in_base(number, base as u8, |text| self.new_text(text))
                    }
                    _ => self.text_from(this),
                }
            }
            Word::ValueOf => match self.unboxed(self.memory.stack(call.this)) {
                this if this.is_nothing() => Err(self.no_object(this)),
                this => Ok(this),
            },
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
                let this = self.unboxed(self.memory.stack(call.this));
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

            _ => match (word.view(), word.table()) {
                (Some(kind), _) => self.make_view(kind, [0, 1, 2].map(|index| self.given(call, index))),
                (_, Some(kind)) => {
                    let table = self.new_table(kind)?;
                    self.is_unfilled = !self.argument_of(call, 0).is_nothing();
                    Ok(table)
                }
                _ => Err(self.memory.raise(Fault::NotCallable)),
            },
        }
    }
}
