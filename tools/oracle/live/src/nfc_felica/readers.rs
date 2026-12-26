// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_felica as felica;
use oxiflipper_iso15693 as iso15693;
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::{Choosing, Dialog, Frame, Session, Technology, Trouble};
use oxiflipper_slix::{Opening, Password, Slix};

use super::{Card, Kind, Lite, Tag, Theirs, array, from_kind, hex, lite, said, unhex};
use crate::chance::Chance;
use crate::oracle::Oracle;
use crate::tally::Tally;

/// More steps than any reading here needs.
const ENDLESS: usize = 20_000;

/// What the person knows of a card before it is read.
#[derive(Clone, Debug)]
enum Secret {
    None,
    Key([u8; 16]),
    Passwords(Vec<[u8; 4]>),
}

/// The random number that the reader of the oracle always has.
const CHALLENGE: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

impl Secret {
    fn some(chance: &mut Chance, card: &Card) -> (Self, &'static str) {
        match card {
            Card::Lite(_) if chance.one_in(3) => (Self::None, "a Lite without a key"),
            Card::Lite(_) if chance.one_in(4) => (Self::Key(array(chance)), "a Lite with a wrong key"),
            Card::Lite(card) => {
                let key = card.block(felica::LiteBlock::Ck).expect("it is there").data;
                (Self::Key(*key), "a Lite with its key")
            }
            Card::Tag(_) => (Self::None, "a tag"),
            Card::Slix(_, slix) if !slix.is_private => (Self::None, "a SLIX"),
            Card::Slix(_, slix) => {
                let mut passwords: Vec<[u8; 4]> = (0..chance.below(3)).map(|_| array(chance)).collect();
                passwords.push(slix.password(Password::Privacy));
                (Self::Passwords(passwords), "a hidden SLIX")
            }
        }
    }

    /// As the oracle takes it. There, passwords are in the order of the air.
    fn word(&self) -> String {
        match self {
            Self::None => "-".into(),
            Self::Key(key) => hex(key),
            Self::Passwords(passwords) => passwords.iter().map(|[a, b, c, d]| hex(&[*d, *c, *b, *a])).collect(),
        }
    }
}

/// Our reader with any card: how it ends, and what it has then.
fn read(
    kind: Kind,
    secret: &Secret,
    card: &mut dyn oxiflipper_nfc::Card,
    harm: impl FnMut(&Frame) -> Harm,
) -> (Result<(), Trouble>, Card) {
    let mut tag = Box::<Tag>::default();
    match kind {
        Kind::Lite => {
            let login = match secret {
                Secret::Key(key) => Some(felica::Login { key: *key, challenge: CHALLENGE }),
                _ => None,
            };
            let mut found = Box::<Lite>::default();
            let reader = felica::Reader::new(felica::Reading::with(&mut found, login));
            (until_over(reader, Technology::F, card, harm), Card::Lite(found))
        }
        Kind::Tag => {
            let reader = iso15693::Reader::new(iso15693::Reading::new(&mut tag));
            (until_over(reader, Technology::V, card, harm), Card::Tag(tag))
        }
        Kind::Slix => {
            let mut slix = Box::<Slix>::default();
            let passwords = if let Secret::Passwords(passwords) = secret { &passwords[..] } else { &[] };
            let reading = oxiflipper_slix::Reading::new(&mut tag, &mut slix);
            let reader = oxiflipper_slix::Reader::looking_for(Opening::with(passwords), reading);
            (until_over(reader, Technology::V, card, harm), Card::Slix(tag, slix))
        }
    }
}

fn until_over<C, D>(
    mut reader: Session<C, D>,
    technology: Technology,
    card: &mut dyn oxiflipper_nfc::Card,
    harm: impl FnMut(&Frame) -> Harm,
) -> Result<(), Trouble>
where
    C: Choosing,
    D: Dialog<C::Identity>,
{
    assert!(meet(&mut reader, &mut [(technology, card)], harm, ENDLESS), "a reader that never ends");
    reader.result().expect("it is over")
}

/// The lines that two files do not share.
fn others<'a>(ours: &'a str, theirs: &'a str) -> Vec<(&'a str, &'a str)> {
    let lines = |text: &'a str| text.lines().chain(std::iter::repeat("")).take(100);
    lines(ours).zip(lines(theirs)).filter(|(ours, theirs)| ours != theirs).collect()
}

fn has_all_blocks(card: &Card) -> bool {
    match card {
        Card::Lite(_) => true,
        Card::Tag(tag) | Card::Slix(tag, _) => tag.is_whole(),
    }
}

/// Whether two files are equal but for the lines that start with one of these.
fn is_same_but(ours: &str, theirs: &str, keys: &[&str]) -> bool {
    let others = |line: &&str| !keys.iter().any(|key| line.starts_with(key));
    ours.lines().filter(others).eq(theirs.lines().filter(others))
}

const OF_BLOCKS: [&str; 3] = ["Data Content: ", "Security Status: ", "Blocks not read: "];
const COUNT: &str = "Block 24: ";
/// Of a card that is closed, and of an open one.
const LAST_COUNTS: [&str; 2] = ["Block 24: 00 00 00 FE FF ", "Block 24: 00 00 FF FF FF "];

const STOPS_EARLY: &str = "Momentum's reader stops at the first block that it cannot have";
const TAKEN_FOR_WRONG: &str = "Momentum's reader takes a key for a wrong one when the counter of the card is worn";

/// Whether a card said that its counter wears out, or that it is at its end.
fn is_worn(answers: &[String]) -> bool {
    let status = |answer: &String| answer.get(20..24).is_some_and(|status| matches!(status, "FF71" | "02B2"));
    answers.iter().any(|answer| answer.get(2..4) == Some("09") && status(answer))
}

/// What the reader of the oracle asks next after these answers, and how often it turned the field off until then. When it
/// asks nothing any more, what it saves.
fn next_question(oracle: &mut Oracle, start: &str, answers: &[String]) -> (usize, Result<Vec<u8>, String>) {
    let question = format!("{start} {}", answers.join(" "));
    let answer = oracle.ask(&question).unwrap_or_else(|crash| panic!("{} at {question}", crash.0));
    let lines = answer["talk"].as_array().expect("there is a talk");
    let (mut offs, mut asked) = (0, 0);
    for line in lines.iter().filter_map(|line| line.as_str()) {
        offs += usize::from(line == "off");
        let Some(question) = line.strip_prefix("reader ") else { continue };
        if asked == answers.len() {
            return (offs, Ok(unhex(question.split(' ').next().unwrap_or_default())));
        }
        asked += 1;
    }
    (offs, Err(answer["saved"].as_str().expect("it saves").to_owned()))
}

/// Momentum's reader reads our card, and has to find what ours finds.
pub fn theirs_with_our_card(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Momentum's reader with our card");
    for _ in 0..count {
        let kind = chance.pick(&[Kind::Lite, Kind::Tag, Kind::Slix]);
        let mut card = Card::some(kind, chance);
        let (secret, what) = Secret::some(chance, &card);
        let (_, expected) = card.clone().emulate(|ours| read(kind, &secret, ours, |_| Harm::None));
        let file = card.file();
        let word = match kind {
            Kind::Lite => "felica",
            Kind::Tag => "iso15693",
            Kind::Slix => "slix",
        };
        let start = format!("nfc-felica read {word} {}", secret.word());

        let mut answers: Vec<String> = Vec::new();
        let mut turned_off = 0;
        let saved = card.emulate(|ours| {
            loop {
                let (offs, next) = next_question(oracle, &start, &answers);
                if offs > turned_off {
                    ours.field_lost();
                    turned_off = offs;
                }
                let mut frame = Frame::new();
                match next {
                    Ok(question) => frame.extend(&question),
                    Err(saved) => break saved,
                }
                answers.push(said(ours.heard(&frame)).map_or("-".into(), |answer| hex(&answer)));
            }
        });
        let (expected_text, saved) = (expected.text(), from_kind(&saved));
        match () {
            () if expected_text == saved => tally.same(format!("{what}: the same file")),
            () if !has_all_blocks(&expected) && is_same_but(&expected_text, saved, &OF_BLOCKS) => {
                tally.differ(what, Some(STOPS_EARLY), || saved.into());
            }
            () if is_worn(&answers) && is_same_but(&expected_text, saved, &["Block"]) => {
                tally.differ(what, Some(TAKEN_FOR_WRONG), || saved.into());
            }
            () => {
                let others = others(&expected_text, saved);
                tally.differ(what, None, || format!("ours and theirs {others:?}, {answers:?}, {file:?}"));
            }
        }
    }
    tally
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Air {
    Good,
    /// One frame in 12 is lost, and one in 12 broken.
    Bad,
}

/// Our reader reads Momentum's card, and has to find what it finds in ours. In bad air it can find less, and nothing else.
pub fn ours_with_their_card(oracle: &mut Oracle, chance: &mut Chance, count: usize, air: Air) -> Tally {
    let title = if air == Air::Good { "Our reader with Momentum's card" } else { "The same, in very bad air" };
    let mut tally = Tally::new(title);
    for _ in 0..count {
        let kind = chance.pick(&[Kind::Lite, Kind::Tag, Kind::Slix]);
        let mut card = Card::some(kind, chance);
        let (secret, what) = Secret::some(chance, &card);
        let mut theirs = Theirs::new(oracle, &card);
        let (_, expected) = card.emulate(|ours| read(kind, &secret, ours, |_| Harm::None));
        let (result, found) = read(kind, &secret, &mut theirs, |_| match chance.below(12) {
            0 if air == Air::Bad => Harm::Lose,
            1 if air == Air::Bad => Harm::Break,
            _ => Harm::None,
        });
        let has_key = matches!(secret, Secret::Key(_));
        let (found_text, expected_text) = (found.text(), expected.text());
        match () {
            () if found_text == expected_text => tally.same(format!("{what}: the same file")),
            () if has_key && is_same_but(&found_text, &expected_text, &[COUNT]) => {
                tally.differ(what, Some(lite::COUNTER), || found_text.clone());
            }
            // It got to its end, and there is no login any more.
            () if has_key
                && LAST_COUNTS.iter().any(|count| found_text.contains(count))
                && is_same_but(&found_text, &expected_text, &["Block"]) =>
            {
                tally.differ(what, Some(lite::COUNTER), || found_text.clone());
            }
            () if air == Air::Bad && is_part(&found, &expected) => {
                tally.same(format!("{what}: not all of it, and what is there is right"));
            }
            () => tally.differ(what, None, || {
                let others = others(&found_text, &expected_text);
                format!("{result:?}, with Momentum's and with ours {others:?}, {:?}", card.file())
            }),
        }
    }
    tally
}

/// Whether one card has nothing that the other one has not. The counter and the state of a Lite say
/// how often a login was tried and whether it worked, and without one it gives zeros for its key.
fn is_part(part: &Card, whole: &Card) -> bool {
    match (part, whole) {
        (Card::Lite(part), Card::Lite(whole)) => felica::LiteBlock::all().all(|block| {
            if matches!(block, felica::LiteBlock::Wcnt | felica::LiteBlock::State) {
                return true;
            }
            let data = |card: &Lite| card.block(block).filter(|block| block.is_read()).map(|block| *block.data);
            let is_unknown_key = |data| block == felica::LiteBlock::Ck && data == [0; 16];
            data(part).is_none_or(|part| Some(part) == data(whole) || is_unknown_key(part))
        }),
        (Card::Tag(part), Card::Tag(whole)) | (Card::Slix(part, _), Card::Slix(whole, _)) => (0..part.kept())
            .filter_map(|at| Some((at, part.block(at)?)))
            .all(|(at, block)| !block.is_read || whole.block(at).is_some_and(|whole| whole.data == block.data)),
        _ => false,
    }
}
