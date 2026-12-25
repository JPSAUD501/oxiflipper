// SPDX-License-Identifier: GPL-3.0-only

//! What a file is turned into: one byte for each step, and what the step needs after it, for a machine with a stack.
//!
//! A name or a text is in the code once, where it was first met, and every other step points there. So the code needs
//! nothing beside it, and two names of a file are the same exactly when they are in the same place.

use crate::fault::{Fault, Raised};
use crate::memory::Memory;
use crate::object::COMPARED;
use crate::value::{Spot, Value};
use crate::word::Word;

macro_rules! steps {
    ($($(#[$note:meta])* $name:ident $size:literal)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub(crate) enum Step {
            $($(#[$note])* $name),*
        }

        const STEPS: &[(Step, u8)] = &[$((Step::$name, $size)),*];
    };
}

steps! {
    /// The end of a file.
    End 0
    /// A text, which the machine steps over: the text before it with the same hash, how long it is, and its bytes.
    Text 4
    /// The code from here on is so many lines further down.
    Line 1
    /// The same, for more lines than a byte can say.
    Lines 4

    Undefined 0
    Null 0
    True 0
    False 0
    This 0
    Byte 1
    Whole 4
    Float 8
    Literal 2

    Load 2
    Store 2
    Declare 2
    /// The next argument of the call gets this name.
    Param 2
    /// The function that runs gets this name.
    Itself 2

    Get 2
    /// The object stays below the value of its field, for the step that writes it back.
    GetKeep 2
    Set 2
    /// The field, with its object below as `this`.
    Method 2
    Index 0
    IndexKeep 0
    SetIndex 0
    MethodIndex 0
    /// `++` and `--`. See [`Count`].
    Count 1

    Negate 0
    Not 0
    BitNot 0
    Typeof 0
    Void 0

    Multiply 0
    Divide 0
    Remainder 0
    Add 0
    Subtract 0
    ShiftLeft 0
    ShiftRight 0
    ShiftRightZero 0
    Less 0
    LessEqual 0
    Greater 0
    GreaterEqual 0
    Equal 0
    NotEqual 0
    LooseEqual 0
    LooseNotEqual 0
    BitAnd 0
    BitXor 0
    BitOr 0

    Jump 2
    JumpUnless 2
    /// Jumps and keeps the value when it is false, and drops it otherwise.
    And 2
    Or 2

    /// Puts `undefined` below the function, as its `this`.
    Under 0
    Call 1
    Return 0
    /// A function whose code follows, up to this place.
    Function 2

    Array 0
    Append 0
    Object 0
    Field 2

    Enter 0
    Leave 0
    /// Puts where to go on above the object whose keys are walked.
    Walk 0
    /// The next key, or a jump when there is none.
    NextKey 2

    Drop 0
    /// The value of a statement, which is the value of the file when it is the last one.
    Result 0
    Clear 0

    MisplacedBreak 0
    MisplacedContinue 0
    MisplacedReturn 0
}

/// The bytes of a [`Step::Text`] before the text.
pub(crate) const TEXT_HEAD: usize = 5;

impl Step {
    pub fn from_byte(byte: u8) -> Self {
        STEPS.get(byte as usize).map_or(Self::End, |step| step.0)
    }

    /// The bytes after the step, without the bytes of a text.
    pub fn size(self) -> usize {
        STEPS.get(self as usize).map_or(0, |step| step.1 as usize)
    }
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
const BYTE_NAMES: u16 = 0xfe00;
const KNOWN_NAMES: u16 = 0xff00;
/// No place in the code, and no name.
pub(crate) const NOWHERE: u16 = u16::MAX;

pub(crate) fn name_value(name: u16, unit: u8) -> Value {
    if let Some(word) = known_name(name) {
        Value::known(word)
    } else if name >= BYTE_NAMES {
        Value::byte(name as u8)
    } else {
        Value::text(Spot { unit, at: name })
    }
}

pub(crate) fn known_name(name: u16) -> Option<Word> {
    name.checked_sub(KNOWN_NAMES).map(|index| Word::from_index(index as u32))
}

/// Writes the code of one file, from its start to its end.
pub(crate) struct Writer {
    length: u16,
    /// The line of the last step.
    line: u32,
    /// The last text of each hash.
    last: [u16; 16],
}

impl Writer {
    /// The name of the file is the first text of its code.
    pub fn new(memory: &mut Memory, file: &[u8]) -> Result<Self, Raised> {
        let mut writer = Self { length: 0, line: 1, last: [NOWHERE; 16] };
        if file.len() >= BYTE_NAMES as usize - TEXT_HEAD {
            return Err(memory.raise(Fault::TooLarge));
        }
        memory.extend_code(TEXT_HEAD, file)?;
        writer.keep_draft(memory, file.len(), NOWHERE)?;
        Ok(writer)
    }

    pub fn here(&self) -> u16 {
        self.length
    }

    fn put(&mut self, memory: &mut Memory, bytes: &[u8]) -> Result<(), Raised> {
        let end = self.length as usize + bytes.len();
        if end >= BYTE_NAMES as usize {
            return Err(memory.raise(Fault::TooLarge));
        }
        memory.extend_code(self.length as usize, bytes)?;
        self.length = end as u16;
        Ok(())
    }

    pub fn step(&mut self, memory: &mut Memory, line: u32, step: Step, operand: &[u8]) -> Result<(), Raised> {
        memory.add_work(3);
        let down = line.saturating_sub(self.line);
        if let Ok(down @ 1..) = u8::try_from(down) {
            self.put(memory, &[Step::Line as u8, down])?;
        } else if down > 0 {
            self.put(memory, &[Step::Lines as u8])?;
            self.put(memory, &down.to_le_bytes())?;
        }
        self.line += down;
        self.put(memory, &[step as u8])?;
        self.put(memory, operand)
    }

    /// Makes every jump of a chain go here. Until then the operand of each one is the place of the operand of the one
    /// before.
    pub fn land(&mut self, memory: &mut Memory, mut chain: u16) {
        while chain != NOWHERE {
            let before = memory.code_half(chain as usize);
            memory.set_code(chain as usize, &self.length.to_le_bytes());
            chain = before;
        }
    }

    /// A byte of a text, which is written where its place will be if it turns out to be a new one.
    pub fn set_draft(&mut self, memory: &mut Memory, index: usize, byte: u8) -> Result<(), Raised> {
        let at = self.length as usize + TEXT_HEAD + index;
        if at >= BYTE_NAMES as usize {
            return Err(memory.raise(Fault::TooLarge));
        }
        memory.extend_code(at, &[byte])
    }

    pub fn draft<'a>(&self, memory: &'a Memory, size: usize) -> &'a [u8] {
        memory.code(self.length as usize + TEXT_HEAD, size)
    }

    fn keep_draft(&mut self, memory: &mut Memory, size: usize, before: u16) -> Result<u16, Raised> {
        let place = self.length;
        let [a, b] = before.to_le_bytes();
        let [c, d] = (size as u16).to_le_bytes();
        self.put(memory, &[Step::Text as u8, a, b, c, d])?;
        self.length += size as u16;
        Ok(place)
    }

    /// The name of the draft.
    pub fn name(&mut self, memory: &mut Memory, size: usize) -> Result<u16, Raised> {
        let text = self.draft(memory, size);
        if let [byte] = text {
            return Ok(BYTE_NAMES | *byte as u16);
        }
        if let Some(word) = Word::find(text) {
            return Ok(KNOWN_NAMES | word as u16);
        }
        let hash = text.iter().fold(0u8, |hash, byte| hash.wrapping_mul(31).wrapping_add(*byte)) as usize & 15;
        memory.add_work(size / COMPARED);
        let mut place = self.last[hash];
        while place != NOWHERE {
            let at = place as usize;
            memory.add_work(1);
            if memory.code_half(at + 3) as usize == size {
                // All the texts of the same size are together no longer than the code.
                memory.add_work(1 + size / COMPARED);
                if memory.code(at + TEXT_HEAD, size) == text {
                    return Ok(place);
                }
            }
            place = memory.code_half(at + 1);
        }
        self.last[hash] = self.keep_draft(memory, size, self.last[hash])?;
        Ok(self.last[hash])
    }
}
