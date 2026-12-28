// SPDX-License-Identifier: GPL-3.0-only

//! The log of a Flipper as it grows. Each time it asks for what came after the last line that it has.

use clap::{Arg, ArgMatches, Command, builder::PossibleValuesParser};
use oxiflipper_client::{
    Error,
    oxi::{Job, LogReadResult, job::State, job::found::Result as Found},
};
use serde_json::{Value, json};

const LEVELS: [&str; 6] = ["error", "warning", "info", "debug", "trace", "any"];
/// In milliseconds. It is the longest that the Flipper waits for a new line.
const WAIT: u32 = 60_000;

pub fn command() -> Command {
    Command::new("follow").about("Prints the log as it grows, until Ctrl+C or Back on the Flipper").arg(
        Arg::new("level").long("level").value_parser(PossibleValuesParser::new(LEVELS)).default_value("any").help(
            "This one, and what matters more. While you follow, the Flipper keeps the lines down to it too, also when \
                 its own setting has fewer. \"any\" is all that the setting has",
        ),
    )
}

pub fn level(typed: &ArgMatches) -> String {
    typed.get_one::<String>("level").map(|level| level.to_uppercase()).unwrap_or_default()
}

/// Goes on until a reading is stopped or fails, and gives that one.
pub fn follow(
    level: &str,
    mut read: impl FnMut(Value) -> Result<Option<Job>, Error>,
    mut each: impl FnMut(&LogReadResult),
) -> Result<Option<Job>, Error> {
    let mut after = 0;
    loop {
        let Some(job) = read(json!({ "after": after, "level": level, "wait_ms": WAIT }))? else { return Ok(None) };
        if let Some(Found::LogRead(new)) = job.found.as_ref().and_then(|found| found.result.as_ref()) {
            after = new.last;
            if !new.lines.is_empty() || new.lost > 0 {
                each(new);
            }
        }
        if job.state() != State::Done {
            return Ok(Some(job));
        }
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_client::oxi::job;

    use super::*;

    #[test]
    fn each_reading_goes_on_where_the_last_one_ended() {
        let read = |lines: &str, last, state: State| Job {
            state: state.into(),
            found: Some(Box::new(job::Found {
                result: Some(Found::LogRead(LogReadResult { lines: lines.into(), last, lost: 0 })),
            })),
            ..Job::default()
        };
        let mut answers = [
            read("1.000 I a: b\n", 4, State::Done),
            // Nothing came for a minute.
            read("", 4, State::Done),
            read("9.000 E c: d\n", 9, State::Done),
            read("", 9, State::Stopped),
        ]
        .into_iter();
        let (mut asked, mut lines) = (Vec::new(), String::new());
        let next = |request: Value| {
            asked.push(request["after"].as_u64());
            Ok(answers.next())
        };
        let end = follow("ANY", next, |new| lines += &new.lines).expect("nothing is lost");
        assert_eq!(end.map(|job| job.state()), Some(State::Stopped));
        assert_eq!(asked, [0, 4, 4, 9].map(Some));
        assert_eq!(lines, "1.000 I a: b\n9.000 E c: d\n");
    }
}
