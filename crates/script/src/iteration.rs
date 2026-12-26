// SPDX-License-Identifier: GPL-3.0-only

//! What a loop, a pattern and `...` go over.
//!
//! An iterator has two words on the stack. For a list or a text that nobody changed the iterator of, that is the thing
//! itself and how far it came, and the machine does the rest. For anything else it is a list that the
//! [library](crate::library) made, with the iterator and its `next`, and the trap that was there before. As long as the
//! script does something with a value of it, those two are the innermost trap, so an error closes the iterator on its way.
//! While the iterator itself is asked, they are none. One that has ended has `undefined` in the first word.

use crate::code::Step;
use crate::fault::{Fault, Missing, Raised};
use crate::library::Part;
use crate::machine::{Call, DROPS, Machine, OPENS, STEPS, TRAP};
use crate::object::Found;
use crate::value::{Kind, Tag, Value};
use crate::word::Word;

/// The functions of the library that the machine calls, in the order in which their files have them. What each one does is
/// said there.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Help {
    Open,
    Step,
    Others,
    Gather,
    Close,
    Quit,
    Forward,
    Fields,
    FieldsBut,
    Letters,
    Values,
    Keys,
    Entries,
    // These are in `streams.js`.
    OpenAsync,
    StepAsync,
    Result,
    CloseAsync,
    QuitAsync,
    Ask,
    // And these are in `promises.js`. Behind them that has the four that `streams.js` calls.
    Launch,
    Top,
    Promised,
    Settled,
}

// The first ones of the second and of the third file.
const OPEN_ASYNC: usize = Help::OpenAsync as usize;
const LAUNCH: usize = Help::Launch as usize;

/// What the two words of an iterator are.
enum Pair {
    Ended,
    /// A list or a text, and the place of the next element or unit.
    Listed(Value, usize),
    /// What the library made for it.
    Open(Value),
}

/// What no iterator gives.
const END: Value = Value::native(Word::End);

impl Machine<'_> {
    /// One of the functions that the machine calls. The step gives up when it takes the file to have it.
    pub fn help(&mut self, help: Help) -> Result<Value, Raised> {
        self.help_at(help as usize)
    }

    pub fn help_at(&mut self, place: usize) -> Result<Value, Raised> {
        let (part, first) = match place {
            LAUNCH.. => (Part::Promises, LAUNCH),
            OPEN_ASYNC.. => (Part::Streams, OPEN_ASYNC),
            _ => (Part::Iteration, 0),
        };
        let index = place - first;
        match self.memory.root(part.root()).tag() {
            Tag::Function(file) => Ok(self.top_value(file.unit, index)),
            Tag::Empty if !self.memory.task.is_whole() => Err(self.lacks(part)),
            _ => Err(self.unknown(Value::UNDEFINED, Fault::Unsupported(Missing::NotYet))),
        }
    }

    /// Has the next step call one of them with so many values that are on the stack.
    pub fn call_help(&mut self, help: Help, count: usize, flags: i32) -> Result<(), Raised> {
        let function = self.help(help)?;
        self.memory.add_work(count / 4);
        for _ in 0..2 {
            self.memory.push(Value::UNDEFINED);
        }
        for index in 0..count {
            self.set_below(index, self.below(index + 2));
        }
        self.set_below(count, function);
        self.set_below(count + 1, Value::UNDEFINED);
        self.next = Some(Call { count, flags });
        Ok(())
    }

    /// Whether a value is a list or a text whose iterator is the one of the engine.
    pub fn is_listed(&self, value: Value) -> Result<bool, Raised> {
        let kind = match self.kind(value) {
            Kind::Array => Word::Array,
            Kind::Text => Word::ToText,
            _ => return Ok(false),
        };
        Ok(self.find(value, Value::symbol(Word::Iterator))? == Found::Member(Value::prototype(kind)))
    }

    /// The value on the stack becomes the two words.
    pub fn iterate(&mut self, is_async: bool) -> Result<(), Raised> {
        if !is_async && self.is_listed(self.below(0))? {
            self.memory.push(Value::handle(0));
            return Ok(());
        }
        self.call_help(if is_async { Help::OpenAsync } else { Help::Open }, 1, OPENS)
    }

    pub fn opened_iterator(&mut self, record: Value) {
        self.memory.push(record);
        self.memory.push(self.memory.stack(self.frame + TRAP));
        self.arm(self.memory.depth - 2);
    }

    fn arm(&mut self, at: usize) {
        self.set_trap(Value::int((at - self.frame) as i32));
    }

    fn disarm(&mut self, at: usize) {
        self.set_trap(self.memory.stack(at + 1));
    }

    fn pair(&self, at: usize) -> Pair {
        let (first, second) = (self.memory.stack(at), self.memory.stack(at + 1));
        match second.tag() {
            _ if first == Value::UNDEFINED => Pair::Ended,
            Tag::Handle(index) => Pair::Listed(first, index as usize),
            _ => Pair::Open(first),
        }
    }

    /// The step at `start` asks the iterator that has so many values above it.
    pub fn advance(&mut self, step: Step, start: usize, above: usize) -> Result<(), Raised> {
        // What an `async` one gave, before and after it was waited for.
        if step == Step::NextResult {
            self.pc = start;
            return self.call_help(Help::Result, 1, STEPS);
        }
        let at = self.memory.depth - above - 2;
        match self.pair(at) {
            Pair::Open(record) => {
                self.memory.push(record);
                match step {
                    Step::NextPromise => self.call_help(Help::StepAsync, 1, 0)?,
                    _ => {
                        self.call_help(if step == Step::Others { Help::Others } else { Help::Step }, 1, STEPS)?;
                        self.pc = start;
                    }
                }
                self.disarm(at);
            }
            Pair::Listed(list, index) if step == Step::Others => {
                if self.kind(list) == Kind::Text {
                    self.memory.push(list);
                    self.memory.push(Value::int(index as i32));
                    self.call_help(Help::Others, 2, STEPS)?;
                    self.pc = start;
                    return Ok(());
                }
                let length = self.array_length(list).unwrap_or(0);
                let others = self.new_array_from(list.as_block().unwrap_or_default(), index.min(length)..length)?;
                self.end_pair(at);
                self.memory.push(others);
            }
            Pair::Listed(list, index) => match self.listed(list, index)? {
                Some((value, next)) => {
                    self.memory.set_stack(at + 1, Value::handle(next as u32));
                    self.put(value, list);
                }
                None => {
                    self.end_pair(at);
                    self.miss(step, start);
                }
            },
            Pair::Ended if step == Step::Others => {
                let others = self.new_array()?;
                self.memory.push(others);
            }
            Pair::Ended => self.miss(step, start),
        }
        Ok(())
    }

    /// The element or the letter of a list or a text at a place, and the place of the next one.
    fn listed(&mut self, list: Value, index: usize) -> Result<Option<(Value, usize)>, Raised> {
        if let Some(length) = self.array_length(list) {
            return Ok((index < length).then(|| (self.found_at(list, index), index + 1)));
        }
        let Some(first) = self.unit_at(list, index)? else { return Ok(None) };
        let is_pair = matches!(first, 0xd800..0xdc00) && matches!(self.unit_at(list, index + 1)?, Some(0xdc00..0xe000));
        let next = index + 1 + is_pair as usize;
        Ok(Some((self.cut(list, index..next)?, next)))
    }

    fn end_pair(&mut self, at: usize) {
        self.memory.set_stack(at, Value::UNDEFINED);
    }

    /// There is nothing left for the step at `start`.
    fn miss(&mut self, step: Step, start: usize) {
        match step {
            Step::Next | Step::NextResult => self.pc = self.memory.code_half(start + 1) as usize,
            _ => self.memory.push(Value::UNDEFINED),
        }
    }

    /// The step that the script stands at has its answer.
    pub fn stepped(&mut self, value: Value) {
        let start = self.pc;
        let step = Step::from_byte(self.memory.code_byte(start));
        let above = match step {
            Step::Element | Step::Others => self.memory.code_byte(start + 1) as usize,
            _ => 0,
        };
        let at = self.memory.depth - above - 2;
        self.pc = start + 1 + step.size();
        if value == END {
            self.end_pair(at);
            return self.miss(step, start);
        }
        match step {
            Step::Others => self.end_pair(at),
            _ => self.arm(at),
        }
        self.memory.push(value);
    }

    /// Nobody wants more of the iterator on the stack. For an `async` one, there is what to wait for in its place.
    pub fn close_iterator(&mut self, is_async: bool) -> Result<(), Raised> {
        if let Pair::Open(_) = self.pair(self.memory.depth - 2) {
            let before = self.memory.pop();
            let (help, flags) = if is_async { (Help::CloseAsync, 0) } else { (Help::Close, DROPS) };
            self.call_help(help, 1, flags)?;
            self.set_trap(before);
            return Ok(());
        }
        self.memory.depth -= 2;
        if is_async {
            self.memory.push(END);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;
    use std::{format, fs, path::Path, string::String};

    use super::Help;

    /// The machine finds them by their place.
    #[test]
    fn the_files_have_the_functions_in_this_order() {
        let mut names = Vec::new();
        for file in ["iteration.js", "streams.js", "promises.js"] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("library").join(file);
            let text = fs::read_to_string(path).expect("a part is a text");
            let list = text.lines().find_map(|line| line.strip_prefix("var ")?.strip_suffix(';')).unwrap_or_default();
            for name in list.split(", ") {
                assert!(text.contains(&format!("\nfunction {name}(")), "{name}");
                names.push(String::from(name));
            }
        }
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("library/streams.js");
        let text = fs::read_to_string(path).expect("a part is a text");
        let shared = names.split_off(Help::Settled as usize + 1);
        for (index, name) in shared.iter().enumerate() {
            let line = format!("\nconst {name} = $help({});", Help::Settled as usize + 1 + index);
            assert!(text.contains(&line), "{line}");
        }
        let all = [
            Help::Open,
            Help::Step,
            Help::Others,
            Help::Gather,
            Help::Close,
            Help::Quit,
            Help::Forward,
            Help::Fields,
            Help::FieldsBut,
            Help::Letters,
            Help::Values,
            Help::Keys,
            Help::Entries,
            Help::OpenAsync,
            Help::StepAsync,
            Help::Result,
            Help::CloseAsync,
            Help::QuitAsync,
            Help::Ask,
            Help::Launch,
            Help::Top,
            Help::Promised,
            Help::Settled,
        ];
        let wanted = all.map(|help| format!("{help:?}").to_lowercase());
        let names: Vec<_> = names.iter().map(|name| name.to_lowercase()).collect();
        assert_eq!(names, wanted);
    }
}
