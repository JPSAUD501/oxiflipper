// SPDX-License-Identifier: GPL-3.0-only

//! What a file is turned into: one byte for each step, and what the step needs after it, for a machine with a stack.
//!
//! A name or a text is in the code once, where it was first met, and every other step points there. So the code needs
//! nothing beside it, and two names of a file are the same exactly when they are in the same place.
//!
//! ```text
//! | the names at the top, how many others see | the name of the file | the code, with every function where it stands |
//! ```

use crate::fault::{Fault, Raised};
use crate::memory::{Memory, UNIT_HEAD};
use crate::text::{COMPARED, Letters, bytes_of};
use crate::value::{Spot, Value};
use crate::word::Word;

macro_rules! steps {
    ($($(#[$note:meta])* $name:ident $size:literal $takes:literal $gives:literal)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub(crate) enum Step {
            $($(#[$note])* $name),*
        }

        /// The number of each step.
        #[expect(non_upper_case_globals)]
        mod byte {
            $(pub const $name: u8 = super::Step::$name as u8;)*
        }

        const SIZES: &[u8] = &[$($size),*];

        impl Step {
            pub fn from_byte(byte: u8) -> Self {
                match byte {
                    $(byte::$name => Self::$name,)*
                    _ => Self::End,
                }
            }
        }

        /// How many values each step takes off the stack, and how many it puts there.
        #[cfg(test)]
        const HEIGHTS: &[(u8, u8)] = &[$(($takes, $gives)),*];
    };
}

// The steps of the whole language: the bytes after the step, the values that it takes and those that it gives when the
// code goes on behind it. What `check.rs` says is where the others go on, and what an operand adds to these numbers. The
// reader writes none that the machine does not have.
steps! {
    /// The end of a file.
    End 0 0 0
    /// A text, which the machine steps over: the text before it with the same hash, how long it is, and its bytes.
    Text 4 0 0
    /// The same for one that has [letters](crate::text::Letters) outside of ASCII, and for one that is bytes.
    WideText 4 0 0
    RawText 4 0 0
    /// The code from here on is so many lines further down.
    Line 1 0 0
    /// The same, for more lines than a byte can say.
    Lines 4 0 0
    /// The start of a function: how many parameters it has, how many names of its own in its frame, what it is (see
    /// [`Function`]), its `length`, and its name.
    Body 6 0 0
    /// How many names are at the top of a file. Each follows, with whether it is constant.
    Names 2 0 1
    /// Hides one name of the older files that is at the top of this one too. How many are left is on the stack.
    Publish 0 1 0
    /// The file is a module: its first [`Step::Link`], and whether it waits at the top.
    Module 3 0 0
    /// What a module takes from another file or gives to others, for whoever joins them: what it does (see [`Link`]), the
    /// next one of the file, the other file, the name there, the name that others see, and which name at the top it is.
    Link 11 0 0

    Undefined 0 0 1
    Null 0 0 1
    True 0 0 1
    False 0 0 1
    This 0 0 1
    Byte 1 0 1
    Whole 4 0 1
    Float 8 0 1
    Literal 2 0 1
    /// No value: a hole in a list, or a class without a parent.
    Nothing 0 0 1

    /// A name in the frame.
    Local 1 0 1
    SetLocal 1 1 1
    Argument 1 0 1
    SetArgument 1 1 1
    /// A name that lives longer than its function: so many scopes up, and which one there.
    Outer 3 0 1
    SetOuter 3 1 1
    /// A name at the top of the file, which is an error as long as it has no value.
    File 2 0 1
    SetFile 2 1 1
    /// Gives it its first value.
    InitFile 2 1 1
    /// A name that this file does not have.
    Global 2 0 1
    SetGlobal 2 1 1
    TypeofGlobal 2 0 1
    /// A name at the top of a file whose names go to an object. It is `undefined` there until it is written.
    Declare 2 0 0
    /// A name of another file.
    Import 2 0 1
    /// Everything that a file exports, as an object.
    ImportAll 2 0 1
    /// The function that runs.
    Itself 0 0 1
    /// A name in the frame has no value yet.
    Blank 1 0 0
    /// The value of this name was read. It is an error if there is none yet.
    Check 2 1 1
    /// This name is written, and cannot be.
    Constant 2 1 1

    /// Makes a scope for so many names.
    Enter 2 0 0
    /// Leaves so many scopes.
    Leave 1 0 0
    /// The next turn of a loop has names of its own.
    Renew 0 0 0
    /// Goes to this place when the argument was given.
    Given 3 0 0
    /// A list of the arguments from this one on.
    Rest 1 0 1
    /// Jumps and keeps the value, or drops it when it is `undefined`.
    Defined 2 1 0
    /// The value is taken apart. It is an error if it is `null` or `undefined`.
    Some 0 1 1
    /// The value that has so many above it, once more.
    Reach 1 1 2

    Get 2 1 1
    /// The object stays below the value of its field, for the step that writes it back.
    GetKeep 2 1 2
    Set 2 2 1
    /// The field, with its object below as `this`.
    Method 2 1 2
    Index 0 2 1
    IndexKeep 0 2 3
    SetIndex 0 3 1
    MethodIndex 0 2 2
    Delete 0 2 1
    /// A key of its own for a `#name`.
    PrivateKey 2 0 1
    GetPrivate 0 2 1
    GetPrivateKeep 0 2 3
    SetPrivate 0 3 1
    /// It is what [`Step::ClassMethod`] says, or 0 for a value.
    AddPrivate 1 3 1
    MethodPrivate 0 2 2
    HasPrivate 0 2 1
    GetSuper 0 1 1
    SetSuper 0 2 1
    MethodSuper 0 1 2
    /// `++` and `--`. See [`Count`].
    Count 1 1 2

    Plus 0 1 1
    Negate 0 1 1
    Not 0 1 1
    BitNot 0 1 1
    Typeof 0 1 1
    Void 0 1 1

    Multiply 0 2 1
    Divide 0 2 1
    Remainder 0 2 1
    Add 0 2 1
    Subtract 0 2 1
    ShiftLeft 0 2 1
    ShiftRight 0 2 1
    ShiftRightZero 0 2 1
    Less 0 2 1
    LessEqual 0 2 1
    Greater 0 2 1
    GreaterEqual 0 2 1
    Equal 0 2 1
    NotEqual 0 2 1
    LooseEqual 0 2 1
    LooseNotEqual 0 2 1
    BitAnd 0 2 1
    BitXor 0 2 1
    BitOr 0 2 1
    Power 0 2 1
    In 0 2 1
    InstanceOf 0 2 1

    Jump 2 0 0
    JumpUnless 2 1 0
    /// Jumps and keeps the value when it is false, and drops it otherwise.
    And 2 1 0
    Or 2 1 0
    /// The same when it is neither `null` nor `undefined`.
    Nullish 2 1 0
    /// `?.`: jumps with `undefined` in the place of a value that is `null` or `undefined`.
    Optional 2 1 1
    /// The same for a function with its `this` below.
    OptionalCall 2 2 2

    /// Puts `undefined` below the function, as its `this`.
    Under 0 1 2
    /// With so many arguments.
    Call 1 2 1
    /// With the arguments in a list.
    CallAll 0 3 1
    /// Puts so many values in a list.
    Gather 1 0 1
    New 1 1 1
    NewAll 0 2 1
    SuperCall 1 0 1
    SuperCallAll 0 1 1
    NewTarget 0 0 1
    ImportMeta 0 0 1
    ImportCall 0 1 1
    Return 0 1 0
    /// A function whose code follows, up to this place.
    Function 2 0 1
    /// The same, with the `this` of where it is made.
    Arrow 2 0 1
    /// A function whose code is at this place.
    Closure 2 0 1

    Array 0 0 1
    /// [`Step::Nothing`] leaves a hole.
    Append 0 2 1
    /// Every value that an iterator gives.
    AppendAll 0 2 1
    Object 0 0 1
    Field 2 2 1
    FieldIndex 0 3 1
    /// `__proto__: ...`
    Proto 0 2 1
    /// The function on the top is a method of the object below it, which is where its `super` starts.
    Home 0 2 2
    Getter 2 2 1
    GetterIndex 0 3 1
    Setter 2 2 1
    SetterIndex 0 3 1
    /// Every field of another object.
    Fields 0 2 1
    /// An object without so many of its keys, which are on the stack above it.
    FieldsBut 1 1 1
    /// Its text, and its flags.
    Regex 4 0 1
    /// Joins so many values as texts.
    Join 1 0 1
    /// The texts of a tagged template, which are a list in the code. It is the same list each time.
    Tagged 2 0 1
    /// That list, which the machine steps over: how many there are, and for each one what it means, if anything, and how it
    /// is written.
    Texts 1 0 0

    /// The parent and the constructor become the class and its prototype.
    Class 0 2 2
    /// Its name, and what it is: [`METHOD`], [`GETTER`] or [`SETTER`]. The function has the object below it as its home.
    ClassMethod 3 2 1
    ClassMethodIndex 1 3 1
    /// The function that makes the fields of each new object.
    ClassFields 0 2 1

    /// Puts where to go on above the object whose keys are walked.
    Walk 0 1 2
    /// The next key, or a jump when there is none.
    NextKey 2 2 3
    /// The iterator of a value and what it takes to go on. It is an `async` one or not. An error that passes them closes
    /// the iterator.
    Iterate 1 1 2
    /// The next value, or a jump when there is none. An iterator that has ended is not closed any more.
    Next 2 2 3
    /// The next value, or `undefined` when there is none, with so many values above the iterator.
    Element 1 2 3
    /// A list of all that are left, in the same way.
    Others 1 2 3
    /// What an `async` iterator gave, before and after waiting for it.
    NextPromise 0 2 3
    NextResult 2 3 3
    CloseIterator 0 2 0
    /// The same for an `async` one. It gives what to wait for, and after that this is what came of it.
    CloseAsync 0 2 1
    Closed 0 1 0

    /// The call gives its generator or its promise, and what follows belongs to that. In a generator the parameters have
    /// their values by then, and it stands still.
    Start 0 0 0
    Yield 0 1 1
    YieldAll 0 1 1
    Await 0 1 1

    Throw 0 1 0
    /// From here on an error goes on at this place, with its value on the stack.
    Try 2 0 0
    EndTry 0 0 0
    /// Goes to a `finally`, which goes back behind this step.
    Aside 2 0 0
    Back 0 1 0
    /// A `break`, a `continue` or a `return` that stands where none can. It is an error when it is reached.
    Misplaced 1 0 0

    Drop 0 1 0
    Copy 0 1 2
    Swap 0 2 2
    /// The value on the top goes below the two others.
    Turn 0 3 3
    /// The value of a statement, which is the value of the file when it is the last one.
    Result 0 1 0
    Clear 0 0 0
}

/// The bytes of a [`Step::Text`] before the text.
pub(crate) const TEXT_HEAD: usize = 5;
/// The bytes of a [`Step::Names`] before the names, and those of each: the name, and whether it is constant or hidden.
pub(crate) const NAMES_HEAD: usize = 3;
pub(crate) const NAME: usize = 3;
pub(crate) const IS_CONSTANT: u8 = 1;
pub(crate) const IS_HIDDEN: u8 = 2;

impl Step {
    /// The bytes after the step, without those of a text or of the names of a file.
    pub fn size(self) -> usize {
        SIZES.get(self as usize).map_or(0, |size| *size as usize)
    }

    /// The bytes that come after those, by the two halves behind the step.
    pub fn tail(self, first: u16, second: u16) -> usize {
        match self {
            Self::Text | Self::WideText | Self::RawText => second as usize,
            Self::Names => first as usize * NAME,
            Self::Texts => (first & 0xff) as usize * 4,
            _ => 0,
        }
    }

    #[cfg(test)]
    pub fn heights(self) -> (usize, usize) {
        let (takes, gives) = HEIGHTS[self as usize];
        (takes as usize, gives as usize)
    }
}

// What a method is.
pub(crate) const METHOD: u8 = 1;
pub(crate) const GETTER: u8 = 2;
pub(crate) const SETTER: u8 = 3;

/// What a function is, in its [`Step::Body`].
pub(crate) struct Function;

impl Function {
    pub const ASYNC: u8 = 1;
    pub const GENERATOR: u8 = 2;
    /// It has no `new`.
    pub const METHOD: u8 = 4;
    /// It has nothing but `new`.
    pub const CONSTRUCTOR: u8 = 8;
    /// The one of a class with a parent.
    pub const DERIVED: u8 = 16;
}

/// What a [`Step::Link`] does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Link {
    /// The other file runs before this one.
    Run,
    /// A name of the other file.
    Import,
    /// The same for what the other file has under `default`.
    ImportDefault,
    /// Everything of the other file, as an object.
    ImportAll,
    /// A name at the top of this file.
    Export,
    /// A name of the other file, which is none here.
    ExportFrom,
    ExportAll,
    ExportAllAs,
}

/// How [`Step::Count`] counts.
#[derive(Clone, Copy)]
pub(crate) struct Count {
    /// The values between the number and the one that the expression gives: an object, and a key.
    pub below: u8,
    pub down: bool,
    /// `a++` gives the number from before.
    pub gives_old: bool,
}

impl Count {
    pub fn to_byte(self) -> u8 {
        self.below | (self.down as u8) << 2 | (self.gives_old as u8) << 3
    }

    pub fn from_byte(byte: u8) -> Self {
        Self { below: byte & 3, down: byte & 4 != 0, gives_old: byte & 8 != 0 }
    }
}

/// A name in the code is the place of its text. From here on it is the text itself: one of a single byte, and then one
/// of the words that the engine knows.
pub(crate) const BYTE_NAMES: u16 = 0xfb00;
const KNOWN_NAMES: u16 = 0xfc00;
pub(crate) const UNDEFINED_NAME: u16 = KNOWN_NAMES + Word::Undefined as u16;
pub(crate) const EMPTY_NAME: u16 = KNOWN_NAMES + Word::Empty as u16;
/// No place in the code, and no name.
pub(crate) const NOWHERE: u16 = u16::MAX;
/// The name of a file is the first text of its code.
pub(crate) const FILE_NAME: u16 = UNIT_HEAD as u16;

pub(crate) fn name_value(name: u16, unit: u8) -> Value {
    if let Some(word) = known_name(name) {
        Value::known(word)
    } else if name >= BYTE_NAMES {
        Value::byte(name as u8)
    } else {
        Value::text(Spot { unit, at: name })
    }
}

pub(crate) fn known_word(word: Word) -> u16 {
    KNOWN_NAMES + word as u16
}

pub(crate) fn known_name(name: u16) -> Option<Word> {
    name.checked_sub(KNOWN_NAMES).map(|index| Word::from_index(index as u32))
}

/// Writes the code of one file, from its start to its end. While the file is read for the first time, it writes nothing.
pub(crate) struct Writer {
    pub is_on: bool,
    length: u16,
    /// The line of the last step.
    line: u32,
    /// The last text of each hash.
    last: [u16; 32],
    /// How long the draft is, if it is a name that nobody has asked for yet. It stays ahead of the code.
    pub waiting: usize,
    /// Whether `\x80` to `\xff` are bytes, if a text has no other letters outside of ASCII. In a module and in TypeScript
    /// they are always letters.
    pub has_bytes: bool,
}

impl Writer {
    /// The code says nothing about lines.
    pub fn leave_out_lines(&mut self) {
        self.line = u32::MAX;
    }

    pub fn new(memory: &mut Memory, file: &[u8]) -> Result<Self, Raised> {
        let mut writer =
            Self { is_on: true, length: FILE_NAME, line: 1, last: [NOWHERE; 32], waiting: 0, has_bytes: false };
        if file.len() >= BYTE_NAMES as usize - UNIT_HEAD - TEXT_HEAD {
            return Err(memory.raise(Fault::TooLarge));
        }
        memory.extend_code(UNIT_HEAD + TEXT_HEAD, file)?;
        writer.keep_draft(memory, Letters::of(file), file.len(), NOWHERE)?;
        writer.is_on = false;
        Ok(writer)
    }

    pub fn here(&self) -> u16 {
        self.length
    }

    pub fn put(&mut self, memory: &mut Memory, bytes: &[u8]) -> Result<(), Raised> {
        if !self.is_on {
            return Ok(());
        }
        let end = self.length as usize + bytes.len();
        if end >= BYTE_NAMES as usize {
            return Err(memory.raise(Fault::TooLarge));
        }
        for index in (0..self.waiting).rev() {
            let byte = memory.code_byte(self.length as usize + TEXT_HEAD + index);
            memory.extend_code(end + TEXT_HEAD + index, &[byte])?;
        }
        memory.extend_code(self.length as usize, bytes)?;
        self.length = end as u16;
        Ok(())
    }

    pub fn step(&mut self, memory: &mut Memory, line: u32, step: Step, operand: &[u8]) -> Result<(), Raised> {
        if !self.is_on {
            return Ok(());
        }
        memory.add_work(3);
        self.go_to_line(memory, line)?;
        self.put(memory, &[step as u8])?;
        self.put(memory, operand)
    }

    /// The next step is on this line.
    pub fn go_to_line(&mut self, memory: &mut Memory, line: u32) -> Result<(), Raised> {
        let down = line.saturating_sub(self.line);
        if let Ok(down @ 1..) = u8::try_from(down) {
            self.put(memory, &[Step::Line as u8, down])?;
        } else if down > 0 {
            self.put(memory, &[Step::Lines as u8])?;
            self.put(memory, &down.to_le_bytes())?;
        }
        if self.is_on {
            self.line += down;
        }
        Ok(())
    }

    /// Makes every jump of a chain go here. Until then the operand of each one is the place of the operand of the one
    /// before.
    pub fn land(&mut self, memory: &mut Memory, mut chain: u16) {
        while self.is_on && chain != NOWHERE {
            let before = memory.code_half(chain as usize);
            memory.set_code(chain as usize, &self.length.to_le_bytes());
            chain = before;
        }
    }

    /// Fills in what was not known when a step was written.
    pub fn set(&mut self, memory: &mut Memory, at: u16, bytes: &[u8]) {
        if self.is_on {
            memory.set_code(at as usize, bytes);
        }
    }

    /// A byte of a text, which is written where its place will be if it turns out to be a new one.
    pub fn set_draft(&mut self, memory: &mut Memory, index: usize, byte: u8) -> Result<(), Raised> {
        let at = self.length as usize + TEXT_HEAD + index;
        if at >= BYTE_NAMES as usize {
            return Err(memory.raise(Fault::TooLarge));
        }
        if self.is_on { memory.extend_code(at, &[byte]) } else { Ok(()) }
    }

    pub fn draft<'a>(&self, memory: &'a Memory, size: usize) -> &'a [u8] {
        memory.code(self.length as usize + TEXT_HEAD, size)
    }

    fn keep_draft(&mut self, memory: &mut Memory, letters: Letters, size: usize, before: u16) -> Result<u16, Raised> {
        let place = self.length;
        let [a, b] = before.to_le_bytes();
        let [c, d] = (size as u16).to_le_bytes();
        self.put(memory, &[letters.step() as u8, a, b, c, d])?;
        self.length += size as u16;
        Ok(place)
    }

    /// The name of the draft.
    pub fn name(&mut self, memory: &mut Memory, size: usize) -> Result<u16, Raised> {
        if !self.is_on {
            return Ok(NOWHERE);
        }
        memory.add_work(size / COMPARED);
        let letters = Letters::of(self.draft(memory, size));
        self.name_as(memory, letters, size)
    }

    /// The same for a draft whose letters are all in ASCII or bytes. They were written as letters of two bytes, because
    /// nobody knew that yet, and are one byte each from here on.
    pub fn name_of_bytes(&mut self, memory: &mut Memory, size: usize) -> Result<u16, Raised> {
        if !self.is_on {
            return Ok(NOWHERE);
        }
        let start = self.length as usize + TEXT_HEAD;
        let (mut from, mut to) = (0, 0);
        while from < size {
            let first = memory.code_byte(start + from);
            let is_two = first >= 0x80;
            let byte = if is_two { first << 6 | memory.code_byte(start + from + 1) & 0x3f } else { first };
            memory.set_code(start + to, &[byte]);
            (from, to) = (from + 1 + is_two as usize, to + 1);
        }
        memory.add_work(size / 4);
        self.name_as(memory, Letters::Raw, to)
    }

    /// The name of a key, which is always one of letters. Here a text of bytes becomes that.
    pub fn key(&mut self, memory: &mut Memory, name: u16) -> Result<u16, Raised> {
        let at = name as usize;
        let size = match name {
            KNOWN_NAMES.. => return Ok(name),
            BYTE_NAMES.. => 1,
            _ if memory.code_byte(at) == Step::RawText as u8 => memory.code_half(at + 3) as usize,
            _ => return Ok(name),
        };
        let mut length = 0;
        for index in 0..size {
            let byte = if name >= BYTE_NAMES { name as u8 } else { memory.code_byte(at + TEXT_HEAD + index) };
            let (bytes, count) = bytes_of(byte as u16);
            for byte in bytes.into_iter().take(count) {
                self.set_draft(memory, length, byte)?;
                length += 1;
            }
        }
        memory.add_work(size);
        self.name(memory, length)
    }

    fn name_as(&mut self, memory: &mut Memory, letters: Letters, size: usize) -> Result<u16, Raised> {
        self.waiting = 0;
        let text = self.draft(memory, size);
        if let [byte] = text {
            return Ok(BYTE_NAMES | *byte as u16);
        }
        if let Some(word) = Word::find(text) {
            return Ok(known_word(word));
        }
        let hash = text.iter().fold(0u8, |hash, byte| hash.wrapping_mul(31).wrapping_add(*byte)) as usize & 31;
        memory.add_work(size / COMPARED);
        let mut place = self.last[hash];
        while place != NOWHERE {
            let at = place as usize;
            memory.add_work(1);
            if memory.code_half(at + 3) as usize == size && memory.code_byte(at) == letters.step() as u8 {
                // All the texts of the same size are together no longer than the code.
                memory.add_work(1 + size / COMPARED);
                if memory.code(at + TEXT_HEAD, size) == text {
                    return Ok(place);
                }
            }
            place = memory.code_half(at + 1);
        }
        self.last[hash] = self.keep_draft(memory, letters, size, self.last[hash])?;
        Ok(self.last[hash])
    }
}
