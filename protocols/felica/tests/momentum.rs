// SPDX-License-Identifier: GPL-3.0-only

//! Our card in the conversations that Momentum's had, question by question, and our reader with what its reader found.

use oxiflipper_felica::{Card, Chip, Loading, Login, Reader, Reading, Saving};
use oxiflipper_golden::{Case, open};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::file::{load, save};
use oxiflipper_nfc::{Card as _, Checksum, Frame, Protocol, Reply, Technology};

type Room = Card<[u8; 504]>;

const SILENCE: &str = "-";

/// The conversation, which question in it, and what ours answers without its length and checksum.
type Place = (&'static str, usize, &'static str);

/// Why our card says something else, and where.
const DIFFERENT: &[(&str, &[Place])] = &[
    (
        "A question about no block gets an error, by Sony's manual. Momentum is silent.",
        &[("no block", 0, "07012E3D4C5B6A7988FFA2")],
    ),
    (
        "By Sony's manual, REG is written whole or not at all. Momentum lowers one of its numbers without the other, and \
         says that all is well.",
        &[
            ("a higher number in REG", 0, "09012E3D4C5B6A798801A9"),
            ("a higher number in REG", 1, "07012E3D4C5B6A798800000105000000050000000101010101010101"),
        ],
    ),
    (
        "A new configuration counts once the field was gone, but it is what a reader finds when it looks again. Momentum \
         gives the old one, and a reader that makes sure believes that it failed.",
        &[("a permission taken away", 1, "07012E3D4C5B6A7988000001FEFFFF01070000000000000000000000")],
    ),
    (
        "Momentum has no code of the older kind, only zeros.",
        &[(
            "the old proof",
            1,
            "07012E3D4C5B6A7988000002012E3D4C5B6A798800000000000000001DCF395EC97D0FC40000000000000000",
        )],
    ),
];

fn opened(case: &Case) -> Room {
    let mut card = Card::new();
    load(&case.quoted("file"), Protocol::Felica, &mut Loading::new(&mut card))
        .unwrap_or_else(|error| panic!("{}: {error:?}", case.name()));
    card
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
        Reply::Send { frame, .. } => hex(&frame.checked(Checksum::F).expect("a right one")[1..]),
        Reply::Silence | Reply::Sleep => SILENCE.into(),
    }
}

/// Every question with what the card of Momentum said to it, without length and checksum. The field goes off where there
/// is none.
fn exchanges(case: &Case) -> Vec<(Option<Vec<u8>>, String)> {
    let mut exchanges: Vec<(Option<Vec<u8>>, String)> = Vec::new();
    for (key, value) in case.fields() {
        let value = value.split(' ').next().unwrap_or_default();
        match (key, exchanges.last_mut()) {
            ("reader", _) => exchanges.push((Some(unhex(value)), SILENCE.into())),
            ("then", _) if value == "off" => exchanges.push((None, SILENCE.into())),
            ("card", Some((_, answer))) if value != SILENCE => *answer = value[2..value.len() - 4].into(),
            _ => {}
        }
    }
    exchanges
}

#[test]
fn our_card_answers_as_momentums_or_better() {
    let mut wrong = Vec::new();
    let known: Vec<_> = DIFFERENT.iter().flat_map(|(_, places)| *places).collect();
    let mut used = 0;
    let (cards, readings) = (open("nfc-felica/felica-cards"), open("nfc-felica/readings"));
    // With a key, what a reader says depends on how often the card was written, and Momentum's counts differently. The live
    // comparison lets its reader talk with our card.
    for case in cards.cases().iter().chain(readings.cases().iter().filter(|case| case.name() == "a Lite")) {
        let mut card = opened(case);
        let mut chip = Chip::new(&mut card, 7);
        for (at, (question, theirs)) in exchanges(case).into_iter().enumerate() {
            let better =
                known.iter().find(|(name, nth, _)| (*name, *nth) == (case.name(), at)).map(|(_, _, ours)| *ours);
            used += usize::from(better.is_some());
            let Some(question) = question else {
                chip.field_lost();
                continue;
            };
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

#[test]
fn our_reader_finds_what_momentums_finds() {
    for case in open("nfc-felica/readings").cases().iter().filter(|case| case.name().contains("Lite")) {
        let mut theirs = opened(case);
        let mut chip = Chip::new(&mut theirs, 7);
        let mut card = Room::new();
        let login = match case.get("secret") {
            "-" => None,
            secret => Some(Login {
                key: unhex(secret).try_into().expect("16 bytes"),
                challenge: std::array::from_fn(|at| at as u8 + 1),
            }),
        };
        let mut reader = Reader::new(Reading::with(&mut card, login));
        assert!(meet(&mut reader, &mut [(Technology::F, &mut chip)], |_| Harm::None, 5000));
        assert_eq!(reader.result(), Some(Ok(())), "{}", case.name());
        let saved = String::from_utf8(case.quoted("saved")).expect("it is text");
        let ours = text(&card);
        let ours = ours.split_once("\nDevice type:").expect("a card").1;
        // By Sony's manual, the challenge and the login do not count as writes. Momentum counts them.
        let start = "\nBlock 24: 00 00 0";
        let saved = saved.replace(&format!("{start}1"), &format!("{start}0"));
        let saved = saved.replace(&format!("{start}2"), &format!("{start}0"));
        let theirs = saved.strip_prefix("Device type:").expect("a card");
        assert_eq!(ours, theirs, "{}", case.name());
    }
}
