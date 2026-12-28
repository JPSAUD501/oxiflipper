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
use crate::device::Code;
use crate::fault::{Fault, Raised};
use crate::language::JavaScript;
use crate::machine::Machine;
use crate::memory::{Memory, Root};
use crate::reader::{File, Reading, Wrong};
use crate::script::prepare;
use crate::table::{Table, table};
use crate::value::{Spot, Tag, Value};
use crate::word::Word;

/// The parts of the library: each is one file, and has a root for the function that the file is.
macro_rules! parts {
    ($($(#[$what:meta])* $name:ident $file:literal)*) => {
        /// A part of the library, which is one file.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Part {
            $($(#[$what])* $name),*
        }

        impl Part {
            pub const ALL: [Self; PART_COUNT] = [$(Self::$name),*];

            /// The name of its file.
            pub fn file(self) -> &'static str {
                FILES.text(self as usize)
            }
        }

        static FILES: Table = table!($($file)*);
        pub(crate) const PART_COUNT: usize = [$($file),*].len();
    };
}

parts! {
    /// What a list can do.
    Lists "lists.js"
    /// What a text can do.
    Texts "texts.js"
    /// What `Object` has.
    Objects "objects.js"
    /// What goes over anything but a list or a text, and `yield*`.
    Iteration "iteration.js"
    /// `Promise`, and what `async` functions are made of.
    Promises "promises.js"
    /// What `async` generators and `for await` are made of, over the ones before.
    Streams "streams.js"
    /// `RegExp`, and what a text does with one.
    Expressions "expressions.js"
    /// What `Math` has beside the part that is always there.
    Math "math.js"
    /// `Date`.
    Dates "dates.js"
    /// The texts that only `Date` takes, and not the standard.
    Written "written.js"
    /// What a `Map` can do.
    Maps "maps.js"
    /// What a `Set` can do.
    Sets "sets.js"
    /// What `Map` has.
    Groups "groups.js"
    /// What a typed array can do.
    Views "views.js"
    /// What makes typed arrays has.
    ViewMakers "viewmakers.js"
    /// What a `DataView` can do.
    DataViews "dataviews.js"
    /// What `Number` has.
    Numbers "numbers.js"
    /// What `String` has.
    Letters "letters.js"
    /// `JSON`.
    Json "json.js"
    /// `TextEncoder`, `TextDecoder`, `btoa` and `atob`.
    Bytes "bytes.js"
    /// `encodeURIComponent` and its kin.
    Addresses "addresses.js"
    /// `structuredClone`.
    Clones "clones.js"
}

impl Part {
    /// The one with what the values of a kind can do, or an object of the engine that is like a prototype.
    pub(crate) fn of_prototype(kind: Word) -> Option<Self> {
        Some(match kind {
            Word::Array => Self::Lists,
            Word::ToText => Self::Texts,
            Word::MapType => Self::Maps,
            Word::SetType => Self::Sets,
            Word::TypedArray => Self::Views,
            Word::DataView => Self::DataViews,
            Word::Math => Self::Math,
            _ => return None,
        })
    }

    /// The one with what a function of the engine has.
    pub(crate) fn of_maker(kind: Word) -> Option<Self> {
        Some(match kind {
            Word::Object => Self::Objects,
            Word::MapType => Self::Groups,
            Word::TypedArray => Self::ViewMakers,
            Word::ToNumber => Self::Numbers,
            Word::ToText => Self::Letters,
            _ => return None,
        })
    }

    /// The one with something that a script finds without an object.
    pub(crate) fn of_global(name: Word) -> Option<Self> {
        Some(match name {
            Word::Date => Self::Dates,
            Word::RegExp => Self::Expressions,
            Word::Promise | Word::QueueMicrotask => Self::Promises,
            Word::Json => Self::Json,
            Word::TextEncoder | Word::TextDecoder | Word::Btoa | Word::Atob => Self::Bytes,
            Word::EncodeUriComponent | Word::EncodeUri | Word::DecodeUriComponent | Word::DecodeUri => Self::Addresses,
            Word::StructuredClone => Self::Clones,
            _ => return None,
        })
    }

    /// The one that goes on where a function of the engine stops: it puts into something new what that was made of, and
    /// writes the digits of a fraction.
    pub(crate) fn that_fills(maker: Word) -> Option<Self> {
        Some(match maker {
            Word::MapType | Word::WeakMap => Self::Maps,
            Word::SetType | Word::WeakSet => Self::Sets,
            Word::ToString => Self::Numbers,
            _ => Self::Views,
        })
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
        self.memory.set_part(part, if is_there { Value::EMPTY } else { Value::UNDEFINED });
        self.needs = None;
    }

    /// The method with a name, if there is one. The step gives up when it takes the file to know that.
    pub fn method(&mut self, part: Part, name: Value) -> Result<Option<Value>, Raised> {
        // The host asks for fields, and gets no methods: it cannot wait for a file.
        if name.as_int().is_some() || self.memory.task.is_whole() {
            return Ok(None);
        }
        // No function of JavaScript can have this name.
        let name = if name == Value::known(Word::With) { Value::known(Word::LibraryWith) } else { name };
        match self.memory.part(part).tag() {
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

    /// The step begins again once this code is there.
    pub fn lacks_code(&mut self, code: Code) -> Raised {
        self.needs_code = Some(code);
        self.memory.raise(Fault::Busy)
    }

    /// The next name of a method of a part, from one on. The step gives up when it takes the file to know that.
    pub fn method_name(&mut self, part: Part, index: usize) -> Result<Option<Value>, Raised> {
        // It asks for the file if that is not there.
        self.method(part, Value::known(Word::Undefined))?;
        let file = self.memory.part(part).as_spot();
        let name = file.and_then(|file| self.exported_name(file.unit, index));
        Ok(name.map(|name| match name.tag() {
            Tag::Known(Word::LibraryWith) => Value::known(Word::With),
            Tag::Known(word) if word.is_of_the_library() => Value::UNDEFINED,
            _ => name,
        }))
    }

    /// Whether a file is a part of the library.
    pub fn is_library(&self, unit: u8) -> bool {
        Part::ALL.iter().any(|part| self.memory.part(*part).as_spot().is_some_and(|file| file.unit == unit))
    }

    /// Its code is there, and runs now, below the step that needs it. If it is not, that is an error there.
    pub fn start_part(&mut self, part: Part) {
        self.needs = None;
        let file = self.memory.root(Root::File);
        self.memory.set_root(Root::File, Value::UNDEFINED);
        if let Some(file) = file.as_spot() {
            let file = Value::function(file);
            self.memory.set_part(part, file);
            self.enter_part(file);
        } else {
            self.start_throw(Fault::Changed);
        }
    }
}
