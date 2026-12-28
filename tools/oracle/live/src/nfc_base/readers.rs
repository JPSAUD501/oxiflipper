// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::blocks::{Answering, Asking, Ats, Introduced, Message, Next, Talk};
use oxiflipper_nfc::{Card as _, Frame, Heard, Reader, Reply, Step, Trouble, a, b};

use super::{
    Card, EMPTY_BLOCK, Repeating, a_number, an_ats, checked, frame, hex, is_an_empty_block, never, repeated,
    some_commands, talk, unhex, written,
};
use crate::chance::Chance;
use crate::oracle::Oracle;
use crate::tally::Tally;

/// Sends commands one by one, and keeps the answers.
struct Asker {
    commands: Vec<Vec<u8>>,
    answers: Vec<Vec<u8>>,
    trouble: Option<Trouble>,
}

impl Asker {
    fn reader(commands: &[Vec<u8>]) -> a::Reader<Asking<Self>> {
        a::Reader::new(Asking::new(Self { commands: commands.to_vec(), answers: Vec::new(), trouble: None }))
    }
}

impl Talk for Asker {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, command: &mut Message) -> Next {
        match (self.trouble, self.commands.get(self.answers.len())) {
            (Some(trouble), _) => Next::Fail(trouble),
            (None, Some(next)) => {
                command.extend(next);
                Next::Send
            }
            (None, None) => Next::Over,
        }
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        match answer {
            Ok(answer) => self.answers.push(answer.to_vec()),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }
}

/// More steps than any conversation here needs.
const ENDLESS: usize = 1000;

fn sends(commands: &[Vec<u8>]) -> String {
    commands.iter().map(|command| format!(",send={}", hex(command))).collect()
}

/// Our reader and Momentum's hear the same answers, whatever they ask. Half of the time one of them is damaged.
pub fn both(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Both readers hear the same answers");
    for _ in 0..count {
        let commands = some_commands(chance, 3, 8);
        let mut answers = good_answers(chance, commands.len());
        let damaged = chance.one_in(2).then(|| {
            let at = chance.below(answers.len());
            damage(chance, &mut answers[at]);
            at
        });
        let what = match damaged {
            None => "nothing damaged",
            Some(0) => "the first answer damaged",
            Some(1) => "the number damaged",
            Some(2) => "the kind of card damaged",
            Some(3) => "how it talks damaged",
            Some(_) => "a block damaged",
        };

        let (sent, result, heard) = play(&commands, &answers);
        let words = answers.iter().map(|answer| hex(answer)).collect::<Vec<_>>().join(" ");
        let example = |theirs: &str| format!("{words}: ours {sent:?} {result:?}, theirs {theirs}");
        let theirs = match oracle.ask(&format!("nfc-base ask a choose,ats{} {words}", sends(&commands))) {
            Ok(theirs) => theirs,
            Err(crash) => {
                let is_ours_fine = damaged.is_some() || result == Ok(());
                let why = (is_an_empty_block(&crash) && is_ours_fine).then_some(EMPTY_BLOCK);
                tally.differ(what, why, || example("stopped"));
                continue;
            }
        };
        let talk = talk(&theirs);
        let frames: Vec<&str> =
            talk.iter().filter_map(|line| line.strip_prefix("reader ")?.split(' ').next()).collect();
        let did: Vec<Vec<u8>> = talk.iter().filter_map(|line| line.strip_prefix("did ")).map(unhex).collect();
        let is_theirs_fine = talk
            .iter()
            .all(|line| *line == "ok" || ["reader ", "card ", "did "].iter().any(|who| line.starts_with(who)));

        match (result, is_theirs_fine) {
            (Ok(()), true) if sent == frames && did[2..] == heard[..] => {
                tally.same(format!("{what}: the same frames and answers"));
            }
            (Err(_), false) => tally.same(format!("{what}: no reader gets through")),
            // The wrong frames that come out of chance here have a good checksum. So this is not about being right, but
            // about who asks again and who gives up.
            (Ok(()), false) if damaged.is_some() => {
                tally.differ(what, Some("we ask again and get through"), || example(&format!("{talk:?}")));
            }
            (Err(_), true) => {
                let is_wrong = answers[1].len() == 5 && answers[1].iter().fold(0, |sum, byte| sum ^ byte) != 0;
                let why = is_wrong.then_some("Momentum believes a number with a wrong check");
                tally.differ(what, why, || example(&format!("{talk:?}")));
            }
            _ => tally.differ(what, None, || example(&format!("{talk:?}"))),
        }
    }
    tally
}

/// Of a card with a number of 4 bytes: to being chosen, to being asked how it talks, and to so many commands. Now and then
/// it asks for time.
fn good_answers(chance: &mut Chance, commands: usize) -> Vec<Vec<u8>> {
    let number = a_number(chance, 4);
    let check = number.iter().fold(0, |sum, byte| sum ^ byte);
    let mut answers = vec![vec![4, 0], [&number[..], &[check]].concat(), checked(&[0x20]), checked(&an_ats(chance))];
    for at in 0..commands {
        while chance.one_in(4) {
            answers.push(checked(&[0xF2, 1 + chance.below(59) as u8]));
        }
        let length = chance.below(12);
        answers.push(checked(&[&[2 | (at % 2) as u8][..], &chance.bytes(length)].concat()));
    }
    answers
}

fn damage(chance: &mut Chance, answer: &mut Vec<u8>) {
    match chance.below(4) {
        0 => answer.truncate(1),
        1 => {
            let at = chance.below(answer.len());
            answer[at] ^= 1 << chance.below(8);
        }
        2 => answer.push(chance.byte()),
        _ => {
            let length = 3 + chance.below(5);
            *answer = checked(&chance.bytes(length));
        }
    }
}

type Played = (Vec<String>, Result<(), Trouble>, Vec<Vec<u8>>);

/// What our reader sends when it hears these one by one and then nothing, how it ends, and the answers that it gives.
fn play(commands: &[Vec<u8>], answers: &[Vec<u8>]) -> Played {
    let mut reader = Asker::reader(commands);
    // It starts without the field, as Momentum does before it asks for the first time.
    assert!(matches!(reader.next(), Step::Reset(_)));
    let mut sent = Vec::new();
    let mut left = answers.iter();
    loop {
        assert!(sent.len() < ENDLESS, "a reader that never ends");
        match reader.next() {
            Step::Over => break,
            Step::Wait(_) => continue,
            Step::Reset(_) => {
                sent.push("off".into());
                continue;
            }
            Step::Send(send) => sent.push(written(send.frame)),
        }
        match left.next() {
            Some(answer) => reader.heard(Heard::Frame(&frame(answer))),
            None => reader.heard(Heard::Silence),
        }
    }
    let result = reader.result().expect("it is over");
    (sent, result, reader.into_dialog().into_talk().answers)
}

/// Momentum's reader chooses our card and sends commands to it.
pub fn theirs_with_our_card(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Momentum's reader with our card");
    for i in 0..count {
        let commands = some_commands(chance, 5, 200);
        let number = a_number(chance, [4, 7, 10][i % 3]);
        // Momentum's reader sends all in one frame, so the card has to take the longest.
        let mut ats = an_ats(chance);
        ats[1] = ats[1] & 0xF0 | 8;
        let card = Card::new(&number, ats);
        let of_b = b::Identity { uid: [1, 2, 3, i as u8], application: [5, 6, 7, 8], protocol: [0, 0x81, 0x71] };

        let is_b = chance.one_in(3);
        let (what, chosen) = if is_b { ("type B", hex(&of_b.uid)) } else { ("type A", hex(&number)) };
        let mut chip: Box<dyn oxiflipper_nfc::Card> = if is_b {
            Box::new(b::Chip::new(of_b, Answering::new(Ats::default(), Repeating)))
        } else {
            Box::new(a::Chip::new(card.identity, Answering::new(card.ats(), Repeating)))
        };

        let does = format!("{}{}", if is_b { "b choose" } else { "a choose,ats" }, sends(&commands));
        let mut answers: Vec<String> = Vec::new();
        loop {
            let answer = oracle.ask(&format!("nfc-base ask {does} {}", answers.join(" "))).unwrap_or_else(never);
            let talk = talk(&answer);
            let question = talk.iter().filter_map(|line| line.strip_prefix("reader ")).nth(answers.len());
            if let Some(question) = question {
                let reply = chip.heard(&heard_frame(question));
                answers.push(if let Reply::Send { frame, .. } = reply { written(frame) } else { "-".into() });
                continue;
            }
            let did: Vec<&str> = talk.iter().filter_map(|line| line.strip_prefix("did ")).collect();
            let expected = commands.iter().map(|command| hex(&repeated(command)));
            let expected: Vec<String> =
                std::iter::once(chosen).chain((!is_b).then(String::new)).chain(expected).collect();
            if did == expected && !talk.contains(&"card -") {
                tally.same(format!("{what}: every answer is right"));
            } else {
                tally.differ(what, None, || format!("{talk:?}"));
            }
            break;
        }
    }
    tally
}

/// From a line of the oracle, which says after the frame how long its reader waits.
pub fn heard_frame(question: &str) -> Frame {
    let word = question.split(' ').next().unwrap_or_default();
    match word.split_once('/') {
        Some((byte, bits)) => Frame::short(unhex(byte)[0], bits.parse().expect("a number of bits")),
        None => frame(&unhex(word)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Air {
    Good,
    /// One frame in 12 of the reader is lost, and one in 12 of the card broken.
    Bad,
}

/// Our reader sends commands to Momentum's card. The chip of the Flipper chooses a card by itself, so that part is ours.
pub fn ours_with_their_card(oracle: &mut Oracle, chance: &mut Chance, count: usize, air: Air) -> Tally {
    let title = if air == Air::Good { "Our reader with Momentum's card" } else { "The same, in very bad air" };
    let mut tally = Tally::new(title);
    let is_bad = air == Air::Bad;
    for _ in 0..count {
        let number = a_number(chance, 7);
        // Momentum's card does not know that a command can come in two parts.
        let mut ats = an_ats(chance);
        ats[1] = ats[1] & 0xF0 | 8;
        let card = Card::new(&number, ats);
        let commands = some_commands(chance, 5, 200);

        let mut chip = a::Chip::new(card.identity, ());
        let mut reader = Asker::reader(&commands);
        // Since it was chosen. The oracle forgets a conversation when it is over, so it hears all of it each time.
        let mut talked: Vec<String> = Vec::new();
        for step in 0.. {
            assert!(step < ENDLESS, "a reader that never ends");
            let question = match reader.next() {
                Step::Over => break,
                Step::Wait(_) => continue,
                Step::Reset(_) => {
                    chip.field_lost();
                    talked.clear();
                    continue;
                }
                Step::Send(send) => send.frame.clone(),
            };
            if is_bad && chance.one_in(12) {
                reader.heard(Heard::Silence);
                continue;
            }
            let reply = if !question.is_whole() || matches!(question.bytes()[0], 0x93 | 0x95 | 0x97) {
                talked.clear();
                match chip.heard(&question) {
                    Reply::Send { frame, .. } => Some(frame.clone()),
                    _ => None,
                }
            } else {
                talked.push(hex(question.bytes()));
                let question = format!("nfc-base card {} {}", card.file(), talked.join(" "));
                let answer = oracle.ask(&question).unwrap_or_else(never);
                talk(&answer).last().and_then(|line| line.strip_prefix("card ")).map(|reply| frame(&unhex(reply)))
            };
            match reply {
                Some(_) if is_bad && chance.one_in(12) => reader.heard(Heard::Broken),
                Some(reply) => reader.heard(Heard::Frame(&reply)),
                None => reader.heard(Heard::Silence),
            }
        }

        let result = reader.result().expect("it is over");
        let answers = reader.into_dialog().into_talk().answers;
        let is_right = answers.iter().zip(&commands).all(|(answer, command)| *answer == repeated(command));
        let example = || format!("{result:?} after {talked:?}, ATS {}", hex(&card.ats));
        match result {
            Ok(()) if is_right => tally.same("every answer is right"),
            Err(trouble) if is_right && is_bad => {
                let why = format!("we gave up ({trouble:?}), and what we have is right");
                tally.differ("not all came", Some(&why), example);
            }
            _ => tally.differ("wrong", None, example),
        }
    }
    tally
}
