// SPDX-License-Identifier: GPL-3.0-only

use crate::value::Kind;

/// Why a script stopped. The name, the text or the piece of the file that it is about is the
/// [subject](crate::Script::subject).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// The file makes no sense from the subject on.
    Syntax,
    /// The subject is a word of JavaScript that scripts for the Flipper do not have, such as `new` or `try`.
    Unsupported,
    /// A file has at most 62 KB of code and 1024 digits in a number, and its names and the brackets that are open fit in the
    /// scratch of the [`File`](crate::File). A call has at most 255 arguments, or 16,383 with `apply`.
    TooLarge,
    TooManyFiles,
    /// The file is not the one that was read first: it is read twice.
    Changed,
    /// The subject is declared twice in the same place.
    Twice,
    /// The memory of the script is full of what it still uses.
    Memory,

    /// Nothing has the name in the subject.
    NotDefined,
    /// The name in the subject is used before the line that gives it its first value.
    TooEarly,
    /// The name in the subject is a `const`, and is written.
    Constant,
    /// The subject is how a script on Momentum calls the functions of the firmware by name, or reads its memory, such as
    /// `ffi` or `mkstr`. No script can do that here.
    OfTheFirmware,
    /// What is called is not a function. The subject is its name, if it was to be a member of something.
    NotCallable,
    /// The value has no member with the name in the subject.
    NoMember,
    /// The value does not take a member, or not there.
    NotWritable,
    /// A text and a number do not add up, and nothing but numbers can be multiplied. A script uses `toString` first.
    MixedKinds,
    /// `for (... in ...)` of something that has no keys.
    NoKeys,
    /// `==` instead of `===`.
    LooseEqual,
    /// `!=` instead of `!==`.
    LooseNotEqual,
    MisplacedBreak,
    MisplacedContinue,
    MisplacedReturn,

    /// `this` of a function of the engine or of a module.
    WrongThis {
        wanted: Kind,
        given: Kind,
    },
    /// The first argument is number 0.
    MissingArgument(u8),
    WrongArgument {
        index: u8,
        wanted: Kind,
        given: Kind,
    },
    /// The kind is right, and the value is none that the function takes.
    BadArgument(u8),
    /// An object that the script gave to a module lacks the field in the subject.
    MissingField,
    WrongField {
        wanted: Kind,
        given: Kind,
    },
    BadField,
    /// An object, a list or a function has no text.
    NoText,
    /// The script called `die`, with the subject.
    Died,

    /// The script does not stand still, and this can only be done when it does.
    Busy,
    /// A reason of a module, by its number there.
    Module(u16),
}

/// The faults that are nothing but their name.
const PLAIN: [Fault; 25] = [
    Fault::Syntax,
    Fault::Unsupported,
    Fault::TooLarge,
    Fault::TooManyFiles,
    Fault::Changed,
    Fault::Twice,
    Fault::Memory,
    Fault::NotDefined,
    Fault::TooEarly,
    Fault::Constant,
    Fault::OfTheFirmware,
    Fault::NotCallable,
    Fault::NoMember,
    Fault::NotWritable,
    Fault::MixedKinds,
    Fault::NoKeys,
    Fault::LooseEqual,
    Fault::LooseNotEqual,
    Fault::MisplacedBreak,
    Fault::MisplacedContinue,
    Fault::MisplacedReturn,
    Fault::MissingField,
    Fault::BadField,
    Fault::NoText,
    Fault::Died,
];
/// The code of the first one of them, behind [`Fault::Busy`].
const FIRST_PLAIN: u32 = 8;

/// As one word, which is not 0, for the state of a script that is put down.
impl Fault {
    pub(crate) fn pack(self) -> u32 {
        let index = |index: u8| (index as u32) << 16;
        let kinds = |wanted: Kind, given: Kind| (wanted as u32) << 8 | (given as u32) << 12;
        match self {
            Self::Busy => 1,
            Self::WrongThis { wanted, given } => 2 | kinds(wanted, given),
            Self::MissingArgument(place) => 3 | index(place),
            Self::WrongArgument { index: place, wanted, given } => 4 | index(place) | kinds(wanted, given),
            Self::BadArgument(place) => 5 | index(place),
            Self::WrongField { wanted, given } => 6 | kinds(wanted, given),
            Self::Module(reason) => 7 | (reason as u32) << 16,
            plain => FIRST_PLAIN + PLAIN.iter().position(|other| *other == plain).unwrap_or(0) as u32,
        }
    }

    pub(crate) fn unpack(bits: u32) -> Option<Self> {
        let index = (bits >> 16) as u8;
        let kind = |shift: u32| Kind::from_index(bits >> shift & 0xf);
        let (wanted, given) = (kind(8), kind(12));
        Some(match bits as u8 {
            0 => return None,
            1 => Self::Busy,
            2 => Self::WrongThis { wanted, given },
            3 => Self::MissingArgument(index),
            4 => Self::WrongArgument { index, wanted, given },
            5 => Self::BadArgument(index),
            6 => Self::WrongField { wanted, given },
            7 => Self::Module((bits >> 16) as u16),
            plain => *PLAIN.get((plain as u32 - FIRST_PLAIN) as usize)?,
        })
    }
}

/// An error on its way up. What went wrong is in the memory of the script, so that handing it on takes no code.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Raised;
