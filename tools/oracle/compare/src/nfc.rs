// SPDX-License-Identifier: GPL-3.0-only

//! Puts a card of ours in front of a reader of Momentum.

use std::fmt;

use serde::Deserialize;

use crate::{Oracle, Trouble};

/// What a card hears.
#[derive(Debug)]
pub struct Heard<'a> {
    /// As the README of the oracle writes a frame.
    pub frame: &'a str,
    /// The field went away before it, so the card starts again.
    pub starts_again: bool,
}

/// What a card says to that, in the words of the README of the oracle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Written like [`Heard::frame`].
    Frame(String),
    Silence,
    /// Only the start of a frame of ISO15693 came.
    Incomplete,
    /// What came is no frame of ISO15693.
    BadFormat,
}

impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Frame(frame) => frame,
            Self::Silence => "silence",
            Self::Incomplete => "incomplete",
            Self::BadFormat => "bad-format",
        })
    }
}

#[derive(Deserialize)]
struct Talk {
    talk: Vec<String>,
    ends: String,
}

/// Lets `reader`, which is a question such as `nfc read EMV` or `nfc scan`, ask a card until it has no more questions.
///
/// It gives the whole question, with the answers of the card, which can be asked again for all that the reader says.
pub fn answer_reader(
    oracle: &mut Oracle,
    reader: &str,
    mut card: impl FnMut(Heard<'_>) -> Answer,
) -> Result<String, Trouble> {
    let mut question = format!("{reader} answers");
    loop {
        // Every question starts a reader anew, so it hears all the answers until now.
        let Talk { talk, ends } = oracle.ask(&question)?;
        if ends != "waits" {
            return Ok(question);
        }
        let mut last = talk.iter().rev();
        let asked = last.next().and_then(|line| line.strip_prefix("> ")).expect("it waits for an answer");
        // After the frame comes how long the reader waits.
        let frame = asked.split(' ').next().unwrap_or(asked);
        let starts_again = last.find(|line| !line.starts_with('*')).is_none_or(|line| line == "off");
        let answer = card(Heard { frame, starts_again });
        question.push_str(&format!(" {answer}"));
    }
}
