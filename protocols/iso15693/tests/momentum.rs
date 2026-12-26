// SPDX-License-Identifier: GPL-3.0-only

//! Our tag in the conversations that Momentum's had, question by question, and our reader with what its reader found.

use oxiflipper_golden::{Case, open};
use oxiflipper_iso15693::{Card, Chip, Loading, Reader, Reading, Saving};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::file::{load, save};
use oxiflipper_nfc::{Card as _, Checksum, Cycles, Frame, Protocol, Reply, Technology};

type Tag = Card<[u8; 256]>;

const SILENCE: &str = "-";

/// The conversation, which question in it, and what ours answers without its checksum.
type Place = (&'static str, usize, &'static str);

/// Why our tag says something else, and where.
const DIFFERENT: &[(&str, &[Place])] = &[
    (
        "Momentum answers a search for another application with a frame that has no number, and does not know that an \
         application can stand for its whole family.",
        &[
            ("a search for another application", 0, SILENCE),
            ("a search for its family of applications", 0, "001277665544332207E0"),
        ],
    ),
    (
        "Momentum takes the length of what is searched for as bytes, and it is in bits.",
        &[("a search with the end of its number", 0, "001277665544332207E0")],
    ),
    (
        "Momentum answers in the first slot, whatever the number of the tag.",
        &[("a search in 16 slots", 0, SILENCE), ("a search in 16 slots", 7, "001277665544332207E0")],
    ),
    (
        "Momentum has one error for everything, and is silent about a question that is cut or that it does not know.",
        &[
            ("a block that is not there", 0, "0110"),
            ("a block without a number", 0, "0102"),
            ("a write to a locked block", 0, "0112"),
            ("a write that is too long", 0, "0102"),
            ("a write to a block that is not there", 0, "0110"),
            ("a write to two others", 0, "0102"),
            ("a write to some blocks, one of them locked", 0, "0112"),
            ("a lock", 2, "0112"),
            ("a second lock", 0, "0111"),
            ("locks beyond the end", 0, "0110"),
            ("the AFI is locked", 1, "0111"),
            ("the DSFID is locked", 1, "0111"),
            ("both are locked now", 2, "0111"),
            ("both are locked now", 3, "0111"),
            ("an unknown command", 0, "0101"),
            ("an unknown command", 1, "0101"),
            ("a command of the maker", 0, "0101"),
        ],
    ),
    (
        "Momentum reads one block more than the question asks for, and has an empty answer where there is none.",
        &[
            ("some blocks", 0, "000001020301010203"),
            ("one block of some", 0, "0000010203"),
            ("some blocks with their locks", 0, "0000010102030102010203"),
            ("some blocks that are not there", 0, "0110"),
        ],
    ),
    (
        "Momentum forgets its answer while it waits for the end that the reader sends, and sends an empty one.",
        &[("a write that waits", 1, "00")],
    ),
    (
        "Momentum says that it wrote some blocks, and wrote them somewhere else.",
        &[("a write to two blocks", 1, "00AABBCCDD")],
    ),
    (
        "Momentum has it the wrong way round: a quiet tag answers questions to everybody, and none to itself.",
        &[
            ("be quiet", 2, SILENCE),
            ("be quiet, by its number", 1, "0000010203"),
            ("be quiet, and then not", 1, "00"),
            ("be quiet, and then not", 2, "001277665544332207E0"),
        ],
    ),
    (
        "Momentum wants two bytes for an AFI and a DSFID, which have one.",
        &[
            ("the AFI", 0, "00"),
            ("the AFI", 1, "000F77665544332207E012AA070356"),
            ("the AFI in two bytes", 0, "0102"),
            ("the AFI in two bytes", 1, "000F77665544332207E01234070356"),
            ("the AFI is locked", 0, "0102"),
            ("the DSFID", 0, "00"),
            ("the DSFID", 1, "000F77665544332207E0AA34070356"),
            ("the DSFID in two bytes", 0, "0102"),
            ("the DSFID in two bytes", 1, "000F77665544332207E01234070356"),
            ("the DSFID is locked", 0, "0102"),
        ],
    ),
];

fn opened(case: &Case) -> Tag {
    let mut card = Tag::new();
    load(&case.quoted("file"), Protocol::Iso15693_3, &mut Loading::new(&mut card))
        .unwrap_or_else(|error| panic!("{}: {error:?}", case.name()));
    card
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn answer(chip: &mut Chip<'_>, question: &[u8]) -> String {
    let mut frame = Frame::new();
    frame.extend(question);
    match chip.heard(&frame) {
        Reply::Send { frame, .. } => hex(frame.checked(Checksum::B).expect("a right one")),
        Reply::Silence | Reply::Sleep => SILENCE.into(),
    }
}

/// Every question with what the card of Momentum said to it, without the checksum.
fn exchanges(case: &Case) -> Vec<(Vec<u8>, String)> {
    let mut exchanges: Vec<(Vec<u8>, String)> = Vec::new();
    for (key, value) in case.fields() {
        let value = value.split(' ').next().unwrap_or_default();
        let bytes = || (0..value.len()).step_by(2).map(|at| u8::from_str_radix(&value[at..at + 2], 16).expect("hex"));
        match (key, exchanges.last_mut()) {
            ("reader", _) => exchanges.push((bytes().collect(), SILENCE.into())),
            ("card", Some((_, answer))) if value != SILENCE => *answer = value[..value.len() - 4].into(),
            _ => {}
        }
    }
    exchanges
}

#[test]
fn our_tag_answers_as_momentums_or_better() {
    let mut wrong = Vec::new();
    let known: Vec<_> = DIFFERENT.iter().flat_map(|(_, places)| *places).collect();
    let mut used = 0;
    let (tags, readings) = (open("nfc-felica/tags"), open("nfc-felica/readings"));
    for case in tags.cases().iter().chain(readings.cases().iter().filter(|case| case.name() == "a tag")) {
        let mut card = opened(case);
        let mut chip = Chip::new(&mut card);
        for (at, (question, theirs)) in exchanges(case).into_iter().enumerate() {
            let better =
                known.iter().find(|(name, nth, _)| (*name, *nth) == (case.name(), at)).map(|(_, _, ours)| *ours);
            used += usize::from(better.is_some());
            let ours = answer(&mut chip, &question);
            if ours != better.unwrap_or(&theirs) || better == Some(&theirs) {
                wrong.push(format!("{}, {at}, {}: ours {ours}, theirs {theirs}", case.name(), hex(&question)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(used, known.len());
}

fn text(card: &Card) -> String {
    let saving = Saving::new(card);
    let mut writer = save(&saving);
    let mut text = [0; 8192];
    let size = writer.fill(&mut text);
    text[..size].iter().map(|byte| char::from(*byte)).collect()
}

/// A tag that says its number, and this about itself.
struct Says(Frame, Vec<u8>);

impl oxiflipper_nfc::Card for Says {
    fn heard(&mut self, question: &Frame) -> Reply<'_> {
        let Self(answer, about) = self;
        answer.clear();
        match question.bytes().get(1) {
            Some(0x01) => answer.extend(&[0, 0, 0x81, 0xDC, 0xD0, 0x49, 0x08, 0x01, 0x04, 0xE0]),
            Some(0x2B) => answer.extend(about),
            _ => return Reply::Silence,
        }
        answer.push_checksum(Checksum::B);
        Reply::Send { frame: answer, after: Cycles(4192), is_last: false }
    }

    fn field_lost(&mut self) {}
}

#[test]
fn what_a_tag_says_about_itself_means_the_same() {
    let answers = open("nfc/answers");
    let mut count = 0;
    for case in answers.cases() {
        let Some(said) = case.name().strip_prefix("iso15693_system_info ") else { continue };
        let bytes = (0..said.len()).step_by(2).map(|at| u8::from_str_radix(&said[at..at + 2], 16).expect("hex"));
        let mut tag = Says(Frame::new(), bytes.collect());
        let mut card = Tag::new();
        let mut reader = Reader::new(Reading::new(&mut card));
        assert!(meet(&mut reader, &mut [(Technology::V, &mut tag)], |_| Harm::None, 5000));
        let facts = |text: &str| -> Vec<String> {
            let keys = ["AFI: ", "IC Reference: ", "Block Count: ", "Block Size: "];
            text.lines().filter(|line| keys.iter().any(|key| line.starts_with(key))).map(String::from).collect()
        };
        let theirs = if case.get("saved") == "none" { Vec::new() } else { case.quoted("saved") };
        let theirs = String::from_utf8(theirs).expect("it is text");
        assert_eq!(facts(&text(&card)), facts(&theirs), "{}", case.name());
        count += 1;
    }
    assert_eq!(count, 7);
}

#[test]
fn our_reader_finds_what_momentums_finds() {
    let readings = open("nfc-felica/readings");
    let case = readings.cases().iter().find(|case| case.name() == "a tag").expect("it is recorded");
    let mut theirs = opened(case);
    let mut card = Tag::new();
    let mut reader = Reader::new(Reading::new(&mut card));
    assert!(meet(&mut reader, &mut [(Technology::V, &mut Chip::new(&mut theirs))], |_| Harm::None, 1000));
    assert_eq!(reader.result(), Some(Ok(())));
    let saved = String::from_utf8(case.quoted("saved")).expect("it is text");
    assert!(text(&card).ends_with(&saved), "{}", text(&card));
}
