// SPDX-License-Identifier: GPL-3.0-only

//! DESFire, bank cards and ST25TB: made-up cards that both readers read whole, and the files of them. The reasons are in the
//! README of the oracle, under "NFC".

mod desfire;
mod emv;
mod files;
mod st25tb;

use oxiflipper_files::Error;
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Ats, CardA, Talk};
use oxiflipper_nfc::file::{Load, Stored, load};
use oxiflipper_nfc::{Card, Frame, Protocol, Reply, Technology, Trouble, a};
use serde_json::Value;

use crate::chance::Chance;
use crate::nfc_base::{heard_frame, text, written};
use crate::oracle::{Crash, Oracle};
use crate::tally::Tally;

pub fn compare(oracle: &mut Oracle, chance: &mut Chance, scale: usize) -> Vec<Tally> {
    vec![
        desfire::readings(oracle, chance, 2 * scale),
        emv::readings(oracle, chance, 4 * scale),
        st25tb::readings(oracle, chance, scale),
        st25tb::writings(oracle, chance, 4 * scale),
        files::files(oracle, chance, 40 * scale),
    ]
}

/// What Momentum made of a card.
struct Theirs {
    is_success: bool,
    error: u64,
    /// The file, without the lines that every file starts with.
    lines: Option<Vec<String>>,
}

/// Momentum's program talks to a card until it has no question left. It is asked again with one answer more each time.
fn talk_to(oracle: &mut Oracle, question: &str, card: &mut dyn Card) -> Result<Value, Crash> {
    let mut answers: Vec<String> = Vec::new();
    card.field_lost();
    loop {
        let answer = oracle.ask(&format!("nfc-desfire {question} {}", answers.join(" ")))?;
        let lines = answer["talk"].as_array().expect("there is a talk");
        let mut count = 0;
        let mut is_off = false;
        let next = lines.iter().filter_map(Value::as_str).find_map(|line| match line.strip_prefix("reader ") {
            Some(_) if count < answers.len() => {
                count += 1;
                is_off = false;
                None
            }
            None => {
                is_off |= line == "off";
                None
            }
            asked => asked,
        });
        let Some(next) = next else { return Ok(answer) };
        if is_off {
            card.field_lost();
        }
        let reply = card.heard(&heard_frame(next));
        answers.push(if let Reply::Send { frame, .. } = reply { written(frame) } else { "-".into() });
    }
}

fn read_by_momentum(oracle: &mut Oracle, kind: &str, card: &mut dyn Card) -> Result<Theirs, Crash> {
    let answer = talk_to(oracle, &format!("read {kind}"), card)?;
    Ok(Theirs {
        is_success: answer["success"] == true,
        error: answer["error"].as_u64().unwrap_or_default(),
        lines: answer.get("saved").and_then(Value::as_str).map(own_lines),
    })
}

fn is_found_by_momentum(oracle: &mut Oracle, kind: &str, card: &mut dyn Card) -> bool {
    let answer = talk_to(oracle, &format!("find {kind}"), card);
    answer.unwrap_or_else(|Crash(place)| panic!("Momentum stopped at {place} while it looked for a card"))["found"]
        == true
}

fn own_lines(file: &str) -> Vec<String> {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).map(str::to_owned).collect()
}

const CARD: a::Identity =
    a::Identity { uid: a::Uid::Seven([4, 0x11, 0x22, 0x33, 0x44, 0x55, 0x80]), atqa: [0x03, 0x44], sak: 0x20 };

/// The lines of its file that say how it talks.
const CARD_LINES: [&str; 12] = [
    "# UID is common for all formats",
    "UID: 04 11 22 33 44 55 80",
    "# ISO14443-3A specific data",
    "ATQA: 03 44",
    "SAK: 20",
    "# ISO14443-4A specific data",
    "T0: 78",
    "TA(1): 77",
    "TB(1): 81",
    "TC(1): 02",
    "T1...Tk: 80",
    "",
];

fn first_lines(kind: &str) -> Vec<String> {
    let start = ["Filetype: Flipper NFC device".into(), "Version: 4".into(), format!("Device type: {kind}")];
    let card = CARD_LINES.iter().filter(|line| !line.is_empty()).map(|line| (*line).to_owned());
    start.into_iter().chain(card).collect()
}

/// A card that takes frames of 256 bytes, because Momentum's readers say everything in one.
fn chip<A: Application>(application: A) -> a::Chip<Answering<A>> {
    let ats = Ats::new(&[6, 0x78, 0x77, 0x81, 0x02, 0x80]).expect("a right one");
    a::Chip::new(CARD, Answering::new(ats, application))
}

/// More steps than any card here needs.
const ENDLESS: usize = 100_000;

/// Our reader reads the card, in good air.
fn read<T: Talk>(talk: T, card: &mut dyn Card) -> (Result<(), Trouble>, CardA, T) {
    card.field_lost();
    let mut reader = a::Reader::new(Asking::new(talk));
    let is_over = meet(&mut reader, &mut [(Technology::A, card)], |_: &Frame| Harm::None, ENDLESS);
    assert!(is_over, "a reader that never ends");
    let result = reader.result().expect("it is over");
    let identity = *reader.identity().expect("it is there");
    let asking = reader.into_dialog();
    let ats = asking.ats().clone();
    (result, CardA { identity, ats }, asking.into_talk())
}

fn save(card: &impl Stored) -> Vec<String> {
    own_lines(&text(card))
}

fn open_file<L: Load>(file: &str, protocol: Protocol, mut card: L) -> Result<L, Error> {
    load(file.as_bytes(), protocol, &mut card)?;
    Ok(card)
}

/// The lines that only one of two files has.
fn only_in<'a>(these: &'a [String], those: &'a [String]) -> impl Iterator<Item = &'a str> {
    these.iter().filter(|line| !those.contains(line)).map(String::as_str)
}
