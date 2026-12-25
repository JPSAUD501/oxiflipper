// SPDX-License-Identifier: GPL-3.0-only

/// What is wrong with a file, and where, so that a person can find it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error {
    /// The first line is 1. When something is missing, it is the line where it was still not there.
    pub line: u32,
    pub fault: Fault,
}

/// What can be wrong with any of these files. All formats share it, so it is put into words in one place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// It is a file of another kind.
    OtherKind,
    /// It is the right kind, in a version that is not known.
    OtherVersion(u32),
    /// A field that has to be there is not. This is its key.
    Missing(&'static str),
    /// The value names something that is not known, such as a protocol.
    Unknown,
    /// The value is not UTF-8.
    NotText,
    NotNumber,
    /// A byte is two digits from 0 to F.
    NotHex,
    /// It is neither `true` nor `false`.
    NotSwitch,
    /// It is what it should be, and cannot be that much or that little.
    OutOfRange,
    /// The text, or one of its words, does not fit in the memory there is for it.
    TooLong,
    TooFew,
    TooMany,
}
