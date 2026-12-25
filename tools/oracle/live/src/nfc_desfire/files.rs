// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Fault};
use oxiflipper_golden::quote;
use oxiflipper_nfc::Protocol;
use serde_json::Value;

use super::{desfire, emv, only_in, open_file, own_lines, st25tb};
use crate::chance::Chance;
use crate::nfc_base::files::damage;
use crate::nfc_base::text;
use crate::oracle::{Crash, Oracle};
use crate::tally::Tally;

const NAMES: [&str; 3] = ["Cardholder name", "Application name", "Application label"];

/// What is half a byte in the settings of the keys of a DESFire.
const HALVES: [&str; 3] = [" Change Key ID", " Flags", " Max Keys"];

/// The most letters that Momentum has room for in the names of an application.
const LONGEST_NAME: usize = 16;

/// Files of the three kinds, whole and damaged: opened, and saved again.
pub fn files(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Files, opened and saved again");
    for i in 0..count {
        let (kind, whole) = match i % 3 {
            0 => ("DESFire", desfire::a_card(chance).lines().join("\n") + "\n"),
            1 => ("EMV", emv::a_part(chance, 0).lines().join("\n") + "\n"),
            _ => ("ST25TB", text(&st25tb::a_card(chance))),
        };
        let (what, file) = if i % 5 == 0 { ("whole", whole.clone()) } else { damage(chance, &whole) };
        let theirs = saved_by_momentum(oracle, &file);
        let ours = save_again(kind, &file).map(|file| own_lines(&file));
        let pair = Pair { kind, whole: &whole, file: &file };
        let why = match (&ours, &theirs) {
            (Err(_), Ok(None)) => {
                tally.same(format!("{kind}, {what}: both refuse it"));
                continue;
            }
            (Ok(ours), Ok(Some(theirs))) if of_both(ours) == *theirs => {
                tally.same(format!("{kind}, {what}: the same card"));
                continue;
            }
            (Err(error), Ok(Some(theirs))) => pair.why_we_refuse(error, theirs),
            (Ok(ours), Ok(None)) => pair.why_they_refuse(oracle, ours),
            (Ok(ours), Ok(Some(theirs))) => pair.why_they_differ(ours, theirs),
            (_, Err(_)) => None,
        };
        tally.differ(&format!("{kind}, {what}"), why, || {
            let line = pair.new_line();
            match (&ours, &theirs) {
                (_, Err(Crash(place))) => format!("{line:?}: it stopped at {place}"),
                (Err(error), _) => format!("{line:?}: we say {:?}", error.fault),
                (Ok(ours), Ok(None)) => {
                    let whole = own_lines(&whole);
                    let changed: Vec<_> = only_in(ours, &whole).chain(only_in(&whole, ours)).collect();
                    format!("{line:?}: only we open it, where these changed: {changed:?}")
                }
                (Ok(ours), Ok(Some(theirs))) => format!(
                    "{line:?}: ours {:?}, theirs {:?}",
                    only_in(ours, theirs).collect::<Vec<_>>(),
                    only_in(theirs, ours).collect::<Vec<_>>()
                ),
            }
        });
    }
    tally
}

/// A file as it was, and what became of it.
struct Pair<'a> {
    kind: &'a str,
    whole: &'a str,
    file: &'a str,
}

impl<'a> Pair<'a> {
    /// Where the damage is: the first line that was not in this place before.
    fn new_line(&self) -> &'a str {
        let mut lines = self.file.lines().zip(self.whole.lines().map(Some).chain(std::iter::repeat(None)));
        lines.find(|(now, before)| Some(*now) != *before).map_or("", |(now, _)| now)
    }

    /// The lines that changed places, when that is all that happened.
    fn moved(&self) -> Vec<&'a str> {
        let pairs = self.whole.lines().zip(self.file.lines()).filter(|(before, now)| before != now);
        match pairs.collect::<Vec<_>>()[..] {
            [(a, b), (c, d)] if (a, b) == (d, c) => vec![a, b],
            _ => Vec::new(),
        }
    }

    fn has(&self, key: &str) -> bool {
        self.file.lines().any(|line| key_of(line) == key)
    }

    fn why_we_refuse(&self, error: &Error, theirs: &[String]) -> Option<&'static str> {
        let line = self.new_line();
        let value = line.split_once(':').map_or("", |(_, value)| value);
        let is_there = |line: &str| theirs.iter().any(|of_theirs| of_theirs == line);
        match error.fault {
            _ if is_own(line) => Some("only Momentum opens it, because it passes over the lines that are ours"),
            _ if is_glued(line) => Some("only Momentum opens it, and drops the letter after a colon without a space"),
            Fault::TooMany => Some("only Momentum opens it, and drops the bytes that are too many"),
            Fault::OutOfRange if self.kind == "DESFire" && HALVES.iter().any(|key| key_of(line).ends_with(key)) => {
                Some("only Momentum opens it, with a whole byte where a card only has a half")
            }
            Fault::Missing("T0") => Some("only Momentum opens it, and drops what an ATS without its first byte says"),
            Fault::NotSwitch => Some("only Momentum opens it, and takes every word but one for false"),
            Fault::NotNumber if value.trim().starts_with(|letter: char| letter.is_ascii_digit()) => {
                Some("only Momentum opens it, and drops what comes after the digits of a number")
            }
            Fault::NotHex if value.split(' ').any(|word| word.len() > 2) => {
                Some("only Momentum opens it, and drops all but two letters of a word")
            }
            Fault::Missing(_) if !self.moved().is_empty() && !self.whole.lines().all(is_there) => {
                Some("only Momentum opens it, without what comes before a line that is out of its place")
            }
            _ => None,
        }
    }

    fn why_they_refuse(&self, oracle: &mut Oracle, ours: &[String]) -> Option<&'static str> {
        let has_no_settings = |line: &String| line.contains(" File ") && line.contains(" Not Read: F5 ");
        if ours.iter().any(has_no_settings) {
            return Some("only we open it, because a file without its settings has no lines in Momentum's");
        }
        // It has to be the card that Momentum finds when every line is there and in its place.
        let is_opened = |oracle: &mut Oracle, file: &str| saved_by_momentum(oracle, file) == Ok(Some(of_both(ours)));
        if is_opened(oracle, self.whole) {
            return Some("only we open it, because no line has to come before another");
        }
        let moved = self.moved();
        let whole = own_lines(&save_again(self.kind, self.whole).expect("it is whole"));
        let is_moved = |line: &str| moved.iter().any(|moved| key_of(moved) == key_of(line));
        if !moved.is_empty() && only_in(ours, &whole).chain(only_in(&whole, ours)).all(is_moved) {
            return Some("only we open it, with a line that is out of its place there, or without it");
        }
        let is_nameless = self.kind == "EMV" && NAMES.iter().any(|name| !self.has(name));
        let again = save_again(self.kind, self.file).expect("we opened it before");
        (is_nameless && is_opened(oracle, &again)).then_some("only we open it, because a bank card needs no name")
    }

    fn why_they_differ(&self, ours: &[String], theirs: &[String]) -> Option<&'static str> {
        let line = self.new_line();
        if is_glued(line) {
            return Some("Momentum drops the letter after a colon without a space");
        }
        let is_long = line.split_once(": ").is_some_and(|(_, value)| value.len() > LONGEST_NAME);
        if self.kind == "EMV" && NAMES[1..].contains(&key_of(line)) && is_long {
            return Some("a name that is too long goes over what Momentum has after it");
        }
        let moved = self.moved();
        let place = |key: &str| self.file.lines().position(|line| key_of(line) == key);
        // Momentum goes on from the line that it found, so whatever is before one that came late is not there for it.
        let is_before_late =
            |list: usize| moved.first().and_then(|late| place(key_of(late))).is_some_and(|late| late >= list);
        let is_unlisted = |line: &str| {
            let scope = line.split_once(" File ").map(|(scope, _)| scope);
            scope.is_some_and(|scope| place(&format!("{scope} File IDs")).is_none_or(is_before_late))
        };
        let are_ours_alone = only_in(theirs, ours).next().is_none();
        (are_ours_alone && only_in(&of_both(ours), theirs).all(is_unlisted)).then_some(
            "only we have the files of an application whose list is not there, or before a line that came too late",
        )
    }
}

/// The first words of a line.
fn key_of(line: &str) -> &str {
    line.split_once(':').map_or(line, |(key, _)| key)
}

fn is_glued(line: &str) -> bool {
    line.split_once(':').is_some_and(|(_, value)| !value.starts_with(' '))
}

/// Without the lines that only we have, which Momentum passes over.
fn of_both(ours: &[String]) -> Vec<String> {
    ours.iter().filter(|line| !is_own(line)).cloned().collect()
}

fn is_own(line: &str) -> bool {
    let starts = ["Transaction ", "Last online ", "Read to the end"];
    starts.iter().any(|start| line.starts_with(start)) || line.contains(" Not Read") || line.contains(" Part: ")
}

fn saved_by_momentum(oracle: &mut Oracle, file: &str) -> Result<Option<Vec<String>>, Crash> {
    let answer = oracle.ask(&format!("nfc file {}", quote(file.as_bytes())))?;
    Ok(answer.get("saved").and_then(Value::as_str).map(own_lines))
}

fn save_again(kind: &str, file: &str) -> Result<String, Error> {
    let whole = "a card that was loaded is whole";
    Ok(match kind {
        "DESFire" => {
            let mut room = vec![0; oxiflipper_desfire::Memory::ROOM_8K];
            let loading = oxiflipper_desfire::Loading::new(oxiflipper_desfire::Memory::new(&mut room));
            let card = open_file(file, Protocol::Desfire, loading)?;
            text(&oxiflipper_desfire::Saved(&card.talk().expect(whole), card.memory()))
        }
        "EMV" => {
            let card = open_file(file, Protocol::Emv, oxiflipper_emv::Loading::default())?;
            text(&oxiflipper_emv::Saved(&card.talk().expect(whole), card.card()))
        }
        _ => text(open_file(file, Protocol::St25tb, oxiflipper_st25tb::Loading::default())?.memory()),
    })
}
