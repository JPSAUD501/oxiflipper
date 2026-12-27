// SPDX-License-Identifier: GPL-3.0-only

//! The methods that are written in JavaScript, in files of our own beside the engine.
//!
//! The runner knows no name of them. When a list has no field that a script asks for, it asks the host for the file with the
//! methods of lists, and begins the step again once that is there. So a method costs the runner nothing, and a script only
//! what it uses: the code of a part, in its block. What the file has at its top are the methods, and what is `const` there
//! is for the file itself. Three of the files are for the engine as much as for the script: see
//! [`Help`](crate::iteration::Help).
//!
//! Code has no address in it. So these files are [compiled](compile) on a computer, by the same reader, and the device only
//! copies them from the card.

use crate::code::FILE_NAME;
use crate::fault::{Fault, Raised};
use crate::language::JavaScript;
use crate::machine::Machine;
use crate::memory::{Memory, Root};
use crate::reader::{File, Reading, Wrong};
use crate::script::prepare;
use crate::value::{Spot, Tag, Value};
use crate::word::Word;

/// A part of the library, which is one file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// What a list can do.
    Lists,
    /// What a text can do.
    Texts,
    /// What `Object` has.
    Objects,
    /// What goes over anything but a list or a text, and `yield*`.
    Iteration,
    /// `Promise`, and what `async` functions are made of.
    Promises,
    /// What `async` generators and `for await` are made of, over the ones before.
    Streams,
    /// `RegExp`, and what a text does with one.
    Expressions,
    /// What `Math` has beside the part that is always there.
    Math,
    /// `Date`.
    Dates,
    /// The texts that only `Date` takes, and not the standard.
    Written,
}

impl Part {
    pub const ALL: [Self; 10] = [
        Self::Lists,
        Self::Texts,
        Self::Objects,
        Self::Iteration,
        Self::Promises,
        Self::Streams,
        Self::Expressions,
        Self::Math,
        Self::Dates,
        Self::Written,
    ];

    /// The name of its file.
    pub fn file(self) -> &'static str {
        match self {
            Self::Lists => "lists.js",
            Self::Texts => "texts.js",
            Self::Objects => "objects.js",
            Self::Iteration => "iteration.js",
            Self::Promises => "promises.js",
            Self::Streams => "streams.js",
            Self::Expressions => "expressions.js",
            Self::Math => "math.js",
            Self::Dates => "dates.js",
            Self::Written => "written.js",
        }
    }

    /// `undefined` when there is no such file, [`Value::EMPTY`] when nobody needed it yet, and then the function that the
    /// file is.
    pub(crate) fn root(self) -> Root {
        match self {
            Self::Lists => Root::Lists,
            Self::Texts => Root::Texts,
            Self::Objects => Root::Objects,
            Self::Iteration => Root::Iteration,
            Self::Promises => Root::Promises,
            Self::Streams => Root::Streams,
            Self::Expressions => Root::Expressions,
            Self::Math => Root::Math,
            Self::Dates => Root::Dates,
            Self::Written => Root::Written,
        }
    }
}

/// Turns the text of a part into the code that a script [takes](crate::Script::room_for_part), in a block that is large
/// enough for it. If it cannot be read, this says why, and in which line.
pub fn compile<'m>(
    part: Part,
    source: &[u8],
    block: &'m mut [u8],
    scratch: &mut [u8],
) -> Result<&'m [u8], (Fault, u32)> {
    let no_room = (Fault::Memory, 0);
    prepare(block).map_err(|fault| (fault, 0))?;
    let mut file = File::<JavaScript>::open(block, part.file().as_bytes(), scratch, None).ok_or(no_room)?;
    file.leave_out_lines();
    loop {
        match file.read(u32::MAX) {
            Reading::Paused => {}
            Reading::Page(at) => file.give(source.get(at as usize..).unwrap_or_default()),
            Reading::Done => break,
        }
    }
    let memory = Memory::take_up(file.close()).ok_or(no_room)?;
    if let Some(Wrong { fault: Some(fault), line, .. }) = Wrong::read(&memory) {
        return Err((fault, line));
    }
    let unit = memory.root(Root::File).as_spot().ok_or(no_room)?.unit;
    let code = memory.span(memory.unit_block(unit));
    memory.put_down().get(code).ok_or(no_room)
}

impl Machine<'_> {
    /// A place for the code of a part, so many bytes.
    pub fn place_part(&mut self, size: usize) -> Result<&mut [u8], Fault> {
        let unit = self.attempt(|machine| {
            let unit = machine.memory.add_unit(size)?;
            machine.memory.set_root(Root::File, Value::text(Spot { unit, at: FILE_NAME }));
            Ok(unit)
        })?;
        self.memory.use_unit(self.unit);
        Ok(self.memory.bytes_mut(self.memory.unit_block(unit)))
    }

    /// Whether the host has the file.
    pub fn offer(&mut self, part: Part, is_there: bool) {
        self.memory.set_root(part.root(), if is_there { Value::EMPTY } else { Value::UNDEFINED });
        self.needs = None;
    }

    /// The method with a name, if there is one. The step gives up when it takes the file to know that.
    pub fn method(&mut self, part: Part, name: Value) -> Result<Option<Value>, Raised> {
        // The host asks for fields, and gets no methods: it cannot wait for a file.
        if name.as_int().is_some() || self.memory.task.is_whole() {
            return Ok(None);
        }
        match self.memory.root(part.root()).tag() {
            Tag::Function(file) => self.exported(file.unit, name),
            Tag::Empty => Err(self.lacks(part)),
            _ => Ok(None),
        }
    }

    /// The step begins again once this part is there.
    pub fn lacks(&mut self, part: Part) -> Raised {
        self.needs = Some(part);
        self.memory.raise(Fault::Busy)
    }

    /// The next name of a method of a part, from one on. The step gives up when it takes the file to know that.
    pub fn method_name(&mut self, part: Part, index: usize) -> Result<Option<Value>, Raised> {
        // It asks for the file if that is not there.
        self.method(part, Value::known(Word::Undefined))?;
        let file = self.memory.root(part.root()).as_spot();
        Ok(file.and_then(|file| self.exported_name(file.unit, index)))
    }

    /// Whether a file is a part of the library.
    pub fn is_library(&self, unit: u8) -> bool {
        Part::ALL.iter().any(|part| self.memory.root(part.root()).as_spot().is_some_and(|file| file.unit == unit))
    }

    /// Its code is there, and runs now, below the step that needs it. If it is not, that is an error there.
    pub fn start_part(&mut self, part: Part) {
        self.needs = None;
        let file = self.memory.root(Root::File);
        self.memory.set_root(Root::File, Value::UNDEFINED);
        if let Some(file) = file.as_spot() {
            let file = Value::function(file);
            self.memory.set_root(part.root(), file);
            self.enter_part(file);
        } else {
            self.start_throw(Fault::Changed);
        }
    }
}
