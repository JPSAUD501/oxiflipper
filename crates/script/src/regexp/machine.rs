// SPDX-License-Identifier: GPL-3.0-only

//! What the machine has for expressions: it lends their part the memory of the script. Everything here is for
//! `library/expressions.js`, which gives it only what it takes.

use super::*;
use crate::device::Code;
use crate::fault::Raised;
use crate::machine::Machine;
use crate::task::TURN;
use crate::value::Value;
use crate::word::Word;

/// The bytes of a new room.
const ROOM: usize = 64 * WORD;
const LONGEST_NAME: usize = 128;

impl Machine<'_> {
    /// - `$pattern(source, flags)`: its program as a list of bytes, or `null` when it makes no sense.
    /// - `$match(program, text, from, flags)`: the room as a list of numbers with the places from [`PLACES`] on, or `null`.
    /// - `$read(program, from, to)`: the bytes of a name as a text.
    pub fn call_expressions(&mut self, word: Word, this: usize, given: [Value; 4]) -> Result<Value, Raised> {
        let [first, text, from, flags] = given;
        if word == Word::Read {
            let mut name = [0; LONGEST_NAME];
            let [from, to] = [text, from].map(|place| place.as_int().unwrap_or(0) as usize);
            let bytes = self.bytes(first).get(from..to).unwrap_or_default();
            name.iter_mut().zip(bytes).for_each(|(place, byte)| *place = *byte);
            return self.new_text(name.get(..bytes.len()).unwrap_or_default());
        }
        let Some(part) = self.classes.expressions() else {
            self.needs_code = Some(Code::Expressions);
            return Err(self.memory.raise(Fault::Busy));
        };
        self.needs_code = None;
        let (act, text, program, flags) = match word {
            Word::Pattern => (part.read, first, Value::UNDEFINED, text),
            _ => (part.run, text, first, flags),
        };
        // The room stands in the place of `this`, where the next turn finds it.
        let Some(room) = self.memory.stack(this).as_block() else {
            let room = self.new_buffer(ROOM)?;
            if word == Word::Match {
                let (byte, is_second) = self.unit_place(text, from.as_int().unwrap_or(0) as usize)?;
                let start = [byte + if is_second { 2 } else { 0 }, from.as_int().unwrap_or(0) as usize];
                for (index, place) in start.into_iter().enumerate() {
                    set_word(self.memory.bytes_mut(room.as_block().unwrap_or_default()), FROM + index, place as u32);
                }
            }
            return self.start_over_in(this, room);
        };
        let most = TURN.saturating_sub(self.memory.work()).max(1);
        let mut left = most;
        let fixed = self.fixed_text(text);
        let program = program.as_block().map(|view| self.memory.get(view, 0)).and_then(Value::as_block);
        let program = program.map_or(0..0, |program| self.memory.span(program));
        let (letters, text_span) = (self.letters(text), self.text_span(text));
        let [bytes, program, words] = self.memory.three(text_span, program, self.memory.span(room));
        let work = Work { text: fixed.unwrap_or(bytes), letters, program, flags: flags.as_int().unwrap_or(0) as u8 };
        let progress = act(&work, words, &mut left);
        self.memory.add_work((most - left) as usize);
        match progress {
            Progress::Again => {
                self.memory.task.start_over()?;
                Ok(Value::NULL)
            }
            Progress::Full => {
                let old = self.memory.span(room);
                let new = self.new_buffer(2 * old.len())?;
                let to = self.memory.span(new.as_block().unwrap_or_default()).start;
                self.memory.copy(old, to)?;
                self.start_over_in(this, new)
            }
            Progress::Read(program) => {
                let start = self.memory.span(room).start;
                let new = self.new_buffer(program.len())?;
                let to = self.memory.span(new.as_block().unwrap_or_default()).start;
                self.memory.copy(start + program.start..start + program.end, to)?;
                self.view_all(new, Word::Uint8Array)
            }
            Progress::Found => self.view_all(Value::block(room), Word::Int32Array),
            Progress::Nothing | Progress::Wrong(Fault::Syntax) => Ok(Value::NULL),
            Progress::Wrong(fault) => Err(self.unknown(text, fault)),
        }
    }

    /// The step begins again, and works in this room from here on.
    fn start_over_in(&mut self, this: usize, room: Value) -> Result<Value, Raised> {
        self.memory.set_stack(this, room);
        self.memory.task.start_over()?;
        Ok(Value::NULL)
    }
}
