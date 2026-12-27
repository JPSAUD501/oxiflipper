// SPDX-License-Identifier: GPL-3.0-only

//! Reads JSON, one token at a time. Where it is and the lists and objects that are open are in a list of the library, so a
//! text of any length and any depth takes no more than its values.

use crate::change::Change;
use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::Shape;
use crate::number::{self, Digits};
use crate::object::ARRAY_HEAD;
use crate::text::Skipped;
use crate::value::{Kind, Value};
use crate::word::Word;

/// The elements of that list: the text, the byte that is next, what may come there, and the value. Then a list or an object
/// and the key for its next value, from the outermost one to the innermost.
const TEXT: usize = ARRAY_HEAD;
const AT: usize = ARRAY_HEAD + 1;
const EXPECTS: usize = ARRAY_HEAD + 2;
const VALUE: usize = ARRAY_HEAD + 3;
const OPEN: usize = 4;

// What may come next.
const A_VALUE: i32 = 0;
const A_VALUE_OR_END: i32 = 1;
const A_KEY: i32 = 2;
const A_KEY_OR_END: i32 = 3;
const A_COLON: i32 = 4;
const A_COMMA_OR_END: i32 = 5;

/// The most bytes that a number has here. Nobody writes as many.
const LONGEST: usize = 1024;

/// How many bytes the number takes that a text starts with, or 0.
fn number_size(text: &[u8]) -> usize {
    let digits = |from: usize| text.iter().skip(from).take_while(|byte| byte.is_ascii_digit()).count();
    let has = |at: usize, letters: &[u8]| text.get(at).is_some_and(|byte| letters.contains(byte));
    let start = has(0, b"-") as usize;
    let whole = digits(start);
    if whole == 0 || whole > 1 && has(start, b"0") {
        return 0;
    }
    let mut end = start + whole;
    for (mark, signs) in [(&b"."[..], &b""[..]), (b"eE", b"+-")] {
        if has(end, mark) {
            let from = end + 1 + has(end + 1, signs) as usize;
            let count = digits(from);
            if count == 0 {
                return 0;
            }
            end = from + count;
        }
    }
    end
}

impl Machine<'_> {
    /// Reads all of it. It gives nothing, or the place of what is wrong, as a unit of the text.
    pub fn parse_json(&mut self, state: Value) -> Result<Value, Raised> {
        let Some(list) = self.block_of(state, Shape::Array).filter(|_| self.array_length(state) >= Some(OPEN)) else {
            return Err(self.unknown(Value::UNDEFINED, Fault::WrongObject));
        };
        loop {
            if let Some(end) = self.parse_token(list)? {
                return Ok(end);
            }
            self.memory.task.start_over()?;
        }
    }

    fn parse_token(&mut self, list: u16) -> Result<Option<Value>, Raised> {
        let state = Value::block(list);
        let [text, at, expects] = [TEXT, AT, EXPECTS].map(|index| self.memory.get(list, index));
        let expects = expects.as_int().unwrap_or(0);
        let at = self.skip(text, at.as_int().unwrap_or(0) as usize, Skipped::Blanks)?;
        let length = self.array_length(state).unwrap_or(0);
        let last = length.checked_sub(2).filter(|last| *last >= OPEN);
        let around = last.map_or(Value::EMPTY, |last| self.memory.get(list, ARRAY_HEAD + last));
        let is_list = self.kind(around) == Kind::Array;
        let rest = self.text(text).and_then(|text| text.get(at..)).unwrap_or_default();
        let first = rest.first().copied().unwrap_or(0);
        let end = if is_list { b']' } else { b'}' };

        let (next, expects) = match (expects, first) {
            (A_COLON, b':') => (at + 1, A_VALUE),
            (A_COMMA_OR_END, b',') if last.is_some() => (at + 1, if is_list { A_VALUE } else { A_KEY }),
            (A_COMMA_OR_END | A_VALUE_OR_END | A_KEY_OR_END, _) if last.is_some() && first == end => {
                let last = last.unwrap_or(OPEN);
                self.memory.set(list, 0, Value::int(last as i32));
                for index in 0..2 {
                    self.memory.set(list, ARRAY_HEAD + last + index, Value::EMPTY);
                }
                (at + 1, A_COMMA_OR_END)
            }
            (A_COMMA_OR_END, _) if last.is_none() && rest.is_empty() => return Ok(Some(Value::UNDEFINED)),
            (A_KEY | A_KEY_OR_END, b'"') => {
                let changed = self.change(Change::Unquote, text, at + 1)?;
                if changed.is_wrong {
                    return self.wrong_json(text, changed.end);
                }
                let key = self.key_in(changed.value);
                self.memory.set(list, ARRAY_HEAD + length - 1, key);
                (changed.end + 1, A_COLON)
            }
            (A_VALUE | A_VALUE_OR_END, b'[' | b'{') => {
                self.grow_array(list, length + 2)?;
                let value = match first {
                    b'[' => self.new_array()?,
                    _ => self.new_object(Value::prototype(Word::Object))?,
                };
                self.put_json(list, last, value)?;
                self.memory.set(list, 0, Value::int(length as i32 + 2));
                self.memory.set(list, ARRAY_HEAD + length, value);
                self.memory.set(list, ARRAY_HEAD + length + 1, Value::EMPTY);
                (at + 1, if first == b'[' { A_VALUE_OR_END } else { A_KEY_OR_END })
            }
            (A_VALUE | A_VALUE_OR_END, _) => {
                let word = [Word::True, Word::False, Word::Null];
                let word = word.into_iter().find(|word| rest.starts_with(word.text().as_bytes()));
                let (value, next) = if first == b'"' {
                    let changed = self.change(Change::Unquote, text, at + 1)?;
                    if changed.is_wrong {
                        return self.wrong_json(text, changed.end);
                    }
                    (changed.value, changed.end + 1)
                } else if let Some(word) = word {
                    let value = match word {
                        Word::True => Value::TRUE,
                        Word::False => Value::FALSE,
                        _ => Value::NULL,
                    };
                    (value, at + word.text().len())
                } else {
                    let digits = rest.get(..LONGEST).unwrap_or(rest);
                    let size = number_size(digits);
                    self.memory.add_work(Digits::WORK);
                    if size == LONGEST {
                        return Err(self.memory.raise(Fault::TooLarge));
                    }
                    if size == 0 {
                        return self.wrong_json(text, at);
                    }
                    let number = number::of_text(digits.get(..size).unwrap_or_default());
                    (self.new_number(number)?, at + size)
                };
                self.put_json(list, last, value)?;
                (next, A_COMMA_OR_END)
            }
            _ => return self.wrong_json(text, at),
        };
        self.memory.set(list, AT, Value::int(next as i32));
        self.memory.set(list, EXPECTS, Value::int(expects));
        Ok(None)
    }

    fn wrong_json(&mut self, text: Value, at: usize) -> Result<Option<Value>, Raised> {
        self.unit_of(text, at).map(|unit| Some(Value::int(unit as i32)))
    }

    /// Puts a value where it belongs. It is the last thing of a step that can give up.
    fn put_json(&mut self, list: u16, last: Option<usize>, value: Value) -> Result<(), Raised> {
        let Some(last) = last else {
            self.memory.set(list, VALUE, value);
            return Ok(());
        };
        let [around, key] = [0, 1].map(|index| self.memory.get(list, ARRAY_HEAD + last + index));
        match self.kind(around) {
            Kind::Array => {
                let (array, length) = (around.as_block().unwrap_or_default(), self.array_length(around).unwrap_or(0));
                self.grow_array(array, length + 1)?;
                self.memory.set(array, ARRAY_HEAD + length, value);
                self.memory.set(array, 0, Value::int(length as i32 + 1));
                Ok(())
            }
            // It is new, so nothing above it or on it has a say in this.
            _ => {
                let object = around.as_block().unwrap_or_default();
                match self.find_field(object, key)? {
                    Some(place) => self.memory.set(object, place, value),
                    None => self.add_field(object, key, value)?,
                }
                Ok(())
            }
        }
    }
}
