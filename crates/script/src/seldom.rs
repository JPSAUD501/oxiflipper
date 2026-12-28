// SPDX-License-Identifier: GPL-3.0-only

//! What the engine does in code for the chip, but only for few scripts: reading JSON, texts from bytes and
//! back, `DataView`, numbers with so many digits, and symbols that all files share. On the device it is a file of its own, which comes when a script first uses one of these.

use crate::builtin::Call;
#[cfg(doc)]
use crate::device::Code;
use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::Root;
use crate::number::{Count, Digits};
use crate::object::Symbol;
use crate::value::{Kind, Value};
use crate::word::Word;

impl Machine<'_> {
    /// Does what is of [`Code::Seldom`].
    pub fn call_seldom(&mut self, word: Word, call: Call) -> Result<Value, Raised> {
        match word {
            // `$change(text or bytes, how)`
            Word::Change => {
                let how = self.argument_of(call, 1).as_int().unwrap_or(0);
                self.change_for(self.argument_of(call, 0), how)
            }
            // `$seat(view, buffer)`
            Word::Seat => {
                let view = self.argument_of(call, 0);
                self.seat_all(view, self.argument_of(call, 1));
                Ok(view)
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
            _ => Err(self.memory.raise(Fault::NotCallable)),
        }
    }
}
