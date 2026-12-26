// SPDX-License-Identifier: GPL-3.0-only

use std::{
    fmt, io,
    path::{Path, PathBuf},
};

/// Something to know about files of a theme, in words for whoever drew them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Problem {
    /// As they are called in the folder of the person, from the theme on. More than one has the same problem.
    pub files: Vec<String>,
    pub kind: Kind,
    /// What is wrong, and how to put it right.
    pub says: String,
}

/// The worst first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    /// It cannot be packed, so the theme is not written.
    Stops,
    /// It is packed, and the device does not show it, or not as it was drawn.
    Wrong,
    /// It may be what the person wants.
    Note,
}

impl Kind {
    /// For a program.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stops => "STOPS",
            Self::Wrong => "WRONG",
            Self::Note => "NOTE",
        }
    }
}

/// All that was found. Files with the same problem are told in one.
#[derive(Clone, Default, Debug)]
pub struct Problems(Vec<Problem>);

impl Problems {
    pub fn add(&mut self, kind: Kind, file: &str, says: impl Into<String>) {
        let says = says.into();
        match self.0.iter_mut().find(|problem| problem.kind == kind && problem.says == says) {
            Some(same) if same.files.iter().any(|other| other == file) => {}
            Some(same) => same.files.push(file.to_owned()),
            None => self.0.push(Problem { files: vec![file.to_owned()], kind, says }),
        }
    }

    /// Whether more than a note was said about it.
    pub fn knows(&self, file: &str) -> bool {
        self.0.iter().any(|problem| problem.kind != Kind::Note && problem.files.iter().any(|other| other == file))
    }

    pub fn into_sorted(mut self) -> Vec<Problem> {
        self.0.sort_by(|one, other| (one.kind, &one.files).cmp(&(other.kind, &other.files)));
        self.0
    }
}

/// Why nothing could be done with a folder.
#[derive(Debug)]
pub struct Error {
    pub path: PathBuf,
    pub why: io::Error,
}

impl Error {
    /// In words of ours, without a dot at the end.
    pub fn new(path: &Path, why: impl Into<String>) -> Self {
        Self { path: path.to_owned(), why: io::Error::other(why.into()) }
    }

    /// For `map_err`.
    pub fn at(path: &Path) -> impl FnOnce(io::Error) -> Self {
        move |why| Self { path: path.to_owned(), why }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.why)
    }
}

impl std::error::Error for Error {}
