// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use crate::number::Digits;
use crate::value::Kind;
use crate::word::Word;

/// What went wrong. The name, the text or the piece of the file that it is about is the
/// [subject](crate::Script::subject).
///
/// A script can catch every one of them but [`Fault::Memory`] and [`Fault::Died`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Fault {
    /// The file makes no sense from the subject on.
    Syntax,
    /// A part of JavaScript that scripts for the Flipper do not have.
    Unsupported(Missing),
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
    /// A function of the engine that is called on an object of another kind than its own. The subject is its name.
    WrongObject,
    /// `new` of something that makes no objects.
    NotConstructor,
    /// The class in the subject was called without `new`.
    NeedsNew,
    /// The script threw something, which is [there](crate::Script::thrown), and nobody caught it.
    Thrown,
    /// The value has no member with the name in the subject.
    NoMember,
    /// The value does not take a member, or not there.
    NotWritable,
    /// An object is needed as a number or a text, and what the script says about that gives another object.
    NotPlain,
    /// Something that is no object stands where one has to be. The subject is its name, if it is `undefined` or `null`.
    NoObject,
    /// A generator is asked for its next value by the code that makes that.
    Running,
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
    /// The script called `die`, with the subject.
    Died,

    /// The script does not stand still, and this can only be done when it does.
    Busy,
    /// A reason of a module, by its number there.
    Module(u16),
}

/// What scripts for the Flipper do not have.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Missing {
    /// `eval` and `new Function`: code that is made while the script runs.
    Eval,
    With,
    BigInt,
    /// `Proxy` and `Reflect`.
    Proxy,
    Intl,
    /// `@name`, and `accessor`.
    Decorator,
    /// `<b>text</b>` in a script.
    Jsx,
    /// `WeakRef` and `FinalizationRegistry`.
    WeakRef,
    /// `SharedArrayBuffer` and `Atomics`.
    SharedMemory,
    /// The flag `v` of a regular expression.
    UnicodeClass,
    /// The engine takes it, and cannot run it yet.
    NotYet,
}

const MISSING: [Missing; 11] = [
    Missing::Eval,
    Missing::With,
    Missing::BigInt,
    Missing::Proxy,
    Missing::Intl,
    Missing::Decorator,
    Missing::Jsx,
    Missing::WeakRef,
    Missing::SharedMemory,
    Missing::UnicodeClass,
    Missing::NotYet,
];

/// The faults that are nothing but their name.
const PLAIN: [Fault; 26] = [
    Fault::Syntax,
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
    Fault::NotConstructor,
    Fault::Thrown,
    Fault::NoMember,
    Fault::NotWritable,
    Fault::NotPlain,
    Fault::NoObject,
    Fault::MisplacedBreak,
    Fault::MisplacedContinue,
    Fault::MisplacedReturn,
    Fault::MissingField,
    Fault::BadField,
    Fault::Died,
    Fault::NeedsNew,
    Fault::Running,
    Fault::WrongObject,
];
/// The code of the first one of them, behind [`Fault::Busy`].
const FIRST_PLAIN: u32 = 9;

/// As one word, which is not 0 and has 30 bits, so that it is also a whole number of a script.
impl Fault {
    pub(crate) fn pack(self) -> u32 {
        let index = |index: u8| (index as u32) << 14;
        let kinds = |wanted: Kind, given: Kind| (wanted as u32) << 6 | (given as u32) << 10;
        match self {
            Self::Busy => 1,
            Self::WrongThis { wanted, given } => 2 | kinds(wanted, given),
            Self::MissingArgument(place) => 3 | index(place),
            Self::WrongArgument { index: place, wanted, given } => 4 | index(place) | kinds(wanted, given),
            Self::BadArgument(place) => 5 | index(place),
            Self::WrongField { wanted, given } => 6 | kinds(wanted, given),
            Self::Module(reason) => 7 | (reason as u32) << 14,
            Self::Unsupported(what) => 8 | index(what as u8),
            plain => FIRST_PLAIN + PLAIN.iter().position(|other| *other == plain).unwrap_or(0) as u32,
        }
    }

    pub(crate) fn unpack(bits: u32) -> Option<Self> {
        let index = (bits >> 14) as u8;
        let kind = |shift: u32| Kind::from_index(bits >> shift & 0xf);
        let (wanted, given) = (kind(6), kind(10));
        Some(match bits & 0x3f {
            0 => return None,
            1 => Self::Busy,
            2 => Self::WrongThis { wanted, given },
            3 => Self::MissingArgument(index),
            4 => Self::WrongArgument { index, wanted, given },
            5 => Self::BadArgument(index),
            6 => Self::WrongField { wanted, given },
            7 => Self::Module((bits >> 14) as u16),
            8 => Self::Unsupported(*MISSING.get(index as usize)?),
            plain => *PLAIN.get((plain - FIRST_PLAIN) as usize)?,
        })
    }

    /// Whether a script can catch it. The one that has no memory left could do nothing with it, and `die` is the end.
    pub(crate) fn can_be_caught(self) -> bool {
        !matches!(self, Self::Memory | Self::Died)
    }

    /// The kind of error that a script catches, such as `TypeError`.
    pub(crate) fn kind(self) -> Word {
        match self {
            Self::NotDefined | Self::TooEarly => Word::ReferenceError,
            Self::Syntax
            | Self::Unsupported(_)
            | Self::Twice
            | Self::MisplacedBreak
            | Self::MisplacedContinue
            | Self::MisplacedReturn => Word::SyntaxError,
            Self::TooLarge | Self::BadArgument(_) | Self::BadField => Word::RangeError,
            Self::TooManyFiles | Self::Changed | Self::Busy | Self::Module(_) | Self::Memory | Self::Died => {
                Word::Error
            }
            _ => Word::TypeError,
        }
    }

    /// What it is about when that has no name.
    const NAMELESS: &'static [u8] = b"it";

    /// The message for a script that catches it, in pieces. It is for programmers and always in English: what a person is
    /// shown is up to the host.
    pub(crate) fn explain(self, subject: &[u8], write: &mut dyn FnMut(&[u8])) {
        // `$` is the subject, `#` the number, and `<` and `>` are what was wanted and what was given.
        let text = match self {
            Self::Syntax => "unexpected $",
            Self::Unsupported(_) => "$ is not supported",
            Self::TooLarge => "too large",
            Self::TooManyFiles => "too many files",
            Self::Changed => "the file changed while it was read",
            Self::Twice => "Identifier '$' has already been declared",
            Self::Memory => "out of memory",
            Self::NotDefined => "$ is not defined",
            Self::TooEarly => "Cannot access '$' before initialization",
            Self::Constant => "Assignment to constant variable.",
            Self::OfTheFirmware => "$ reaches into another firmware",
            Self::NotCallable => "$ is not a function",
            Self::WrongObject => "$ is not made for this object",
            Self::NotConstructor => "$ is not a constructor",
            Self::NeedsNew => "Class constructor $ cannot be invoked without 'new'",
            Self::Thrown => "thrown",
            Self::NoMember => "Cannot read property '$'",
            Self::NotWritable => "Cannot write here",
            Self::NotPlain => "Cannot convert object to primitive value",
            Self::NoObject => "$ is not an object",
            Self::Running => "Generator is already running",
            Self::MisplacedBreak => "break outside of a loop",
            Self::MisplacedContinue => "continue outside of a loop",
            Self::MisplacedReturn => "return outside of a function",
            Self::WrongThis { .. } => "this has to be < and is >",
            Self::MissingArgument(_) => "argument # is missing",
            Self::WrongArgument { .. } => "argument # has to be < and is >",
            Self::BadArgument(_) => "argument # is out of range",
            Self::MissingField => "field '$' is missing",
            Self::WrongField { .. } => "field '$' has to be < and is >",
            Self::BadField => "field '$' is out of range",
            Self::Died => "$",
            Self::Busy => "busy",
            Self::Module(_) if subject.is_empty() => "error # of a module",
            Self::Module(_) => "$",
        };
        let (number, wanted, given) = match self {
            Self::WrongThis { wanted, given } | Self::WrongField { wanted, given } => (0, wanted, given),
            Self::WrongArgument { index, wanted, given } => (index as i64 + 1, wanted, given),
            Self::MissingArgument(index) | Self::BadArgument(index) => (index as i64 + 1, Kind::Null, Kind::Null),
            Self::Module(reason) => (reason as i64, Kind::Null, Kind::Null),
            _ => (0, Kind::Null, Kind::Null),
        };
        for piece in text.as_bytes().split_inclusive(|byte| matches!(byte, b'$' | b'#' | b'<' | b'>')) {
            let (words, mark) = piece.split_at(piece.len() - 1);
            write(words);
            match mark {
                b"$" if subject.is_empty() => write(Self::NAMELESS),
                b"$" => {
                    // At most three bytes back, where a letter starts.
                    let ends = (SUBJECT - 3..=SUBJECT).rev();
                    let mut ends = ends.filter(|end| subject.get(*end).is_some_and(|byte| byte & 0xc0 != 0x80));
                    write(ends.next().and_then(|end| subject.get(..end)).unwrap_or(subject));
                }
                b"#" => write(Digits::whole(number).text()),
                b"<" => write(wanted.name().as_bytes()),
                b">" => write(given.name().as_bytes()),
                last => write(last),
            }
        }
    }

    /// The kind of error that this is to a script, such as `"TypeError"`.
    pub fn error(self) -> &'static str {
        self.kind().text()
    }
}

/// The bytes of a subject that a message has room for.
const SUBJECT: usize = 48;

/// An error on its way up. What went wrong is in the memory of the script, so that handing it on takes no code.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Raised;
