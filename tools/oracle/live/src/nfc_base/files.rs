// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Fault, parts};
use oxiflipper_golden::quote;
use oxiflipper_nfc::blocks::{self, Ats};
use oxiflipper_nfc::file::{Head, HeadReader, Load, Stored, load, save};
use oxiflipper_nfc::{Protocol, a, b};
use serde_json::Value;

use super::{hex, never, spaced};
use crate::chance::Chance;
use crate::oracle::Oracle;
use crate::tally::Tally;

/// Files of the four kinds of cards that are only the base, whole and damaged: opened, and saved again.
pub fn files(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Files, opened and saved again");
    for i in 0..count {
        let whole = a_file(chance);
        let (what, file) = if i % 5 == 0 { ("whole", whole.clone()) } else { damage(chance, &whole) };
        let theirs = saved_by_momentum(oracle, &file);
        let ours = save_again(file.as_bytes());
        let why = match (&ours, &theirs) {
            (Ok(ours), Some(theirs)) if ours == theirs => {
                tally.same(format!("{what}: the same card"));
                continue;
            }
            (Err(_), None) => {
                tally.same(format!("{what}: both refuse it"));
                continue;
            }
            (Err(error), Some(_)) => why_we_refuse(error, &file),
            // It has to be the card that Momentum finds when nobody moved a line.
            (Ok(ours), None) if what == SWAPPED && saved_by_momentum(oracle, &whole).as_ref() == Some(ours) => {
                Some("only we open it, because no line has to come before another")
            }
            _ => None,
        };
        tally.differ(what, why, || format!("{file:?}: ours {ours:?}, theirs {theirs:?}"));
    }
    tally
}

fn why_we_refuse(error: &Error, file: &str) -> Option<&'static str> {
    // Whoever looks for the first letter two places after a colon takes these for another value, or another key.
    let is_glued = file.lines().any(|line| line.split_once(':').is_some_and(|(_, value)| !value.starts_with(' ')));
    let mut values = file.lines().skip(3).filter_map(|line| line.split_once(": "));
    let is_long = values.any(|(_, value)| value.split(' ').any(|word| word.len() > 2));
    match error.fault {
        Fault::TooMany => Some("only Momentum opens it, and drops the bytes that are too many"),
        Fault::Missing("T0") => Some("only Momentum opens it, and drops what an ATS without its first byte says"),
        _ if is_glued => Some("only Momentum opens it, and drops the letter after a colon without a space"),
        Fault::NotHex if is_long => Some("only Momentum opens it, and drops all but two letters of a word"),
        _ => None,
    }
}

/// What a card can say about how it talks.
pub fn introductions(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("What a card says about how it talks");
    for _ in 0..count {
        let length = 1 + if chance.one_in(8) { 55 + chance.below(20) } else { chance.below(24) };
        let mut answer = chance.bytes(length);
        if !chance.one_in(4) {
            answer[0] = length as u8;
        }
        if length > 1 && chance.one_in(2) {
            answer[1] &= 0x7F;
        }
        let question = format!("nfc parse ats {}", hex(&answer));
        let theirs = oracle.ask(&question).unwrap_or_else(never);
        let theirs = theirs.get("saved").and_then(Value::as_str).and_then(after_the_base);
        let ours = Ats::new(&answer).and_then(|ats| {
            let identity = a::Identity { uid: a::Uid::Four([0; 4]), atqa: [0; 2], sak: 0 };
            after_the_base(&text(&blocks::CardA { identity, ats }))
        });
        if ours == theirs {
            tally.same(if ours.is_some() { "the same" } else { "both refuse it" });
            continue;
        }
        let is_long = ours.is_none() && answer.len() > 1 + Ats::LONGEST;
        let why = is_long.then_some("only Momentum takes more than 64 bytes");
        tally.differ("an answer", why, || format!("{}: ours {ours:?}, theirs {theirs:?}", hex(&answer)));
    }
    tally
}

fn after_the_base(saved: &str) -> Option<String> {
    saved.split_once("SAK: 00\n").map(|(_, rest)| rest.to_owned())
}

fn saved_by_momentum(oracle: &mut Oracle, file: &str) -> Option<String> {
    let answer = oracle.ask(&format!("nfc file {}", quote(file.as_bytes()))).unwrap_or_else(never);
    answer.get("saved").and_then(Value::as_str).map(str::to_owned)
}

pub fn text(card: &impl Stored) -> String {
    let mut writer = save(card);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is a text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn head(file: &[u8]) -> Result<Head, Error> {
    let mut reader = HeadReader::new();
    let mut head = None;
    parts(file, |part| {
        if head.is_none() {
            head = reader.read(&part)?;
        }
        Ok(())
    })?;
    head.ok_or(reader.missing())
}

fn save_again(file: &[u8]) -> Result<String, Error> {
    fn read<L: Load + Default>(file: &[u8], protocol: Protocol) -> Result<L, Error> {
        let mut card = L::default();
        load(file, protocol, &mut card)?;
        Ok(card)
    }

    let whole = "a card that was loaded is whole";
    let protocol = head(file)?.protocol;
    Ok(match protocol {
        Protocol::Iso14443_3a => text(&read::<a::Loading>(file, protocol)?.identity().expect(whole)),
        Protocol::Iso14443_3b => text(&read::<b::Loading>(file, protocol)?.identity().expect(whole)),
        Protocol::Iso14443_4a => text(&read::<blocks::Loading>(file, protocol)?.card().expect(whole)),
        Protocol::Iso14443_4b => text(&blocks::CardB(read::<b::Loading>(file, protocol)?.identity().expect(whole))),
        other => panic!("no damage makes a {other:?} out of these"),
    })
}

fn a_file(chance: &mut Chance) -> String {
    let version = chance.pick(&[2, 3, 4, 4, 4, 4]);
    let length = chance.pick(&[4, 7, 10]);
    let uid = spaced(&chance.bytes(length));
    let (atqa, sak) = (spaced(&chance.bytes(2)), spaced(&chance.bytes(1)));
    let start = format!("Filetype: Flipper NFC device\nVersion: {version}\n");
    let kind = if version < 4 { 0 } else { chance.below(4) };
    match kind {
        0 => {
            let name = if version < 4 { "UID" } else { "ISO14443-3A" };
            format!("{start}Device type: {name}\nUID: {uid}\nATQA: {atqa}\nSAK: {sak}\n")
        }
        1 => {
            let t0 = chance.byte() & 0x7F;
            let mut file =
                format!("{start}Device type: ISO14443-4A\nUID: {uid}\nATQA: {atqa}\nSAK: {sak}\nT0: {t0:02X}\n");
            for (at, name) in ["TA(1)", "TB(1)", "TC(1)"].iter().enumerate() {
                if t0 >> (4 + at) & 1 != 0 {
                    file += &format!("{name}: {}\n", spaced(&chance.bytes(1)));
                }
            }
            let history = chance.below(16);
            if history > 0 {
                file += &format!("T1...Tk: {}\n", spaced(&chance.bytes(history)));
            }
            file
        }
        kind => {
            let name = if kind == 2 { "ISO14443-3B" } else { "ISO14443-4B" };
            format!(
                "{start}Device type: {name}\nUID: {}\nApplication data: {}\nProtocol info: {}\n",
                spaced(&chance.bytes(4)),
                spaced(&chance.bytes(4)),
                spaced(&chance.bytes(3))
            )
        }
    }
}

pub const SWAPPED: &str = "two lines changed places";

/// Does something to one line after the first two that says something.
pub fn damage(chance: &mut Chance, file: &str) -> (&'static str, String) {
    let mut lines: Vec<String> = file.lines().map(str::to_owned).collect();
    let mut at = 2 + chance.below(lines.len() - 2);
    while !lines[at].contains(": ") {
        at = 2 + chance.below(lines.len() - 2);
    }
    let what = match chance.below(12) {
        0 => {
            lines.remove(at);
            "a line is gone"
        }
        1 => {
            lines.insert(at, lines[at].clone());
            "a line is there twice"
        }
        2 => {
            let other = 2 + chance.below(lines.len() - 2);
            lines.swap(at, other);
            SWAPPED
        }
        3 => {
            lines.insert(at, "# a comment".into());
            "a comment"
        }
        4 => {
            lines.insert(at, "Whatever: 1 2 3".into());
            "a line that nobody knows"
        }
        5 => {
            lines[at].pop();
            "a line without its last letter"
        }
        6 => {
            lines[at] += " 5A";
            "a byte too many"
        }
        7 => {
            let (key, value) = lines[at].split_once(": ").expect("every line has a key");
            lines[at] = format!("{key}: {}", value.to_lowercase());
            "small letters"
        }
        8 => return ("lines end as in Windows", lines.iter().map(|line| format!("{line}\r\n")).collect()),
        9 => {
            lines.insert(at, String::new());
            "an empty line"
        }
        10 => {
            let place = chance.below(lines[at].len());
            let letter = char::from(chance.pick(b"0123456789ABCDEFxyz:# "));
            lines[at].replace_range(place..=place, letter.encode_utf8(&mut [0; 4]));
            "another letter"
        }
        _ => {
            let whole = lines.join("\n") + "\n";
            let end = 40 + chance.below(whole.len() - 40);
            return ("cut off", whole[..end].to_owned());
        }
    };
    (what, lines.join("\n") + "\n")
}
