// SPDX-License-Identifier: GPL-3.0-only

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::Value;

/// The C program that has Momentum's code inside.
pub struct Oracle {
    program: Child,
    questions: ChildStdin,
    answers: BufReader<ChildStdout>,
    asked: usize,
}

/// Where Momentum stopped the device.
#[derive(PartialEq, Eq)]
pub struct Crash(pub String);

impl Oracle {
    pub fn start() -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/oracle/oracle");
        let mut program = Command::new(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("{}: {error}. Run make -C tools/oracle", path.display()));
        Self {
            questions: program.stdin.take().expect("it is piped"),
            answers: BufReader::new(program.stdout.take().expect("it is piped")),
            program,
            asked: 0,
        }
    }

    pub fn ask(&mut self, question: &str) -> Result<Value, Crash> {
        self.asked += 1;
        writeln!(self.questions, "{question}").expect("the oracle listens");
        let mut line = String::new();
        self.answers.read_line(&mut line).expect("the oracle answers");
        let answer: Value = serde_json::from_str(&line).unwrap_or_else(|error| panic!("{error}: {line}"));
        // A refused question is a mistake here, and an undefined answer says nothing about the Flipper.
        for bad in ["refused", "undefined"] {
            assert!(answer.get(bad).is_none(), "{answer} to {question}");
        }
        match answer.get("crash") {
            Some(what) => Err(Crash(answer["at"].as_str().unwrap_or(&what.to_string()).to_owned())),
            None => Ok(answer),
        }
    }

    /// Ends the program, and says how much it was asked.
    pub fn finish(mut self) -> usize {
        drop(self.questions);
        let status = self.program.wait().expect("it ends when nobody asks");
        assert!(status.success(), "the oracle ended with {status}");
        self.asked
    }
}
