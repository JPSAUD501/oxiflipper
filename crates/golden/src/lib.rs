// SPDX-License-Identifier: GPL-3.0-only

//! Momentum's recorded answers, for the tests of our protocols. The files are in `recorded`, and are made by
//! `tools/oracle`, whose README says what the fields of each one mean. Those of the external apps, in `recorded/apps`,
//! are made by `tools/codes`, but for an app without a license, whose recorder stays out of this repository.
//!
//! ```
//! for case in oxiflipper_golden::open("infrared/decode").cases() {
//!     let pulses: Vec<i32> = case.pulses("pulses");
//!     let messages: Vec<&str> = case.all("message").collect();
//!     // Feed the pulses to our decoder, and compare what it says with the messages.
//! }
//! ```
//!
//! This crate is only for tests. A file or a field that is not there is a mistake in the test, so it panics.

#![forbid(unsafe_code)]

mod pulses;
mod text;

use std::fmt;
use std::path::{Path, PathBuf};

pub use pulses::{pack_pulses, unpack_pulses};
pub use text::{quote, unquote};

/// One recorded file: a comment that says where it comes from, and its cases.
#[derive(Debug, Default)]
pub struct Golden {
    comment: Vec<String>,
    cases: Vec<Case>,
}

/// One question and its answer. A field can be there more than once, and the order counts.
#[derive(Debug)]
pub struct Case {
    name: String,
    fields: Vec<(String, String)>,
}

/// Where the recorded files are.
pub fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("recorded")
}

/// Opens a recorded file by its name, such as `infrared/decode`.
pub fn open(name: &str) -> Golden {
    let path = folder().join(name).with_extension("golden");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    Golden::parse(&text)
}

impl Golden {
    pub fn new(comment: &str) -> Self {
        Self { comment: comment.lines().map(str::to_owned).collect(), cases: Vec::new() }
    }

    pub fn parse(text: &str) -> Self {
        let mut golden = Self::default();
        for (number, line) in text.lines().enumerate() {
            if let Some(comment) = line.strip_prefix("# ") {
                golden.comment.push(comment.to_owned());
            } else if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
                golden.cases.push(Case::new(name));
            } else if let (Some(case), Some((key, value))) = (golden.cases.last_mut(), line.split_once(": ")) {
                case.add(key, value);
            } else {
                assert!(line.is_empty(), "line {} is not a comment, a case or a field: {line}", number + 1);
            }
        }
        golden
    }

    pub fn cases(&self) -> &[Case] {
        &self.cases
    }

    pub fn into_cases(self) -> Vec<Case> {
        self.cases
    }

    pub fn add(&mut self, case: Case) {
        assert!(self.cases.iter().all(|other| other.name != case.name), "two cases are called {}", case.name);
        self.cases.push(case);
    }
}

impl fmt::Display for Golden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for line in &self.comment {
            writeln!(f, "# {line}")?;
        }
        for case in &self.cases {
            writeln!(f, "\n[{}]", case.name)?;
            for (key, value) in &case.fields {
                writeln!(f, "{key}: {value}")?;
            }
        }
        Ok(())
    }
}

impl Case {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), fields: Vec::new() }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn add(&mut self, key: &str, value: impl fmt::Display) {
        let value = value.to_string();
        assert!(!value.contains('\n'), "{}: {key} has more than one line. Quote it", self.name);
        self.fields.push((key.to_owned(), value));
    }

    /// Every field, in order.
    pub fn fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.fields.iter().map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// Every value of a field that can be there any number of times.
    pub fn all<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> {
        self.fields().filter(move |(other, _)| *other == key).map(|(_, value)| value)
    }

    pub fn find(&self, key: &str) -> Option<&str> {
        self.fields().find(|(other, _)| *other == key).map(|(_, value)| value)
    }

    pub fn get(&self, key: &str) -> &str {
        self.find(key).unwrap_or_else(|| panic!("{} has no {key}", self.name))
    }

    /// How long the signal was high (positive) or low (negative), in microseconds.
    pub fn pulses(&self, key: &str) -> Vec<i32> {
        unpack_pulses(self.get(key))
    }

    /// Bytes that were written as hex.
    pub fn hex(&self, key: &str) -> Vec<u8> {
        let digits = self.get(key);
        let digit = |i: usize| digits.get(i..i + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        (0..digits.len())
            .step_by(2)
            .map(|i| digit(i).unwrap_or_else(|| panic!("{}: {key} is not hex: {digits}", self.name)))
            .collect()
    }

    /// The content of a file or another text that is quoted, byte by byte.
    pub fn quoted(&self, key: &str) -> Vec<u8> {
        unquote(self.get(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded(folder: &Path, files: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).expect("the folder is there").flatten() {
            let path = entry.path();
            if path.is_dir() {
                recorded(&path, files);
            } else {
                files.push(path);
            }
        }
    }

    /// What the recorder wrote is what a test reads, and nobody changed a file by hand into something else.
    #[test]
    fn every_recorded_file_reads_back_as_it_is() {
        let mut files = Vec::new();
        recorded(&folder(), &mut files);
        for path in files {
            let text = std::fs::read_to_string(&path).expect("the file is text");
            let golden = Golden::parse(&text);
            assert_eq!(golden.to_string(), text, "{}", path.display());
            for (_, value) in golden.cases().iter().flat_map(Case::fields) {
                if value.contains(" / ") && !value.starts_with('"') {
                    assert_eq!(pack_pulses(&unpack_pulses(value)), value, "{}", path.display());
                } else if value.starts_with('"') && value.ends_with('"') {
                    assert_eq!(quote(&unquote(value)), value, "{}", path.display());
                }
            }
        }
    }
}
