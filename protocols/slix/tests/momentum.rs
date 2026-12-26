// SPDX-License-Identifier: GPL-3.0-only

//! Our tag in the conversations that Momentum's had, question by question, and our reader with what its reader found.

use oxiflipper_golden::{Case, open};
use oxiflipper_iso15693::Card;
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::file::{load, save};
use oxiflipper_nfc::{Card as _, Checksum, Frame, Protocol, Reply, Technology};
use oxiflipper_slix::{Chip, Loading, Model, Nxp, Opening, Password, Reader, Reading, Saving, Slix};

type Tag = Card<[u8; 256]>;

const SILENCE: &str = "-";
const RANDOM: u8 = 0xB2;

/// The conversation, which question in it, and what ours answers without its checksum.
type Place = (&'static str, usize, &'static str);

/// Why our tag says something else, and where.
const DIFFERENT: &[(&str, &[Place])] = &[
    (
        "A hidden tag of Momentum answers all but a search. One of NXP hears nothing but a password.",
        &[("a question to a hidden tag", 0, SILENCE), ("a question to a hidden tag", 1, SILENCE)],
    ),
    (
        "After a wrong password a tag of NXP hears nothing until the field was gone, so nobody can try them all.",
        &[("a wrong password", 3, SILENCE), ("a wrong password", 4, SILENCE)],
    ),
    ("Only the privacy password can be said to every tag at once.", &[("a password for all", 1, SILENCE)]),
    (
        "A tag of NXP is silent when it refuses what was said to every tag, and Momentum's answers with an error.",
        &[
            ("a protected page is read", 1, SILENCE),
            ("a protected page is written", 0, SILENCE),
            ("some blocks, one of them protected", 1, SILENCE),
            ("a write to some blocks", 0, SILENCE),
            ("a page is protected", 0, SILENCE),
            ("a page is protected", 6, SILENCE),
            ("a page cannot be protected any more", 3, SILENCE),
            ("a new password", 3, SILENCE),
        ],
    ),
    (
        "Momentum reads one block more than the question asks for, and that one is protected.",
        &[("some blocks, one of them protected", 0, "0003010203")],
    ),
    ("Momentum wants two bytes for an AFI, which has one.", &[("the AFI", 3, "00")]),
    (
        "A new password without the old one is refused. Momentum's tag turns deaf, as after a wrong one.",
        &[("a new password without the old one", 0, "010F")],
    ),
    (
        "Momentum knows nothing of the bit for the gate of a shop.",
        &[
            ("the alarm", 0, "00"),
            ("the alarm", 1, "002FB36270D5A7907FE8B18038D281497682DA9A866FAF8BB0F19CD112A57237EF"),
        ],
    ),
    (
        "Every tag of Momentum says what a SLIX2 can do, and has a signature of nothing. A SLIX has neither command.",
        &[("a SLIX", 0, SILENCE), ("a SLIX", 1, SILENCE)],
    ),
];

fn opened(case: &Case) -> (Tag, Slix) {
    let (mut card, mut slix) = (Tag::new(), Slix::new());
    load(&case.quoted("file"), Protocol::Slix, &mut Loading::new(&mut card, &mut slix))
        .unwrap_or_else(|error| panic!("{}: {error:?}", case.name()));
    (card, slix)
}

fn chip<'a>(card: &'a mut Tag, slix: &'a mut Slix) -> Chip<'a> {
    let model = Model::of(card.uid).expect("a SLIX");
    Chip::with(card, Nxp::new(model, slix, 0x1234_5678))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex")).collect()
}

fn answer(chip: &mut Chip<'_>, question: &[u8]) -> String {
    let mut frame = Frame::new();
    frame.extend(question);
    match chip.heard(&frame) {
        Reply::Send { frame, .. } => hex(frame.checked(Checksum::B).expect("a right one")),
        Reply::Silence | Reply::Sleep => SILENCE.into(),
    }
}

/// Every question with what the card of Momentum said to it, without the checksum. The field goes off where there is none.
fn exchanges(case: &Case) -> Vec<(Option<Vec<u8>>, String)> {
    let mut exchanges: Vec<(Option<Vec<u8>>, String)> = Vec::new();
    for (key, value) in case.fields() {
        let value = value.split(' ').next().unwrap_or_default();
        match (key, exchanges.last_mut()) {
            ("reader", _) => exchanges.push((Some(unhex(value)), SILENCE.into())),
            ("then", _) if value == "off" => exchanges.push((None, SILENCE.into())),
            ("card", Some((_, answer))) if value != SILENCE => *answer = value[..value.len() - 4].into(),
            _ => {}
        }
    }
    exchanges
}

/// The same question to our tag, which made another random number. A password is hidden behind it.
fn rehidden(question: &[u8], theirs: [u8; 2], ours: [u8; 2]) -> Vec<u8> {
    let (body, _) = question.split_at(question.len() - 2);
    let mut frame = Frame::new();
    let hidden_from = if matches!(body[1], 0xB3 | 0xB9 | 0xBA) { body.len() - 4 } else { body.len() };
    for (at, byte) in body.iter().enumerate() {
        let is_odd = at.wrapping_sub(hidden_from) % 2;
        frame.push(if at < hidden_from { *byte } else { byte ^ theirs[is_odd] ^ ours[is_odd] });
    }
    frame.push_checksum(Checksum::B);
    frame.bytes().to_vec()
}

#[test]
fn our_tag_answers_as_momentums_or_better() {
    let mut wrong = Vec::new();
    let known: Vec<_> = DIFFERENT.iter().flat_map(|(_, places)| *places).collect();
    let mut used = 0;
    let (tags, readings) = (open("nfc-felica/slix-tags"), open("nfc-felica/readings"));
    for case in tags.cases().iter().chain(readings.cases().iter().filter(|case| case.name().ends_with("SLIX2"))) {
        let (mut card, mut slix) = opened(case);
        let mut chip = chip(&mut card, &mut slix);
        let (mut random, mut our_random) = ([0; 2], [0; 2]);
        for (at, (question, theirs)) in exchanges(case).into_iter().enumerate() {
            let Some(question) = question else {
                chip.field_lost();
                continue;
            };
            let ours = answer(&mut chip, &rehidden(&question, random, our_random));
            if question[1] == RANDOM && ours.len() == theirs.len() {
                random.copy_from_slice(&unhex(&theirs)[1..]);
                our_random.copy_from_slice(&unhex(&ours)[1..]);
                continue;
            }
            let better =
                known.iter().find(|(name, nth, _)| (*name, *nth) == (case.name(), at)).map(|(_, _, ours)| *ours);
            used += usize::from(better.is_some());
            if ours != better.unwrap_or(&theirs) || better == Some(&theirs) {
                wrong.push(format!("{}, {at}, {}: ours {ours}, theirs {theirs}", case.name(), hex(&question)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(used, known.len());
}

fn text(card: &Card, slix: &Slix) -> String {
    let saving = Saving::new(card, slix).expect("a SLIX");
    let mut writer = save(&saving);
    let mut text = [0; 8192];
    let size = writer.fill(&mut text);
    text[..size].iter().map(|byte| char::from(*byte)).collect()
}

#[test]
fn our_reader_finds_what_momentums_finds() {
    for case in open("nfc-felica/readings").cases().iter().filter(|case| case.name().ends_with("SLIX2")) {
        let mut theirs = opened(case);
        let mut tag = chip(&mut theirs.0, &mut theirs.1);
        let (mut card, mut slix) = (Tag::new(), Slix::new());
        // They are in the order of the air there, and in that of a file here.
        let passwords: Vec<[u8; 4]> = match case.get("secret") {
            "-" => Vec::new(),
            secret => unhex(secret).chunks(4).map(|bytes| [bytes[3], bytes[2], bytes[1], bytes[0]]).collect(),
        };
        let mut reader = Reader::looking_for(Opening::with(&passwords), Reading::new(&mut card, &mut slix));
        assert!(meet(&mut reader, &mut [(Technology::V, &mut tag)], |_| Harm::None, 1000));
        assert_eq!(reader.result(), Some(Ok(())), "{}", case.name());
        let saved = String::from_utf8(case.quoted("saved")).expect("it is text");
        assert_eq!(
            text(&card, &slix).split_once("\nDevice type:").map(|(_, rest)| rest),
            saved.strip_prefix("Device type:")
        );
    }
}

#[test]
fn a_model_can_do_what_momentum_says() {
    let passwords = ["read", "write", "privacy", "destroy", "eas"].into_iter().zip(Password::ALL);
    for case in open("nfc/slix").cases() {
        let models = [Model::Slix, Model::SlixS, Model::SlixL, Model::Slix2];
        let model = models.into_iter().find(|model| model.name() == case.name()).expect("a model");
        let features = passwords.clone().filter(|(_, password)| model.has(*password)).map(|(name, _)| name);
        let others =
            [("signature", model.has_signature()), ("protection", model.has_parts()), ("info", model.has_info())];
        let others = others.into_iter().filter(|(_, has)| *has).map(|(name, _)| name);
        let ours: Vec<&str> = features.chain(others).collect();
        assert_eq!(ours.join(" "), case.get("features"), "{}", case.name());
    }
}
