// SPDX-License-Identifier: GPL-3.0-only

//! Talks to the oracle, the C program that has Momentum's code inside.

use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde::de::DeserializeOwned;
use serde_json::Value;

pub struct Oracle {
    folder: PathBuf,
    program: Child,
    questions: ChildStdin,
    answers: BufReader<ChildStdout>,
    troubles: Vec<String>,
}

/// Why an answer is not recorded. All of these are defects of Momentum, or of a question that no Flipper would ask.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Momentum stopped the device, or would have hung.
    Crash(String),
    /// C does not say what comes out, so the Flipper may answer something else.
    Undefined(String),
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Crash(place) => write!(f, "crash: {place}"),
            Self::Undefined(places) => write!(f, "undefined in C: {places}"),
        }
    }
}

impl Oracle {
    pub fn start(folder: &Path) -> Self {
        let path = folder.join("oracle");
        let mut program = Command::new(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("{}: {error}. Run make -C tools/oracle", path.display()));
        Self {
            folder: folder.to_owned(),
            questions: program.stdin.take().expect("it is piped"),
            answers: BufReader::new(program.stdout.take().expect("it is piped")),
            program,
            troubles: Vec::new(),
        }
    }

    /// A folder or file of Momentum's source.
    pub fn momentum(&self, path: &str) -> PathBuf {
        self.folder.join("momentum").join(path)
    }

    /// Asks one question. A refused one is a mistake in the recorder.
    pub fn ask<T: DeserializeOwned>(&mut self, question: &str) -> Result<T, Trouble> {
        writeln!(self.questions, "{question}").expect("the oracle listens");
        let mut line = String::new();
        self.answers.read_line(&mut line).expect("the oracle answers");
        let answer: Value = serde_json::from_str(&line).unwrap_or_else(|error| panic!("{error}: {line}"));

        if let Some(reason) = answer.get("refused") {
            panic!("the oracle refused: {reason}. The question was: {question}");
        }
        for assert in answer.get("asserts").and_then(Value::as_array).into_iter().flatten() {
            self.note(format!("furi_assert fails at {assert}: {}", shorten(question)));
        }
        let trouble = if let Some(what) = answer.get("crash") {
            Trouble::Crash(format!("{what} at {}", answer.get("at").unwrap_or(&Value::Null)))
        } else if let Some(places) = answer.get("undefined") {
            Trouble::Undefined(places.to_string())
        } else {
            return Ok(serde_json::from_value(answer).unwrap_or_else(|error| panic!("{error}: {line}")));
        };
        self.note(format!("{trouble}: {}", shorten(question)));
        Err(trouble)
    }

    /// Writes down something that a person has to look at.
    pub fn note(&mut self, trouble: String) {
        self.troubles.push(trouble);
    }

    /// Ends the program, and gives what was written down.
    pub fn finish(mut self) -> Vec<String> {
        drop(self.questions);
        let status = self.program.wait().expect("it ends when nobody asks");
        assert!(status.success(), "the oracle ended with {status}");
        self.troubles
    }
}

fn shorten(question: &str) -> String {
    match question.char_indices().nth(400) {
        Some((end, _)) => format!("{}...", &question[..end]),
        None => question.to_owned(),
    }
}
