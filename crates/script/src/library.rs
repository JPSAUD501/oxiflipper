// SPDX-License-Identifier: GPL-3.0-only

//! The methods that are written in JavaScript, in files of our own beside the engine.
//!
//! The runner knows no name of them. When a list has no field that a script asks for, it asks the host for the file with the
//! methods of lists, and begins the step again once that is there. So a method costs the runner nothing, and a script only
//! what it uses: the code of a part, in its block. What the file has at its top are the methods, and what is `const` there
//! is for the file itself. Two of the files are for the engine as much as for the script: see
//! [`Help`](crate::iteration::Help).

use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::Root;
use crate::reader::Wrong;
use crate::value::{Tag, Value};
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
}

impl Part {
    pub const ALL: [Self; 5] = [Self::Lists, Self::Texts, Self::Objects, Self::Iteration, Self::Promises];

    /// The name of its file.
    pub fn file(self) -> &'static str {
        match self {
            Self::Lists => "lists.js",
            Self::Texts => "texts.js",
            Self::Objects => "objects.js",
            Self::Iteration => "iteration.js",
            Self::Promises => "promises.js",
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
        }
    }
}

impl Machine<'_> {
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

    /// The file was read, and runs now, below the step that needs it. If it could not be read, that is an error there.
    pub fn start_part(&mut self, part: Part) {
        self.needs = None;
        let wrong = Wrong::read(&self.memory).and_then(|wrong| wrong.fault);
        let file = self.memory.root(Root::File);
        self.memory.set_root(Root::File, Value::UNDEFINED);
        match (wrong, file.as_spot()) {
            (None, Some(file)) => {
                let file = Value::function(file);
                self.memory.set_root(part.root(), file);
                self.enter_part(file);
            }
            (wrong, _) => {
                self.memory.forget_wrong();
                self.start_throw(wrong.unwrap_or(Fault::Changed));
            }
        }
    }
}
