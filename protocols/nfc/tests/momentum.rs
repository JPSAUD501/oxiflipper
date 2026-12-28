// SPDX-License-Identifier: GPL-3.0-only

//! Our reader and our card in the conversations that Momentum's had, frame by frame.

use oxiflipper_golden::{Case, open};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Ats, Introduced, Loading, Message, Next, Talk, Work};
use oxiflipper_nfc::file::{HeadReader, load};
use oxiflipper_nfc::{
    Card, Chosen, Frame, Heard, Protocol, Rate, Rates, Reaction, Reader, Reply, Step, Tag, Told, Trouble, a, air, b,
};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex")).collect()
}

fn frame(text: &str) -> Frame {
    let (bytes, bits) = text.split_once('/').unwrap_or((text, ""));
    let mut frame = Frame::new();
    match bits.parse() {
        Ok(bits) => frame.push_bits(hex(bytes)[0], bits),
        Err(_) => frame.extend(&hex(bytes)),
    }
    frame
}

fn written(frame: &Frame) -> String {
    let bytes: String = frame.bytes().iter().map(|byte| format!("{byte:02X}")).collect();
    if frame.is_whole() { bytes } else { format!("{bytes}/{}", frame.bits()) }
}

/// Sends these commands, and keeps what comes back.
#[derive(Default)]
struct Script {
    commands: Vec<Vec<u8>>,
    answers: Vec<Vec<u8>>,
    trouble: Option<Trouble>,
    says_goodbye: bool,
}

impl Script {
    /// What the recorder asked Momentum to send. A command in parts is one that we take apart ourselves.
    fn of(asked: &str) -> Self {
        let mut script = Self::default();
        let mut start = Vec::new();
        for what in asked.split(',') {
            if let Some(part) = what.strip_prefix("more=") {
                start = hex(part);
            } else if let Some(part) = what.strip_prefix("send=").or(what.strip_prefix("wait=")) {
                script.commands.push([std::mem::take(&mut start), hex(part)].concat());
            }
            script.says_goodbye |= what == "deselect";
        }
        script
    }
}

impl Talk for Script {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, command: &mut Message) -> Next {
        if let Some(trouble) = self.trouble {
            return Next::Fail(trouble);
        }
        match self.commands.get(self.answers.len()) {
            Some(next) => {
                command.extend(next);
                Next::Send
            }
            None if std::mem::take(&mut self.says_goodbye) => Next::Wake { turns_off: false },
            None => Next::Over,
        }
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        match answer {
            Ok(answer) => self.answers.push(answer.to_vec()),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }
}

/// Gives a reader the answers of a card one by one, and then silence. The frames that it sent come back, with how long
/// it wants to wait for each answer. It starts without the field, as Momentum's does.
fn play(reader: &mut impl Reader, answers: &[&str]) -> Vec<(String, u32)> {
    assert!(matches!(reader.next(), Step::Reset(_)));
    let mut answers = answers.iter();
    let mut sent = Vec::new();
    loop {
        match reader.next() {
            Step::Send(send) => sent.push((written(send.frame), send.listen.within.0)),
            Step::Reset(_) => {
                sent.push(("off".into(), 0));
                continue;
            }
            Step::Over => return sent,
            Step::Wait(_) => continue,
        }
        match answers.next() {
            None | Some(&"-") => reader.heard(Heard::Silence),
            Some(&"!") => reader.heard(Heard::Broken),
            Some(answer) => reader.heard(Heard::Frame(&frame(answer))),
        }
        assert!(sent.len() < 100, "a reader that never ends");
    }
}

/// Where we do otherwise on purpose: what our reader sends after the frames that both send, and how it ends.
///
/// Momentum gives up at the first thing that goes wrong. We ask again, as the standard says, so a card that is held badly
/// is read all the same.
fn ours(name: &str) -> Option<(&'static [&'static str], Result<(), Trouble>)> {
    // Turning the field off is the way to make a card listen to the same question again. This one does not answer any
    // more. A card that was talking goes to sleep at the first question, and wakes at the second.
    const AGAIN: &[&str] = &["off", "52/7", "52/7", "52/7", "52/7"];
    // It was chosen once, so it is somewhere near. The recording has an answer to Momentum's next command, which our first
    // question gets.
    const INTRODUCED_AGAIN: &[&str] = &["off", "52/7", "off", "52/7", "52/7", "off", "52/7", "52/7"];
    const BLOCK_AGAIN: &[&str] = &["B267C7", "B267C7", "B267C7"];
    Some(match name {
        // One question can get lost, so it is asked again. That takes a few milliseconds.
        "nobody there" => (&["52/7"; 5], Err(Trouble::Gone)),
        "half an ATQA" | "a broken ATQA" | "silent after the ATQA" | "a number without its check" => {
            (AGAIN, Err(Trouble::Gone))
        }
        "a SAK that does not come" | "a SAK with a wrong checksum" | "a SAK of two bytes" => {
            (AGAIN, Err(Trouble::Gone))
        }
        // Momentum takes a number that did not come through for the one of the card, and goes on to its next command.
        "a number with a wrong check" => (&["off", "52/7", "off", "52/7", "52/7"], Err(Trouble::Gone)),
        // Momentum drops the first part and never asks for the second. The next command gets that as its answer. We ask
        // for it, and the recording ends before our next command has an answer.
        "an answer in two parts" => (&["A36FC6", "0201993C", "B267C7", "B267C7", "B267C7"], Err(Trouble::Silent)),
        "a card that needs no time" => (&["B267C7"], Ok(())),
        "a card that needs 60 times as long" | "a block that is not the next one" => {
            (BLOCK_AGAIN, Err(Trouble::Unexpected))
        }
        // Nothing comes after it, and that is still not a card that says nothing.
        "a broken answer" | "an answer with a wrong checksum" => (BLOCK_AGAIN, Err(Trouble::Damaged)),
        "no answer" => (BLOCK_AGAIN, Err(Trouble::Silent)),
        // No card may say so. What it wants is not clear, and it can always give its own answer once more.
        "a card that asks for a block again" => (BLOCK_AGAIN, Err(Trouble::Unexpected)),
        // A card that says nothing has to start over.
        "an ATS that is too short" | "an ATS with a wrong length" | "an ATS that does not come" => {
            (INTRODUCED_AGAIN, Err(Trouble::Gone))
        }
        "type B, nobody there" => (&["0500083973"; 2], Err(Trouble::Gone)),
        // There can be several, so it asks them to take turns, and then all of them once more.
        "type B, broken" => (&["050009B062", "1554B7", "0500083973", "0500083973", "0500083973"], Err(Trouble::Gone)),
        // The standard has a longer answer too.
        "type B with 13 bytes" => (&["1D1122334400080100DB35", "off", "0500083973", "0500083973"], Err(Trouble::Gone)),
        "type B that is not chosen" | "type B that takes another number" => {
            (&["off", "0500083973", "0500083973"], Err(Trouble::Gone))
        }
        // The upper half of the byte says how long a chain can be, and is no reason to refuse the card.
        "type B that says how long a chain can be" => (&[], Ok(())),
        "type B that needs time" => (&["F2017651", "B2E166", "B2E166", "B2E166"], Err(Trouble::Silent)),
        _ => return None,
    })
}

fn talk(case: &Case) -> (Vec<&str>, Vec<&str>) {
    let sent = case.all("reader").map(|line| line.split(' ').next().unwrap_or_default());
    (sent.collect(), case.all("card").collect())
}

#[test]
fn our_reader_sends_what_momentum_sends() {
    for case in open("nfc-base/readers").cases() {
        let name = case.name();
        let (theirs, answers) = talk(case);
        let script = Script::of(case.get("asked"));
        let wants_blocks = script.says_goodbye || !script.commands.is_empty();
        let (sent, result, uid, heard) = match case.get("type") {
            "a" if wants_blocks => {
                let mut reader = a::Reader::new(Asking::new(script));
                let sent = play(&mut reader, &answers);
                let uid = reader.identity().map(|card| card.uid.bytes().to_vec());
                (sent, reader.result(), uid, reader.into_dialog().into_talk().answers)
            }
            "a" => {
                let mut reader = a::Reader::new(());
                let sent = play(&mut reader, &answers);
                let uid = reader.identity().map(|card| card.uid.bytes().to_vec());
                (sent, reader.result(), uid, Vec::new())
            }
            _ => {
                let mut reader = b::Reader::new(Asking::new(script));
                let sent = play(&mut reader, &answers);
                let uid = reader.identity().map(|card| card.uid.to_vec());
                (sent, reader.result(), uid, reader.into_dialog().into_talk().answers)
            }
        };
        let result = result.expect("it is over");
        let frames: Vec<&str> = sent.iter().map(|(frame, _)| frame.as_str()).collect();
        if let Some((more, end)) = ours(name) {
            let both = frames.len() - more.len();
            assert_eq!(frames[both..], *more, "{name}");
            assert!(theirs.starts_with(&frames[..both]) || frames[..both].starts_with(&theirs), "{name}");
            assert_eq!(result, end, "{name}");
            continue;
        }

        let is_question =
            |frame: &&str| *frame != "B3EED6" && !(name == "type B, a goodbye" && frame.starts_with("50"));
        let theirs: Vec<&str> = theirs.into_iter().filter(is_question).collect();
        // After the goodbye, our reader chooses the card again.
        assert_eq!(frames[..theirs.len()], theirs, "{name}");
        assert!(frames.len() == theirs.len() || name == "a goodbye", "{name}: {frames:?}");
        if name != "a goodbye" {
            assert_eq!(result, Ok(()), "{name}");
        }

        let mut did = case.all("did").map(hex);
        assert_eq!(uid, did.next(), "{name}");
        let did: Vec<Vec<u8>> = did.filter(|bytes| !bytes.is_empty()).collect();
        assert_eq!(heard, did, "{name}");

        // We never give up sooner, but for two blocks. After a request for more time, Momentum waits 5 seconds whatever
        // the card asked for. For a goodbye the standard has a time of its own.
        let withins = case.all("reader").filter_map(|line| line.split(' ').next_back()?.parse::<u32>().ok());
        for ((frame, ours), theirs) in sent.iter().zip(withins) {
            assert!(
                *ours >= theirs || frame.starts_with("F2") || frame.starts_with("C2"),
                "{name}: {ours} for {frame}, and {theirs}"
            );
        }
    }
}

/// Answers with what the card in a recorded conversation said, and asks for time when that one did.
struct Recorded {
    blocks: std::vec::IntoIter<Vec<u8>>,
}

impl Recorded {
    fn new(answers: &[&str]) -> Self {
        let is_message = |frame: &Vec<u8>| matches!(frame[0], 0x02 | 0x03 | 0xF2);
        let blocks: Vec<_> = answers.iter().map(|answer| hex(answer)).filter(is_message).collect();
        Self { blocks: blocks.into_iter() }
    }
}

impl Application for Recorded {
    fn chosen(&mut self) {}

    fn command(&mut self, _: &[u8], answer: &mut Message) -> Work {
        self.resume(answer)
    }

    fn resume(&mut self, answer: &mut Message) -> Work {
        let Some(block) = self.blocks.next() else { return Work::Silence };
        if block[0] == 0xF2 {
            return Work::Later(block[1]);
        }
        answer.extend(&block[1..block.len() - 2]);
        Work::Done
    }
}

fn answer(card: &mut dyn Card, question: &str) -> Option<String> {
    match card.heard(&frame(question)) {
        Reply::Send { frame, .. } => Some(written(frame)),
        Reply::Silence | Reply::Sleep => None,
    }
}

/// The recorded answers are the ones that a right card gives, wherever Momentum's reader was happy with them.
#[test]
fn our_card_answers_momentums_reader() {
    let mut count = 0;
    for case in open("nfc-base/readers").cases() {
        // Here the recorded card does what ours never would.
        let is_wrong = ["a number with a wrong check", "a card that needs no time"].contains(&case.name());
        if is_wrong || case.all("then").any(|end| end != "ok") {
            continue;
        }
        let (sent, answers) = talk(case);
        let mut check = |card: &mut dyn Card| {
            for (question, theirs) in sent.iter().zip(&answers) {
                assert_eq!(answer(card, question).as_deref(), Some(*theirs), "{}: {question}", case.name());
            }
            count += 1;
        };
        let first = hex(answers[0]);
        if case.get("type") == "b" {
            let identity = b::Identity {
                uid: first[1..5].try_into().expect("4 bytes"),
                application: first[5..9].try_into().expect("4 bytes"),
                protocol: first[9..12].try_into().expect("3 bytes"),
            };
            let blocks = &answers[2..];
            if case.get("asked").ends_with("halt") {
                // The goodbye of ISO14443-3, which a card that takes messages does not hear in the standard.
                continue;
            }
            check(&mut b::Chip::new(identity, Answering::new(Ats::default(), Recorded::new(blocks))));
            continue;
        }
        let uid = a::Uid::new(&hex(case.get("did"))).expect("a number");
        let introduction = sent.iter().position(|frame| *frame == "E0803173");
        let sak = hex(answers[introduction.unwrap_or(answers.len()) - 1])[0];
        let identity = a::Identity { uid, atqa: [first[1], first[0]], sak };
        match introduction {
            None => check(&mut a::Chip::new(identity, ())),
            Some(at) => {
                let ats = hex(answers[at]);
                let ats = Ats::new(&ats[..ats.len() - 2]).expect("a right one");
                check(&mut a::Chip::new(identity, Answering::new(ats, Recorded::new(&answers[at + 1..]))));
            }
        }
    }
    assert!(count > 15);
}

/// The app of the oracle: the command, and 90 00.
struct Repeating;

impl Application for Repeating {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        answer.extend(command);
        answer.extend(&[0x90, 0x00]);
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

/// What our card answers where Momentum's says something else, or nothing. Each line is a question of the reader.
fn our_answers(name: &str) -> Option<&'static [Option<&'static str>]> {
    const ATS: Option<&str> = Some("05788071006F7C");
    const FIRST: Option<&str> = Some("0200A490003563");
    Some(match name {
        // A NAK is a question, and no answer to one. Momentum's own reader does not take it either.
        "a question if it is there" => &[ATS, FIRST, Some("A2E6D7"), Some("A2E6D7")],
        // Momentum's card says that something is missing, so the reader has to carry out the command twice or give up.
        "an answer that was lost" => &[ATS, FIRST, FIRST],
        // Momentum's app gets half a command.
        "a command in two parts" => &[ATS, Some("A2E6D7"), Some("0300A4040090002C83")],
        // It cannot talk any faster, so it does not say that it will.
        "a faster bit rate" => &[Some("06757781028002F0"), None],
        // These get nothing from a card in the standard. There is no block to say again, the block is for another card, or
        // it is none at all.
        "nothing to say again" => &[ATS, None],
        "a block for another card" => &[Some("06757781028002F0"), Some("0A0100A490001260"), None],
        "what is no block" => &[ATS, None, None],
        // The goodbye alone, as a card says it.
        "a goodbye and more" => &[ATS, Some("C2E0B4")],
        _ => return None,
    })
}

fn head(file: &[u8]) -> Protocol {
    let mut reader = HeadReader::new();
    let mut protocol = None;
    oxiflipper_files::parts(file, |part| {
        if protocol.is_none() {
            protocol = reader.read(&part)?.map(|head| head.protocol);
        }
        Ok::<_, oxiflipper_files::Error>(())
    })
    .expect("a file");
    protocol.expect("a protocol")
}

#[test]
fn our_card_answers_as_momentums_card() {
    for case in open("nfc-base/cards").cases() {
        let file = case.quoted("file");
        let (identity, ats) = if head(&file) == Protocol::Iso14443_3a {
            let mut loading = a::Loading::default();
            load(&file, Protocol::Iso14443_3a, &mut loading).expect("a file");
            (loading.identity().expect("a card"), None)
        } else {
            let mut loading = Loading::default();
            load(&file, Protocol::Iso14443_4a, &mut loading).expect("a file");
            let card = loading.card().expect("a card");
            (card.identity, Some(card.ats))
        };
        let [high, low] = identity.atqa;
        assert_eq!(identity.uid.bytes(), case.hex("uid"));
        assert_eq!(([low, high].to_vec(), vec![identity.sak]), (case.hex("atqa"), case.hex("sak")));

        // One entry for each question, with the answer when there is one.
        let mut theirs: Vec<(&str, Option<&str>)> = Vec::new();
        for (who, what) in case.fields() {
            match (who, theirs.last_mut()) {
                ("reader", _) => theirs.push((what, None)),
                ("card", Some((_, answer))) => *answer = Some(what),
                _ => {}
            }
        }
        let mut number;
        let mut blocks;
        let card: &mut dyn Card = match ats {
            None => {
                number = a::Chip::new(identity, ());
                &mut number
            }
            Some(ats) => {
                blocks = a::Chip::new(identity, Answering::new(ats, Repeating));
                &mut blocks
            }
        };
        // The chip of the radio chooses it by itself.
        card.chosen();
        for (at, (question, theirs)) in theirs.into_iter().enumerate() {
            let expected = our_answers(case.name()).map_or(theirs, |ours| ours[at]);
            let ours = match card.heard(&frame(question)) {
                Reply::Send { frame, .. } => Some(written(frame)),
                Reply::Silence | Reply::Sleep => None,
            };
            assert_eq!(ours.as_deref(), expected, "{}: {question}", case.name());
        }
    }
}

/// Momentum's card in the words of the recording. It takes no question that is not there.
struct TheirCard<'a>(std::vec::IntoIter<(&'a str, &'a str)>);

impl Tag for TheirCard<'_> {
    fn chosen(&mut self, _: Chosen) {}

    fn told(&mut self, told: Told<'_>, answer: &mut Frame) -> Reaction {
        let Told::Checked(question) = told else { panic!("our reader sent something broken") };
        let (theirs, reply) = self.0.next().expect("a question that Momentum heard");
        assert_eq!(question, &hex(theirs)[..question.len()]);
        answer.extend(&hex(reply));
        Reaction::Send { has_checksum: false, is_last: false }
    }
}

#[test]
fn our_reader_talks_to_momentums_card() {
    let golden = open("nfc-base/cards");
    let case = golden.cases().iter().find(|case| case.name() == "commands").expect("it is there");
    let (questions, answers) = talk(case);
    let script = Script { commands: vec![hex("00A4"), hex("01"), hex("02")], ..Script::default() };
    let mut reader = a::Reader::new(Asking::new(script));
    let uid = a::Uid::new(&case.hex("uid")).expect("a number");
    let identity = a::Identity { uid, atqa: [0x03, 0x44], sak: 0x20 };
    let lines: Vec<_> = questions.into_iter().zip(answers).collect();
    let mut card = a::Chip::new(identity, TheirCard(lines.into_iter()));
    let is_over = air::meet(&mut reader, &mut [(oxiflipper_nfc::Technology::A, &mut card)], |_| air::Harm::None, 50);
    assert_eq!((is_over, reader.result()), (true, Some(Ok(()))));
    assert_eq!(reader.dialog().talk().answers, [hex("00A49000"), hex("019000"), hex("029000")]);
}

/// Momentum has four things wrong here, and the standard (ISO/IEC 14443-3, 7.9.4, and 14443-4, 5.2) is right:
///
/// - It takes the rates of a card of type A for those of the reader, and the other way round, and denies that a card that
///   can do more than 106 can do 106 too.
/// - The bit without a meaning takes the meaning from the other rates. It believes them.
/// - A card that does not say how long it takes, or says it with a code that means nothing yet, has 65,536 cycles.
/// - A card that says nothing takes 32 bytes, and a code for more than 4096 bytes counts as that.
#[test]
fn a_card_is_talked_to_as_it_says() {
    const RATES: [Rate; 4] = [Rate::K106, Rate::K212, Rate::K424, Rate::K848];
    for case in open("nfc/terms").cases() {
        let name = case.name();
        let (kind, bytes) = name.split_once(' ').expect("a kind and bytes");
        let is_a = kind == "ats";
        let terms = if is_a {
            Ats::new(&hex(bytes)).expect("a whole one").terms()
        } else {
            let protocol = hex(bytes).try_into().expect("three bytes");
            b::Identity { uid: [0; 4], application: [0; 4], protocol }.terms()
        };

        let longest = match (name, case.get("longest")) {
            ("ats 01", _) => 32,
            (_, "0") => 4096,
            (_, theirs) => theirs.parse().expect("a number"),
        };
        assert_eq!(terms.longest, longest, "{name}");
        let wait = match case.get("wait") {
            "1620" | "9000" => 65_536,
            theirs => theirs.parse().expect("a number"),
        };
        assert_eq!(terms.wait.0, wait, "{name}");
        let is = |key: &str| case.get(key) == "true";
        assert_eq!((terms.takes_addresses, terms.takes_numbers), (is("address"), is("number")), "{name}");

        let theirs: Vec<&str> = case.get("rates").split(' ').collect();
        let is_unknown = matches!(name, "ats 03150F" | "atqb 0F8152");
        assert!(terms.rates.allow(Rate::K106, Rate::K106), "{name}");
        for (rate, number) in RATES.into_iter().zip([106, 212, 424, 848]).skip(1) {
            let has = |who: &str| !is_unknown && theirs.contains(&format!("{who}-{number}").as_str());
            let (reader, card) = if is_a { ("card", "reader") } else { ("reader", "card") };
            let hears = RATES.into_iter().any(|other| terms.rates.allow(rate, other));
            let talks = RATES.into_iter().any(|other| terms.rates.allow(other, rate));
            assert_eq!((hears, talks), (has(reader), has(card)), "{name} at {number}");
        }
    }
}

/// The same rate both ways, or any two of those that the card can do.
#[test]
fn a_card_that_wants_one_rate_gets_one() {
    let (any, same) = (Rates::new(0x33), Rates::new(0xB3));
    assert!(any.allow(Rate::K212, Rate::K424) && any.allow(Rate::K106, Rate::K212));
    assert!(same.allow(Rate::K424, Rate::K424));
    assert!(!same.allow(Rate::K212, Rate::K424) && !same.allow(Rate::K106, Rate::K212));
}
