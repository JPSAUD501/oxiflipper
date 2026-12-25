// SPDX-License-Identifier: GPL-3.0-only

//! Our tag in the conversations that Momentum's had, command by command, and our reader and writer where Momentum's were.

use oxiflipper_golden::{Case, open};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Message, Talk, Work};
use oxiflipper_nfc::file::load;
use oxiflipper_nfc::{Protocol, Technology, a};
use oxiflipper_type4::{Chip, Container, Emulated, Loading, Reading, Tag, Writing};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex")).collect()
}

fn written(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn tag<'a>(case: &Case, field: &str, memory: &'a mut [u8]) -> Tag<'a> {
    let mut tag = Tag::new(memory);
    load(&case.quoted(field)[..], Protocol::Type4, &mut Loading::new(&mut tag)).expect("Momentum opens it");
    tag
}

/// What the reader said and what the card answered.
fn talk(case: &Case) -> Vec<(&str, &str)> {
    let mut fields = case.fields().filter(|(key, _)| ["reader", "card"].contains(key)).peekable();
    let mut talk = Vec::new();
    while let Some((_, question)) = fields.next() {
        talk.push((question, fields.next_if(|(key, _)| *key == "card").map_or("-", |(_, answer)| answer)));
    }
    talk
}

#[test]
fn our_tag_says_what_momentums_does() {
    let mut other = Vec::new();
    for case in open("nfc-ultralight/type-4").cases().iter().filter(|case| case.find("file").is_some()) {
        let mut memory = [0; 2046];
        let mut tag = tag(case, "file", &mut memory);
        let mut card = Emulated::new(&mut tag);
        for (question, theirs) in talk(case) {
            let mut answer = Message::new();
            assert_eq!(card.command(&hex(question), &mut answer), Work::Done);
            let ours = written(&answer);
            if ours != theirs {
                other.push(format!("{}, {question}: ours {ours}, theirs {theirs}", case.name()));
            }
        }
    }
    // Momentum's says nothing at all to half a command.
    assert_eq!(other, ["other commands, 00A4: ours 6800, theirs -"]);
}

/// Lets our reader or writer talk with a card to the end.
fn converse<T: Talk>(talk: T, card: impl Application) -> T {
    let mut memory = [0; 0];
    let mut plain = Tag::new(&mut memory);
    plain.renew([1, 2, 3, 4, 5, 6]);
    let mut reader = a::Reader::new(Asking::new(talk));
    let mut chip = a::Chip::new(plain.identity, Answering::new(plain.ats.clone(), card));
    assert!(meet(&mut reader, &mut [(Technology::A, &mut chip)], |_| Harm::None, 50_000), "it never ends");
    assert_eq!(reader.result(), Some(Ok(())));
    reader.into_dialog().into_talk()
}

#[test]
fn a_message_is_the_same_after_our_reader_and_momentums() {
    let golden = open("nfc-ultralight/type-4");
    let mut count = 0;
    for case in golden.cases().iter().filter(|case| case.find("file").is_some()) {
        let mut memory = [0; 2046];
        let mut original = tag(case, "file", &mut memory);
        match case.get("asked") {
            "read" => {
                let mut memory = [0; 2046];
                let mut copy = Tag::new(&mut memory);
                assert_eq!(converse(Reading::new(&mut copy), Emulated::new(&mut original)).stop(), None);
                assert!(copy.is_whole());
                assert_eq!(copy.message(), tag(case, "file", &mut [0; 2046]).message(), "{}", case.name());
            }
            "write" => {
                let mut memory = [0; 2046];
                let new = tag(case, "new", &mut memory);
                let writing = converse(Writing::new(new.message(), false), Emulated::new(&mut original));
                assert_eq!(writing.stop(), None);
                assert_eq!(original.message(), new.message(), "{}", case.name());
            }
            _ => continue,
        }
        count += 1;
    }
    assert_eq!(count, 5);
}

/// Says these things one after the other, and then that there is nothing.
struct Saying<'a>(Vec<&'a str>);

impl Application for Saying<'_> {
    fn chosen(&mut self) {}

    fn command(&mut self, _: &[u8], answer: &mut Message) -> Work {
        answer.extend(&hex(if self.0.is_empty() { "6A82" } else { self.0.remove(0) }));
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

#[test]
fn a_chip_says_what_it_is() {
    let golden = open("nfc-ultralight/type-4");
    let mut chips = Vec::new();
    for case in golden.cases().iter().filter(|case| case.get("asked") == "version") {
        let mut memory = [0; 0];
        let mut tag = Tag::new(&mut memory);
        converse(Reading::new(&mut tag), Saying(case.all("card").collect()));
        let version = tag.version.expect("it says so");
        let bytes: String = version.0.iter().map(|byte| format!(" {byte:02X}")).collect();
        let saved = String::from_utf8(case.quoted("saved")).expect("a file is text");
        assert!(saved.contains(&format!("PICC Version:{bytes}\n")), "{}: {bytes}", case.name());
        chips.push(version.chip());
    }
    assert_eq!(chips, [Chip::Ntag424, Chip::Desfire]);
}

/// A DESFire with nothing on it. Once it was told to make the application and its two files, it is a Type 4 Tag.
struct Blank<'c, 'r, 'a> {
    version: Vec<&'c str>,
    tag: Emulated<'r, 'a>,
    is_at_container: bool,
    /// What it was told to make, and what went into the first file.
    told: Vec<String>,
}

impl Application for Blank<'_, '_, '_> {
    fn chosen(&mut self) {
        self.tag.chosen();
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        let has = |part: &str| self.told.iter().any(|told| told.starts_with(part));
        let said = match *command {
            [0x90, 0x60 | 0xAF, ..] => self.version.remove(0),
            [0x90, 0x5A | 0xCA | 0xCD, ..] => {
                self.told.push(written(command));
                "9100"
            }
            [0, 0xA4, 4, ..] if !has("90CA") => "6A82",
            [0, 0xA4, _, _, _, 0xE1, 3, ..] if !has("90CD00000901") => "6A82",
            [0, 0xA4, _, _, _, 0xE1, 4, ..] if !has("90CD00000902") => "6A82",
            [0, 0xD6, ..] if self.is_at_container => {
                self.told.push(written(command));
                "9000"
            }
            _ => {
                if command.starts_with(&[0, 0xA4]) {
                    self.is_at_container = command.get(5..7) == Some(&[0xE1, 3]);
                }
                return self.tag.command(command, answer);
            }
        };
        answer.extend(&hex(said));
        Work::Done
    }

    fn resume(&mut self, answer: &mut Message) -> Work {
        self.tag.resume(answer)
    }
}

#[test]
fn a_desfire_is_formatted_as_momentum_does_it() {
    let golden = open("nfc-ultralight/type-4");
    let case = golden.cases().iter().find(|case| case.name().starts_with("a DESFire is made")).expect("it is there");
    let theirs = talk(case);
    let version = theirs.iter().filter(|(question, _)| ["9060", "90AF"].contains(&&question[..4]));
    let mut memory = [0; 2046];
    let mut tag_there = Tag::new(&mut memory);
    tag_there.renew([1, 2, 3, 4, 5, 6]);
    tag_there.container = Some(Container::FORMATTED);
    let mut blank = Blank {
        version: version.map(|(_, answer)| *answer).collect(),
        tag: Emulated::new(&mut tag_there),
        is_at_container: false,
        told: Vec::new(),
    };
    let mut memory = [0; 2046];
    let new = tag(case, "new", &mut memory);
    let writing = converse(Writing::new(new.message(), true), Borrowed(&mut blank));
    assert_eq!(writing.stop(), None);

    let makes = |question: &&str| {
        let start = &question[..4];
        ["905A", "90CA", "90CD"].contains(&start) || question.starts_with("00D600000F")
    };
    let expected: Vec<_> = theirs.iter().map(|(question, _)| *question).filter(makes).collect();
    assert_eq!(expected.len(), 5);
    assert_eq!(blank.told, expected);
    assert_eq!(blank.tag.tag().message(), new.message());
}

/// So that the card is still there after the conversation.
struct Borrowed<'b, A>(&'b mut A);

impl<A: Application> Application for Borrowed<'_, A> {
    fn chosen(&mut self) {
        self.0.chosen();
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        self.0.command(command, answer)
    }

    fn resume(&mut self, answer: &mut Message) -> Work {
        self.0.resume(answer)
    }
}
