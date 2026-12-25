// SPDX-License-Identifier: GPL-3.0-only

//! FeliCa, ISO15693 and SLIX. The reasons are in the README of the oracle, under "NFC".

mod lite;
mod readers;
mod slix;
mod tag;

use oxiflipper_felica as felica;
use oxiflipper_golden::quote;
use oxiflipper_iso15693 as iso15693;
use oxiflipper_nfc::file::{Stored, save};
use oxiflipper_nfc::{Checksum, Cycles, Frame, Reply};
use oxiflipper_slix::Slix;

use crate::chance::Chance;
use crate::oracle::{Crash, Oracle};
use crate::tally::Tally;

pub fn compare(oracle: &mut Oracle, chance: &mut Chance, scale: usize) -> Vec<Tally> {
    vec![
        files(oracle, chance, 10 * scale),
        any_questions(oracle, chance, 10 * scale, Kind::Lite, "Any questions to both Lites"),
        any_questions(oracle, chance, 10 * scale, Kind::Tag, "Any questions to both tags"),
        any_questions(oracle, chance, 10 * scale, Kind::Slix, "Any questions to both SLIX"),
        readers::theirs_with_our_card(oracle, chance, scale),
        readers::ours_with_their_card(oracle, chance, scale, readers::Air::Good),
        readers::ours_with_their_card(oracle, chance, scale, readers::Air::Bad),
    ]
}

const SEED: u32 = 0x1234_5678;

type Lite = felica::Card<[u8; felica::ROOM_OF_LITE]>;
type Tag = iso15693::Card<[u8; 1024]>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Lite,
    Tag,
    Slix,
}

#[derive(Clone, Debug)]
enum Card {
    Lite(Box<Lite>),
    Tag(Box<Tag>),
    Slix(Box<Tag>, Box<Slix>),
}

impl Card {
    fn some(kind: Kind, chance: &mut Chance) -> Self {
        match kind {
            Kind::Lite => Self::Lite(Box::new(lite::some(chance))),
            Kind::Tag => Self::Tag(Box::new(tag::some(chance))),
            Kind::Slix => {
                let (tag, slix) = slix::some(chance);
                Self::Slix(Box::new(tag), Box::new(slix))
            }
        }
    }

    /// What both firmwares have in the file, from the kind of the card on.
    fn text(&self) -> String {
        let text = match self {
            Self::Lite(card) => text(&felica::Saving::new(card)),
            Self::Tag(card) => text(&iso15693::Saving::new(card)),
            // Without its number nobody knows that it is one.
            Self::Slix(card, slix) => match oxiflipper_slix::Saving::new(card, slix) {
                Some(slix) => text(&slix),
                None => return String::new(),
            },
        };
        from_kind(&text).to_owned()
    }

    fn file(&self) -> String {
        format!("Filetype: Flipper NFC device\nVersion: 4\n{}", self.text())
    }

    /// Emulates it for as long as that takes.
    fn emulate<R>(&mut self, then: impl FnOnce(&mut dyn oxiflipper_nfc::Card) -> R) -> R {
        match self {
            Self::Lite(card) => then(&mut felica::Chip::new(card, SEED)),
            Self::Tag(card) => then(&mut iso15693::Chip::new(card)),
            Self::Slix(card, slix) => then(&mut slix::chip(card, slix)),
        }
    }
}

fn text(card: &impl Stored) -> String {
    let mut text = vec![0; 32 * 1024];
    let size = save(card).fill(&mut text);
    text.truncate(size);
    String::from_utf8(text).expect("a file is text")
}

fn from_kind(text: &str) -> &str {
    text.find("\nDevice type: ").map_or(text, |at| &text[at + 1..])
}

/// What we save, Momentum opens, and saves the same.
fn files(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Our files in Momentum");
    for _ in 0..count {
        let kind = chance.pick(&[Kind::Lite, Kind::Tag, Kind::Slix]);
        let card = Card::some(kind, chance);
        let saved = Theirs::new(oracle, &card).saved();
        if from_kind(&saved) == card.text() {
            tally.same(format!("{kind:?}: the same text"));
        } else {
            tally.differ(&format!("{kind:?}"), None, || format!("ours {:?}, theirs {saved:?}", card.text()));
        }
    }
    tally
}

/// Momentum's card. The oracle forgets a conversation when it is over, so it hears all of it each time.
struct Theirs<'a> {
    oracle: &'a mut Oracle,
    file: String,
    /// The IDm of a Lite.
    lite: Option<[u8; 8]>,
    talked: Vec<String>,
    answer: Frame,
}

impl<'a> Theirs<'a> {
    fn new(oracle: &'a mut Oracle, card: &Card) -> Self {
        let lite = if let Card::Lite(card) = card { Some(card.identity.idm) } else { None };
        Self { oracle, file: quote(card.file().as_bytes()), lite, talked: Vec::new(), answer: Frame::new() }
    }

    fn ask(&mut self) -> Result<serde_json::Value, Crash> {
        self.oracle.ask(&format!("nfc-felica card {} {}", self.file, self.talked.join(" ")))
    }

    fn saved(&mut self) -> String {
        let answer = self.ask().unwrap_or_else(|crash| panic!("{} at {}", crash.0, self.file));
        answer["saved"].as_str().expect("it saves").to_owned()
    }

    /// What it answers to this frame, if it does.
    fn say(&mut self, question: &Frame) -> Result<Option<Vec<u8>>, Crash> {
        self.talked.push(if question.bytes().is_empty() { "end".into() } else { hex(question.bytes()) });
        let answer = self.ask()?;
        let lines = answer["talk"].as_array().expect("there is a talk");
        let last =
            lines.iter().filter_map(|line| line.as_str()).rfind(|line| !matches!(*line, "sleeps" | "starts over"));
        Ok(last.and_then(|line| line.strip_prefix("card ")).map(unhex))
    }
}

impl oxiflipper_nfc::Card for Theirs<'_> {
    fn heard(&mut self, question: &Frame) -> Reply<'_> {
        self.answer.clear();
        match self.lite {
            // It reads that one from behind the end of its memory.
            Some(idm) if question.bytes().get(10..16) == Some(&LAST_BLOCK) => {
                self.answer = frame_f(&[&[0x07], &idm, &[0, 0, 1], &[0; 16]]);
            }
            // The chip of the Flipper answers this one by itself.
            Some(idm) if question.bytes().starts_with(&[6, 0, 0xFF, 0xFF]) => {
                let system: &[u8] = if question.bytes()[4] == 1 { &[0x88, 0xB4] } else { &[] };
                self.answer = frame_f(&[&[0x01], &idm, &lite::PMM, system]);
            }
            _ => match self.say(question) {
                Ok(Some(answer)) => self.answer.extend(&answer),
                Ok(None) => return Reply::Silence,
                Err(crash) => panic!("{} at {:?}, {}", crash.0, self.talked, self.file),
            },
        }
        Reply::Send { frame: &self.answer, after: Cycles(4192), is_last: false }
    }

    fn field_lost(&mut self) {
        if !self.talked.is_empty() {
            self.talked.push("off".into());
        }
    }
}

/// The end of the question for the last block of a Lite alone.
const LAST_BLOCK: [u8; 6] = [0x01, 0x0B, 0x00, 0x01, 0x80, 0xA0];

fn frame_f(parts: &[&[u8]]) -> Frame {
    let mut frame = Frame::new();
    frame.push(parts.iter().map(|part| part.len()).sum::<usize>() as u8 + 1);
    parts.iter().for_each(|part| frame.extend(part));
    frame.push_checksum(Checksum::F);
    frame
}

fn frame_v(bytes: &[u8]) -> Frame {
    let mut frame = Frame::new();
    if !bytes.is_empty() {
        frame.extend(bytes);
        frame.push_checksum(Checksum::B);
    }
    frame
}

/// What a card of ours answers.
fn said(reply: Reply<'_>) -> Option<Vec<u8>> {
    match reply {
        Reply::Send { frame, .. } => Some(frame.bytes().to_vec()),
        Reply::Silence | Reply::Sleep => None,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes().chunks(2).map(|two| std::str::from_utf8(two).expect("it is hex"));
    digits.map(|two| u8::from_str_radix(two, 16).expect("it is hex")).collect()
}

fn array<const SIZE: usize>(chance: &mut Chance) -> [u8; SIZE] {
    std::array::from_fn(|_| chance.byte())
}

struct Question {
    name: &'static str,
    ours: Frame,
    /// Not the same when a password is hidden behind the random number of each.
    theirs: Frame,
}

impl Question {
    fn both(name: &'static str, frame: Frame) -> Self {
        Self { name, theirs: frame.clone(), ours: frame }
    }
}

struct Why {
    why: &'static str,
    /// Whether the two cards still know the same after it.
    goes_on: bool,
}

impl Why {
    fn over(why: &'static str) -> Option<Self> {
        Some(Self { why, goes_on: false })
    }

    fn goes_on(why: &'static str) -> Option<Self> {
        Some(Self { why, goes_on: true })
    }
}

type Answer<'a> = Option<&'a [u8]>;

/// A reader that asks anything, and knows why two cards can answer otherwise. An answer is without its checksum, and in
/// FeliCa without its length.
trait Curious {
    /// None turns the field off.
    fn next(&mut self, chance: &mut Chance) -> Option<Question>;

    /// Whether two answers mean the same without being equal.
    fn is_same(&self, _: &Question, _: Answer<'_>, _: Answer<'_>) -> bool {
        false
    }

    fn why(&self, question: &Question, ours: Answer<'_>, theirs: Answer<'_>) -> Option<Why>;

    /// Why this question stops the Flipper that has Momentum.
    fn why_stopped(&self, _: &Question) -> Option<&'static str> {
        None
    }

    /// What came back.
    fn told(&mut self, question: &Question, ours: Answer<'_>, theirs: Answer<'_>);
}

/// After a difference the two are not at the same place any more, so most conversations end there.
fn any_questions(oracle: &mut Oracle, chance: &mut Chance, count: usize, kind: Kind, title: &'static str) -> Tally {
    let mut tally = Tally::new(title);
    for _ in 0..count {
        let card = Card::some(kind, chance);
        let mut asker: Box<dyn Curious> = match &card {
            Card::Lite(card) => Box::new(lite::Asker::new(card)),
            Card::Tag(card) => Box::new(tag::Asker::new(card)),
            Card::Slix(card, slix) => Box::new(slix::Asker::new(card, slix)),
        };
        let mut theirs = Theirs::new(oracle, &card);
        let length = 1 + chance.below(6);
        card.clone().emulate(|ours| {
            for _ in 0..length {
                let Some(question) = asker.next(chance) else {
                    ours.field_lost();
                    oxiflipper_nfc::Card::field_lost(&mut theirs);
                    continue;
                };
                let our_answer = said(ours.heard(&question.ours)).map(|answer| content(kind, &answer));
                let their_answer = match theirs.say(&question.theirs) {
                    Ok(answer) => answer.map(|answer| content(kind, &answer)),
                    Err(crash) => {
                        tally.differ(question.name, asker.why_stopped(&question), || {
                            format!("{} at {}, {}", crash.0, theirs.talked.join(" "), theirs.file)
                        });
                        break;
                    }
                };
                let (a, b) = (our_answer.as_deref(), their_answer.as_deref());
                if a == b || asker.is_same(&question, a, b) {
                    let how = if a.is_some() { "the same answer" } else { "both silent" };
                    tally.same(format!("{}: {how}", question.name));
                } else {
                    let why = asker.why(&question, a, b);
                    tally.differ(question.name, why.as_ref().map(|why| why.why), || {
                        let shown = |answer: Answer<'_>| answer.map_or("silence".into(), hex);
                        format!("{}: ours {}, theirs {}, {}", theirs.talked.join(" "), shown(a), shown(b), theirs.file)
                    });
                    if !why.is_some_and(|why| why.goes_on) {
                        break;
                    }
                }
                asker.told(&question, a, b);
            }
        });
    }
    tally
}

/// Without checksum, and without the length of FeliCa.
fn content(kind: Kind, answer: &[u8]) -> Vec<u8> {
    let mut frame = Frame::new();
    frame.extend(answer);
    let content = match kind {
        Kind::Lite => frame.checked(Checksum::F).and_then(|answer| answer.get(1..)),
        Kind::Tag | Kind::Slix => frame.checked(Checksum::B),
    };
    content.unwrap_or_default().to_vec()
}
