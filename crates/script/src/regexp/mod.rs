// SPDX-License-Identifier: GPL-3.0-only

//! Regular expressions. An expression is read once, into a [program](Op) of a byte for each step and what the step needs
//! after it, and the program is run on a text.
//!
//! ```text
//! | flags, groups, registers, names | where the code starts | each name: its group, its size, its letters | code |
//! ```
//!
//! What this takes is [code of its own](crate::Code), which is loaded when a script uses the first expression. The machine only knows
//! [`Expressions`], and the rest of what a `RegExp` is is in `library/expressions.js`.
//!
//! Both halves work in a room in the memory of the script and keep everything there: how far they came, and what is left to
//! try. So they stop wherever a turn is over, and go on in the next one. When the room is full, the machine gives them one
//! that is twice as large.

mod cases;
mod letters;
mod machine;
mod matcher;
mod reader;

use core::ops::Range;

use crate::fault::Fault;
use crate::memory::{COPIED, WORD};
use crate::text::Letters;

/// What the part brings, for [`Classes::bring`](crate::Classes::bring).
#[derive(Clone, Copy)]
pub struct Expressions {
    read: fn(&Work, &mut [u8], &mut u32) -> Progress,
    run: fn(&Work, &mut [u8], &mut u32) -> Progress,
}

pub const EXPRESSIONS: Expressions = Expressions { read: reader::read, run: matcher::run };

/// What a turn works on: the expression and its flags, or a text and the program that is run on it.
struct Work<'w> {
    text: &'w [u8],
    letters: Letters,
    program: &'w [u8],
    flags: u8,
}

impl Work<'_> {
    fn source(&self) -> letters::Source<'_> {
        letters::Source { bytes: self.text, letters: self.letters, by_letters: self.flags & BY_LETTERS != 0 }
    }
}

/// How a turn ended.
enum Progress {
    /// It goes on in the next one.
    Again,
    /// The room is too small.
    Full,
    /// The expression is read: these bytes of the room are the program.
    Read(Range<usize>),
    /// The places are in the room, from its word [`PLACES`] on.
    Found,
    Nothing,
    Wrong(Fault),
}

/// The flags `i`, `m`, `s` and `u`, as `library/expressions.js` numbers all of `dgimsuy`.
const IGNORES_CASE: u8 = 1 << 2;
const HAS_LINES: u8 = 1 << 3;
const DOT_IS_ALL: u8 = 1 << 4;
const BY_LETTERS: u8 = 1 << 5;
/// The flag `y`: it only looks at the place where it starts.
const IS_STICKY: u8 = 1 << 6;

/// The bytes of a program before the names, and which ones they are.
const PROGRAM_HEAD: usize = 6;
const GROUPS: usize = 1;
const REGISTERS: usize = 2;
const NAMES: usize = 3;
const CODE: usize = 4;
/// Where the machine writes at which byte and at which unit a run starts.
const FROM: usize = 1;
/// The words of a room before the places of what was found: the start and the end of the whole, and those of each group.
/// `library/expressions.js` knows this number too.
const PLACES: usize = 10;
/// A place that is none.
const NOWHERE: u32 = u32::MAX;
/// As often as there are letters.
const ALWAYS: u16 = u16::MAX;

macro_rules! ops {
    ($($(#[$note:meta])* $name:ident)*) => {
        #[derive(Clone, Copy, PartialEq, Eq)]
        #[repr(u8)]
        enum Op {
            $($(#[$note])* $name),*
        }

        impl Op {
            const ALL: &[Self] = &[$(Self::$name),*];
        }
    };
}

ops! {
    /// The end of the expression.
    Found
    /// One letter: this one of ASCII, or this one in three bytes. With [`IGNORES_CASE`] it is the one that stands for all
    /// that are the same.
    Ascii
    Letter
    /// Any letter that ends no line, and any at all.
    Dot
    All
    /// One of a [class](letters::Kind).
    Class
    /// One of a set: the bytes of its ranges, whether it is what is not in there, a bit for each letter of ASCII, and the
    /// first and the last letter of each range behind them.
    Set
    /// The letter behind it, so many times at least and at most. As often as it can, or as few times.
    Run
    LazyRun
    /// The same as a group has.
    Same
    /// Keeps the place as the one with this number.
    Keep
    /// Forgets the places of the groups from one to another.
    Forget
    /// Starts to count in a register, and goes to where the loop is.
    Count
    /// Was so often here: the register, the least, the most, and where the code that is done again starts.
    Loop
    LazyLoop
    Jump
    /// Tries what follows, and then what is there.
    Split
    /// What is at this place, which stays where it is: the register, and where it goes on when that is not there.
    Look
    LookNot
    /// The end of those.
    Seen
    SeenNot
    Start
    End
    LineStart
    LineEnd
    Edge
    NoEdge
}

/// Added to a step that takes letters before the place, as behind `(?<=`.
const BACKWARD: u8 = 0x80;

impl Op {
    fn of(byte: u8) -> Self {
        Self::ALL.get((byte & !BACKWARD) as usize).copied().unwrap_or(Self::Found)
    }

    /// The bytes behind it. A set has its ranges behind those.
    fn size(self) -> usize {
        match self {
            Self::Ascii | Self::Class | Self::Same | Self::Keep | Self::Seen | Self::SeenNot => 1,
            Self::Forget | Self::Jump | Self::Split => 2,
            Self::Letter | Self::Count | Self::Look | Self::LookNot => 3,
            Self::Run | Self::LazyRun => 4,
            Self::Loop | Self::LazyLoop => 7,
            Self::Set => SET_HEAD,
            _ => 0,
        }
    }

    /// Whether it takes exactly one letter.
    fn is_letter(self) -> bool {
        matches!(self, Self::Ascii | Self::Letter | Self::Dot | Self::All | Self::Class | Self::Set)
    }
}

/// Two bytes, whether it is turned around, and the 16 bytes of the letters of ASCII.
const SET_HEAD: usize = 19;
const SET_BITS: usize = 3;
/// Added to a [class](letters::Kind) that is everything else.
const NOT: u8 = 4;
/// The letters outside of ASCII that `\w` has with the flags `i` and `u`, because they are the same as `s` and `k`.
const WIDE_WORDS: [(u16, u16); 2] = [(0x17f, 0x17f), (0x212a, 0x212a)];
/// The bytes of a range.
const RANGE: usize = 6;

// These and `spend` are out of line for their size: together they save 780 bytes of the module.

#[inline(never)]
fn byte_at(bytes: &[u8], at: usize) -> u8 {
    bytes.get(at).copied().unwrap_or(0)
}

#[inline(never)]
fn half_at(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..at + 2).map_or(0, |half| u16::from_le_bytes([half[0], half[1]]))
}

fn letter_in(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..at + 3).map_or(0, |letter| u32::from_le_bytes([letter[0], letter[1], letter[2], 0]))
}

/// Where a jump goes, which is written as the way from there. So a piece of code can move.
fn target(code: &[u8], at: usize) -> usize {
    (at as u16).wrapping_add(half_at(code, at)) as usize
}

#[inline(never)]
fn word_at(room: &[u8], index: usize) -> u32 {
    let at = index * WORD;
    room.get(at..at + WORD).and_then(|word| word.try_into().ok()).map_or(0, u32::from_le_bytes)
}

#[inline(never)]
fn set_word(room: &mut [u8], index: usize, word: u32) {
    let at = index * WORD;
    if let Some(place) = room.get_mut(at..at + WORD) {
        place.copy_from_slice(&word.to_le_bytes());
    }
}
