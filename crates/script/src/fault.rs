// SPDX-License-Identifier: GPL-3.0-only

use crate::value::Kind;

/// Why a script stopped. The name, the text or the piece of the file that it is about is the
/// [subject](crate::Script::subject).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// The file makes no sense from the subject on.
    Syntax,
    /// A part of JavaScript that scripts for the Flipper do not have.
    Unsupported(Missing),
    /// A file has at most 62 KB of code and 1024 digits in a number, and its names and the brackets that are open fit in the
    /// memory of its [reader](crate::Reader). A call has at most 255 arguments, or
    /// 16,383 with `apply`. One search for a name compares no more bytes than the script has.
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
}

/// What scripts for the Flipper do not have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

/// An error on its way up. What went wrong is in the memory of the script, so that handing it on takes no code.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Raised;

/// Why a script stopped: for a reason of the language, or for one of the module that it called.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure<E> {
    Script(Fault),
    Module(E),
}

impl<E> From<Fault> for Failure<E> {
    fn from(fault: Fault) -> Self {
        Self::Script(fault)
    }
}
