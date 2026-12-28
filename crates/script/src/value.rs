// SPDX-License-Identifier: GPL-3.0-only

//! How a value fits in one word.
//!
//! The last bits say what the word is. A whole number of 31 bits, `true`, a function and a text of the code are the word
//! itself, so they take no memory of their own. Everything else is the number of a block in [`Memory`](crate::memory).

use core::num::NonZeroU32;

use oxiflipper_stays::Stays;

use crate::word::Word;

/// A value of a script: a number, a text, an object. It is one word, and only the script it came from can read it.
///
/// What takes memory lives for as long as the script can reach it. A host that holds a value for longer than up to the next
/// [run](crate::Script::run) asks the script to [keep](crate::Values::keep) it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Value(NonZeroU32);

/// A place in the code of a script: which file, and how far into it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Spot {
    pub unit: u8,
    pub at: u16,
}

impl Spot {
    fn pack(self) -> u32 {
        (self.unit as u32) << 16 | self.at as u32
    }

    fn unpack(bits: u32) -> Self {
        Self { unit: (bits >> 16) as u8, at: bits as u16 }
    }
}

/// What a word is, taken apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tag {
    Int(i32),
    Block(u16),
    /// `undefined`, `null`, `true` or `false`.
    Constant(Word),
    /// A text that the engine knows by heart.
    Known(Word),
    /// A function of the engine.
    Native(Word),
    /// A function of the host: its class, and its place there.
    Host(u8, u8),
    /// The class of the host that an object takes its members from.
    Class(u8),
    /// A text in the code.
    Text(Spot),
    /// A text of one byte.
    Byte(u8),
    Function(Spot),
    /// A number of the host that a script can only pass on.
    Handle(u32),
    /// What the values of a kind have in common, such as `Array.prototype`.
    Prototype(Word),
    /// One of the symbols that the language gives a meaning, such as `Symbol.iterator`.
    Symbol(Word),
    /// A place in an array that was never written, the end of the fields of an object, or a mark of the machine.
    Empty,
}

/// The four bits above say what it is, and are never 0. So no word is 0, and a value that may be missing is one word too.
const SMALL: u32 = 0b000;
const BLOCK: u32 = 0b010;
const TEXT: u32 = 0b100;
const FUNCTION: u32 = 0b110;

/// The largest number that a [`Tag::Handle`] holds.
pub(crate) const HANDLE_MAX: u32 = (1 << 25) - 1;

impl Value {
    pub const UNDEFINED: Self = Self::small(8, Word::Undefined as u32);
    pub const NULL: Self = Self::small(8, Word::Null as u32);
    pub const TRUE: Self = Self::small(8, Word::True as u32);
    pub const FALSE: Self = Self::small(8, Word::False as u32);
    pub(crate) const EMPTY: Self = Self::small(7, 0);

    /// A word whose kind is in the four bits above the tag.
    const fn small(kind: u32, bits: u32) -> Self {
        Self::from_bits(bits << 7 | kind << 3 | SMALL)
    }

    pub(crate) const fn from_bits(bits: u32) -> Self {
        match NonZeroU32::new(bits) {
            Some(bits) => Self(bits),
            None => Self(NonZeroU32::MIN),
        }
    }

    pub(crate) const fn to_bits(self) -> u32 {
        self.0.get()
    }

    pub(crate) const fn native(word: Word) -> Self {
        Self::small(1, word as u32)
    }

    pub(crate) const fn host(class: u8, item: u8) -> Self {
        Self::small(2, (class as u32) << 8 | item as u32)
    }

    pub(crate) const fn class(class: u8) -> Self {
        Self::small(3, class as u32)
    }

    pub(crate) const fn byte(byte: u8) -> Self {
        Self::small(4, byte as u32)
    }

    pub(crate) const fn handle(handle: u32) -> Self {
        Self::small(5, handle & HANDLE_MAX)
    }

    pub(crate) const fn known(word: Word) -> Self {
        Self::small(6, word as u32)
    }

    pub(crate) const fn prototype(kind: Word) -> Self {
        Self::small(9, kind as u32)
    }

    pub(crate) const fn symbol(name: Word) -> Self {
        Self::small(10, name as u32)
    }

    /// A whole number that fits in 31 bits. [`Values::new_number`](crate::Values::new_number) takes any.
    pub(crate) const fn int(number: i32) -> Self {
        Self::from_bits((number as u32) << 1 | 1)
    }

    pub(crate) const fn fits(number: i64) -> bool {
        number >= -(1 << 30) && number < 1 << 30
    }

    pub(crate) const fn block(block: u16) -> Self {
        Self::from_bits((block as u32) << 3 | BLOCK)
    }

    pub(crate) fn text(spot: Spot) -> Self {
        Self::from_bits(spot.pack() << 3 | TEXT)
    }

    pub(crate) fn function(spot: Spot) -> Self {
        Self::from_bits(spot.pack() << 3 | FUNCTION)
    }

    pub const fn bool(value: bool) -> Self {
        if value { Self::TRUE } else { Self::FALSE }
    }

    /// `undefined` or `null`: what a script gives for an argument that it leaves out.
    pub fn is_nothing(self) -> bool {
        self == Self::UNDEFINED || self == Self::NULL
    }

    pub(crate) fn tag(self) -> Tag {
        if let Some(number) = self.as_int() {
            return Tag::Int(number);
        }
        let bits = self.to_bits() >> 3;
        match self.to_bits() & 0b110 {
            BLOCK => Tag::Block(bits as u16),
            TEXT => Tag::Text(Spot::unpack(bits)),
            FUNCTION => Tag::Function(Spot::unpack(bits)),
            _ => {
                let bits = self.to_bits() >> 7;
                match self.to_bits() >> 3 & 0b1111 {
                    8 => Tag::Constant(Word::from_index(bits)),
                    9 => Tag::Prototype(Word::from_index(bits)),
                    10 => Tag::Symbol(Word::from_index(bits)),
                    1 => Tag::Native(Word::from_index(bits)),
                    2 => Tag::Host((bits >> 8) as u8, bits as u8),
                    3 => Tag::Class(bits as u8),
                    4 => Tag::Byte(bits as u8),
                    5 => Tag::Handle(bits),
                    6 => Tag::Known(Word::from_index(bits)),
                    _ => Tag::Empty,
                }
            }
        }
    }

    /// Whether there is more to it than the word, somewhere in the memory.
    pub(crate) fn is_in_memory(self) -> bool {
        self.to_bits() & 1 == 0 && self.to_bits() & 0b110 != SMALL
    }

    pub(crate) fn from_word(word: [u8; 4]) -> Self {
        Self::from_bits(u32::from_le_bytes(word))
    }

    pub(crate) fn as_int(self) -> Option<i32> {
        (self.to_bits() & 1 != 0).then_some(self.to_bits() as i32 >> 1)
    }

    pub(crate) fn as_block(self) -> Option<u16> {
        (self.to_bits() & 0b111 == BLOCK).then_some((self.to_bits() >> 3) as u16)
    }

    /// Where a text or a function is in the code.
    pub(crate) fn as_spot(self) -> Option<Spot> {
        (self.to_bits() & 0b101 == TEXT & FUNCTION).then_some(Spot::unpack(self.to_bits() >> 3))
    }
}

/// What kind of value it is, as the check of an argument sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Kind {
    Undefined,
    Null,
    Boolean,
    Number,
    Text,
    Object,
    Array,
    Function,
    /// An `ArrayBuffer`: a block of bytes.
    Buffer,
    /// A typed array, such as `Uint8Array`: numbers seen in a block of bytes.
    View,
    /// Something of the host that a script can only pass on. Its functions are, too.
    Foreign,
    Symbol,
}

impl Kind {
    /// What a message for a programmer calls it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Null => "null",
            Self::Boolean => "a boolean",
            Self::Number => "a number",
            Self::Text => "a string",
            Self::Object => "an object",
            Self::Array => "an array",
            Self::Function => "a function",
            Self::Buffer => "an ArrayBuffer",
            Self::View => "a typed array",
            Self::Foreign => "of the device",
            Self::Symbol => "a symbol",
        }
    }

    pub(crate) fn from_index(index: u32) -> Self {
        const KINDS: [Kind; 12] = [
            Kind::Undefined,
            Kind::Null,
            Kind::Boolean,
            Kind::Number,
            Kind::Text,
            Kind::Object,
            Kind::Array,
            Kind::Function,
            Kind::Buffer,
            Kind::View,
            Kind::Foreign,
            Kind::Symbol,
        ];
        KINDS.get(index as usize).copied().unwrap_or(Kind::Undefined)
    }
}
