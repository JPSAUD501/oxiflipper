// SPDX-License-Identifier: GPL-3.0-only

//! Whole readings of DESFire, bank cards and ST25TB. The cards are made up here, and their numbers belong to nobody.

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes};

#[derive(Deserialize)]
struct Heard {
    talk: Vec<String>,
    success: Option<bool>,
    #[serde(default)]
    error: u8,
    saved: Option<String>,
    found: Option<bool>,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = desfire().iter().filter_map(|card| card.read(oracle, "desfire")).collect();
    book.write("nfc-desfire/desfire", cases);
    let cases = emv().iter().filter_map(|card| card.read(oracle, "emv")).collect();
    book.write("nfc-desfire/emv", cases);
    let cases = st25tb(oracle);
    book.write("nfc-desfire/st25tb", cases);
}

/// What a card says to each command, in the order in which a reader comes to them. The same command can be there more than
/// once: the card goes on from the last one that it answered.
struct Card {
    name: &'static str,
    says: Vec<(String, String)>,
    /// What it says to everything else. Nothing is silence.
    otherwise: &'static str,
}

/// How a card is chosen and says how it talks, by the beginning of the question.
const CHOOSING: [(&str, &str); 6] = [
    ("52/7", "4403"),
    ("9320", "88041122BF"),
    ("9370", "+04"),
    ("9520", "33445580A2"),
    ("9570", "+20"),
    ("E080", "+067577810280"),
];

impl Card {
    fn new(name: &'static str, otherwise: &'static str) -> Self {
        Self { name, says: Vec::new(), otherwise }
    }

    fn says(mut self, command: impl Into<String>, answer: impl Into<String>) -> Self {
        self.says.push((command.into(), answer.into()));
        self
    }

    /// Without the answers that come after this many.
    fn leaves_after(mut self, name: &'static str, count: usize) -> Self {
        self.says.truncate(count);
        Self { name, otherwise: "", ..self }
    }

    fn answer(&self, at: &mut usize, command: &str) -> &str {
        let next = (0..self.says.len()).map(|step| (*at + step) % self.says.len());
        for found in next {
            if self.says[found].0 == command {
                *at = found + 1;
                return &self.says[found].1;
            }
        }
        self.otherwise
    }

    /// Asks the oracle again with one answer more, until its reader has no question left.
    fn talk(&self, oracle: &mut Oracle, question: &str, has_blocks: bool) -> Option<Heard> {
        let mut answers: Vec<String> = Vec::new();
        let mut at = 0;
        let mut is_gone = false;
        let mut has_said_how_it_talks = false;
        loop {
            let heard: Heard = oracle.ask(&format!("nfc-desfire {question} {}", answers.join(" "))).ok()?;
            let asked = heard.talk.iter().filter_map(|line| line.strip_prefix("reader ")).nth(answers.len());
            let Some(asked) = asked.and_then(|line| line.split(' ').next()) else { return Some(heard) };
            let choosing = CHOOSING.iter().find(|(start, _)| has_blocks && asked.starts_with(start));
            answers.push(match (choosing, asked.len().checked_sub(4)) {
                _ if is_gone => "-".into(),
                // From then on it only hears blocks, and what wakes a card up is none.
                (Some(_), _) if has_said_how_it_talks => "-".into(),
                (Some((start, answer)), _) => {
                    has_said_how_it_talks = *start == "E080";
                    (*answer).into()
                }
                (None, Some(end)) => {
                    // A block starts with 02 or 03, and its answer has the same number.
                    let (start, command) = asked[..end].split_at(if has_blocks { 2 } else { 0 });
                    let answer = if matches!(start, "" | "02" | "03") { self.answer(&mut at, command) } else { "" };
                    is_gone = has_blocks && answer.is_empty() && start != "50";
                    if answer.is_empty() { "-".into() } else { format!("+{start}{answer}") }
                }
                (None, None) => "-".into(),
            });
        }
    }

    fn describe(&self) -> Case {
        let mut case = Case::new(self.name);
        for (command, answer) in &self.says {
            case.add("says", format!("{command} {answer}").trim_end());
        }
        case.add("otherwise", if self.otherwise.is_empty() { "-" } else { self.otherwise });
        case
    }

    fn read(&self, oracle: &mut Oracle, kind: &str) -> Option<Case> {
        let has_blocks = kind != "st25tb";
        let found = self.talk(oracle, &format!("find {kind}"), has_blocks)?;
        let heard = self.talk(oracle, &format!("read {kind}"), has_blocks)?;
        let mut case = self.describe();
        case.add("found", found.found?);
        add_questions(&mut case, &heard);
        case.add("success", heard.success?);
        case.add("error", heard.error);
        if let Some(saved) = &heard.saved {
            case.add("saved", quote(&bytes(saved)));
        }
        Some(case)
    }
}

/// What the reader sent. The answers follow from what the card says.
fn add_questions(case: &mut Case, heard: &Heard) {
    heard.talk.iter().filter_map(|line| line.strip_prefix("reader ")).for_each(|question| case.add("reader", question));
}

/// Made-up data that shows when something of it is in the wrong place.
fn data(first: u8, count: usize) -> String {
    (0..count).map(|at| format!("{:02X}", first.wrapping_add(at as u8))).collect()
}

/// Adds an answer that comes in frames of at most 59 bytes.
fn in_frames(mut card: Card, command: &str, data: &str) -> Card {
    let mut command = command.to_owned();
    let mut rest = data;
    while rest.len() > 118 {
        let (now, after) = rest.split_at(118);
        card = card.says(command, format!("AF{now}"));
        command = "AF".into();
        rest = after;
    }
    card.says(command, format!("00{rest}"))
}

/// The three frames of a version: the hardware, the software, and who and when.
fn version(card: Card, major: &str, storage: &str) -> Card {
    card.says("60", format!("AF040101{major}00{storage}05"))
        .says("AF", format!("AF040101{major}04{storage}05"))
        .says("AF", "0004112233445580BA555453500121")
}

fn desfire() -> Vec<Card> {
    const REFUSES: &str = "1C";
    let start = |name| {
        version(Card::new(name, REFUSES), "01", "18").says("6E", "00A01C00").says("45", "000F01").says("6400", "0010")
    };
    let first = start("two applications")
        .says("6A", "00010203F48440")
        .says("5A010203", "00")
        .says("45", "000B83")
        .says("6400", "0010")
        .says("6401", "0011")
        .says("6402", "0012")
        .says("6F", "000102030607")
        .says("F501", "00000030E22C0100")
        .says("F502", "00010030E2100000")
        .says("F503", "00020030E200000000E80300000000000000")
        // Only a key opens this one.
        .says("F506", "0000033012100000")
        // A second set of rights.
        .says("F507", "00008030122000000100E0");
    let first = in_frames(first, "BD010000002C0100", &data(0, 300))
        .says("BD02000000100000", format!("00{}", data(0x40, 16)))
        .says("6C03", "00FE010000")
        .says("BD07000000200000", format!("00{}", data(0x80, 32)))
        .says("5AF48440", "00")
        .says("45", "AE");

    let long =
        start("a long file").says("6A", "00112233").says("5A112233", "00").says("45", "000F01").says("6400", "0000");
    let long = long.says("6F", "0001").says("F501", "00010000E0400600");
    let long = in_frames(long, "BD01000000000200", &data(1, 512));
    let long = in_frames(long, "BD01000200000200", &data(2, 512));
    let long = in_frames(long, "BD01000400000200", &data(3, 512));
    let long = in_frames(long, "BD01000600400000", &data(4, 64));

    // Momentum asks for as many records as one of them has bytes.
    let records =
        start("records").says("6A", "00112233").says("5A112233", "00").says("45", "000F01").says("6400", "0000");
    let records = records
        .says("6F", "000102")
        .says("F501", "00030000E0040000080000030000")
        .says("BB01000000040000", "BE")
        .says("F502", "00040000E0200000090000050000")
        .says("BB02000000200000", "BE")
        .says("BB01000000030000", format!("00{}", data(0x10, 12)));
    let records = in_frames(records, "BB02000000050000", &data(0x30, 160));

    vec![
        first,
        long,
        records,
        version(Card::new("the first generation", REFUSES), "00", "1A")
            .says("45", "000F01")
            .says("6400", "0000")
            .says("6A", "00"),
        version(Card::new("a locked list", REFUSES), "12", "1A")
            .says("6E", "00001E00")
            .says("45", "000901")
            .says("6400", "0001"),
        version(Card::new("locked settings", REFUSES), "33", "1A")
            .says("6E", "00001E00")
            .says("45", "AE")
            .says("6400", "0001"),
        start("an application that does not open")
            .says("6A", "00112233445566")
            .says("5A112233", "A0")
            .says("5A445566", "00")
            .says("45", "000F01")
            .says("6400", "0005")
            .says("6F", "00"),
        desfire_that_leaves(start("")),
        Card::new("another card with version numbers", REFUSES)
            .says("60", "AF04030101001605")
            .says("AF", "AF04030101041605")
            .says("AF", "0004112233445580BA555453500121"),
        Card::new("no DESFire", "6D00"),
    ]
}

fn desfire_that_leaves(start: Card) -> Card {
    let card = start
        .says("6A", "00112233")
        .says("5A112233", "00")
        .says("45", "000F01")
        .says("6400", "0000")
        .says("6F", "000102")
        .says("F501", "00000000E0100000")
        .says("F502", "00000000E0100000")
        .says("BD01000000100000", format!("00{}", data(0, 16)));
    let all = card.says.len();
    card.leaves_after("a card that leaves before the last file", all)
}

/// A tag with its value, both as hex.
fn tag(tag: &str, value: &str) -> String {
    let length = value.len() / 2;
    let length = if length < 128 { format!("{length:02X}") } else { format!("81{length:02X}") };
    format!("{tag}{length}{value}")
}

fn done(inside: &str) -> String {
    format!("{inside}9000")
}

fn text(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02X}")).collect()
}

const DIRECTORY: &str = "00A404000E325041592E5359532E444446303100";

/// An application as it is in the list of the card.
fn entry(id: &str, label: &str, priority: &str) -> String {
    tag("61", &[tag("4F", id), tag("50", &text(label)), tag("87", priority)].concat())
}

fn directory(entries: &str) -> String {
    let name = tag("84", &text("2PAY.SYS.DDF01"));
    done(&tag("6F", &(name + &tag("A5", &tag("BF0C", entries)))))
}

fn select(id: &str) -> String {
    format!("00A40400{:02X}{id}00", id.len() / 2)
}

fn emv() -> Vec<Card> {
    const REFUSES: &str = "6A83";
    const ID: &str = "A0000000031010";
    const OTHER_ID: &str = "A0000000041010";
    // Its digits are not those of any bank.
    const TRACK: &str = "9999990000000012D31122010000000000000F";
    const NO_OPTIONS: &str = "80A8000002830000";

    let opened = |label: &str, more: &str| {
        let own = [tag("50", &text(label)), tag("87", "01"), more.to_owned()].concat();
        done(&tag("6F", &(tag("84", ID) + &tag("A5", &own))))
    };
    let log = tag("BF0C", &tag("9F4D", "0B02"));
    let options = tag("9F38", "9F66049F02069F37045F2A02");
    let name = tag("9F12", &text("MADE UP DEBIT"));
    let whole = Card::new("one application with payments", REFUSES)
        .says(DIRECTORY, directory(&entry(ID, "MADE UP", "01")))
        .says(select(ID), opened("MADE UP", &(options + &name + &log)))
        .says(
            "80A8000012831079004080000000100000823DDE7A012400",
            done(&tag("77", &[tag("82", "2000"), tag("94", "1001010018010200"), tag("9F36", "0103")].concat())),
        )
        .says(
            "00B2011400",
            done(&tag("70", &[tag("5F24", "311231"), tag("5F25", "260101"), tag("5A", "9999990000000012")].concat())),
        )
        .says("80CA9F4F00", done(&tag("9F4F", "9F36029F02065F2A029F1A029A039F2103")))
        .says("00B2015C00", "0103000000012345098600762612241830599000")
        .says("00B2025C00", "0102000000000500098600762612230915009000")
        .says("80CA9F1300", done(&tag("9F13", "0102")))
        .says("80CA9F1700", done(&tag("9F17", "03")))
        .says(
            "00B2011C00",
            done(&tag(
                "70",
                &[tag("5F20", &text("SOMEBODY/MADE UP")), tag("5F28", "0076"), tag("9F42", "0986")].concat(),
            )),
        )
        .says("00B2021C00", done(&tag("70", &tag("8C", "9F02069F0306"))));

    let two = Card::new("two applications, the second one first", REFUSES)
        .says(DIRECTORY, directory(&(entry(ID, "FIRST", "02") + &entry(OTHER_ID, "SECOND", "01"))))
        .says(select(OTHER_ID), done(&tag("6F", &tag("84", OTHER_ID))))
        .says(NO_OPTIONS, done(&tag("77", &(tag("82", "1980") + &tag("57", TRACK)))))
        .says(select(ID), done(&tag("6F", &tag("84", ID))));

    let turned = Card::new("two applications, the first one first", REFUSES)
        .says(DIRECTORY, directory(&(entry(ID, "FIRST", "01") + &entry(OTHER_ID, "SECOND", "02"))))
        .says(select(ID), done(&tag("6F", &tag("84", ID))))
        .says(NO_OPTIONS, done(&tag("77", &(tag("82", "1980") + &tag("57", TRACK)))))
        .says(select(OTHER_ID), done(&tag("6F", &tag("84", OTHER_ID))))
        .says(NO_OPTIONS, done(&tag("77", &(tag("82", "1980") + &tag("57", "8888880000000019D3006201")))));

    let plain = Card::new("an answer without tags", REFUSES)
        .says(DIRECTORY, directory(&entry(ID, "MADE UP", "01")))
        .says(select(ID), opened("MADE UP", ""))
        .says(NO_OPTIONS, done(&tag("80", "004010010100")))
        .says("00B2011400", done(&tag("70", &tag("57", TRACK))));

    let odd = Card::new("a number with 15 digits", REFUSES)
        .says(DIRECTORY, directory(&entry(ID, "MADE UP", "01")))
        .says(select(ID), opened("MADE UP", ""))
        .says(NO_OPTIONS, done(&tag("77", &tag("57", "999999000000001D311220100000"))));

    let leaves = Card::new("", REFUSES)
        .says(DIRECTORY, directory(&entry(ID, "MADE UP", "01")))
        .says(select(ID), opened("MADE UP", ""));

    vec![
        whole,
        two,
        turned,
        plain,
        odd,
        leaves.leaves_after("a card that leaves", 2),
        Card::new("a card without a list of applications", "6A82"),
    ]
}

/// The number of a card as it comes, with the last byte first.
fn chosen(name: &'static str, kind: &str) -> Card {
    Card::new(name, "").says("0600", "25").says("0E25", "25").says("0B", format!("8877665544{kind}02D0"))
}

fn blocks(mut card: Card, count: u8) -> Card {
    for block in 0..count {
        card = card.says(format!("08{block:02X}"), data(block, 4));
    }
    card.says("08FF", "FFFFEFFF")
}

fn st25tb(oracle: &mut Oracle) -> Vec<Case> {
    let silent = blocks(chosen("", "0C"), 9);
    let cards = [
        blocks(chosen("SRIX4K", "0C"), 128),
        blocks(chosen("ST25TB512-AT", "33"), 16),
        silent.leaves_after("a card that leaves after 9 blocks", 3 + 9),
        Card::new("a card that takes another name", "").says("0600", "25").says("0E25", "26"),
        Card::new("nobody there", ""),
    ];
    let mut cases: Vec<Case> = cards.iter().filter_map(|card| card.read(oracle, "st25tb")).collect();

    let writings = [
        chosen("writing", "0C").says("0807", "01020304").says("090711223344", "").says("0807", "11223344"),
        chosen("writing a locked block", "0C")
            .says("0807", "01020304")
            .says("090711223344", "")
            .says("0807", "01020304"),
        chosen("writing to a card that leaves", "0C").says("0807", "01020304").says("090711223344", ""),
    ];
    for mut card in writings {
        // Momentum does not look before it writes.
        let look = card.says.remove(3);
        let Some(heard) = card.talk(oracle, "write 7 11223344", false) else { continue };
        card.says.insert(3, look);
        let mut case = card.describe();
        add_questions(&mut case, &heard);
        case.add("error", heard.error);
        cases.push(case);
    }
    cases
}
