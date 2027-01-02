// SPDX-License-Identifier: GPL-3.0-only

//! What a file is written in, and the reader that it takes.
//!
//! There is one parser, and it is compiled once for each [`Grammar`]. In the one for JavaScript every question about types
//! has its answer when it is compiled, so nothing of them is left there. On the device a script that has none does not pay
//! for them with its memory.

/// What a reader works in, when there is so much: enough for a file of 98 KB with 1,000 names.
pub const SCRATCH: usize = 16 * 1024;
/// The least that it has, which is enough for most files.
pub const LEAST_SCRATCH: usize = 4 * 1024;

/// The language of a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    JavaScript,
    TypeScript,
}

impl Language {
    /// What the end of a name says. Only TypeScript has one of its own.
    pub fn of(file: &[u8]) -> Self {
        let has_types = [".ts", ".mts", ".cts"].iter().any(|end| file.ends_with(end.as_bytes()));
        if has_types { Self::TypeScript } else { Self::JavaScript }
    }
}

/// A [`Language`] as a type, for the [`File`](crate::File) that is read in it.
pub trait Grammar {
    const HAS_TYPES: bool;
}

pub struct JavaScript;

impl Grammar for JavaScript {
    const HAS_TYPES: bool = false;
}

/// JavaScript with types, which the reader goes over.
pub struct TypeScript;

impl Grammar for TypeScript {
    const HAS_TYPES: bool = true;
}
