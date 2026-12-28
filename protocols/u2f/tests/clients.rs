// SPDX-License-Identifier: GPL-3.0-only

//! What python-fido2 and ssh-keygen (with libfido2) once said to our key, said again. They checked every answer, so each
//! has to come out as it did then. `tools/u2f-clients` records them.

mod support;

use std::path::Path;

use oxiflipper_golden::Golden;
use oxiflipper_pretend::KeyChip;
use oxiflipper_u2f::{Hid, LONGEST, Received, Reply, Start, Token};
use support::{Files, long, run, short};

#[test]
fn programs_get_the_answers_that_they_were_content_with() {
    for client in ["python-fido2", "ssh-keygen"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/clients").join(client).with_extension("golden");
        let golden = Golden::parse(&std::fs::read_to_string(path).expect("it is recorded"));
        let [said] = golden.cases() else { panic!("{client} has one conversation") };

        let (mut card, mut chip) = (Files::default(), KeyChip::default());
        let opened = run(Token::open(&mut card, &mut chip, Start::AsItIs, 0, &mut [0; LONGEST]));
        let (mut token, mut hid) = (opened.expect("the card is empty").token, Hid::new(1));
        let mut answers = Vec::new();
        for (key, value) in said.fields() {
            let (at, packet) = value.split_once(' ').unwrap_or((value, ""));
            match key {
                "in" => {
                    let now = at.parse().expect("a time");
                    match hid.receive(&long(packet), now) {
                        Received::Nothing => {}
                        Received::Answer(packets) | Received::Wink(packets) => answers.extend(packets),
                        Received::Message(message) => {
                            let answer = run(token.answer(&mut card, &mut chip, message.room, message.length, now));
                            answers.extend(message.answer(answer.length));
                        }
                    }
                }
                "agrees" => {
                    let now = at.parse().expect("a time");
                    token.reply(token.question(now).expect("someone asks"), Reply::Agree, now);
                }
                _ => {}
            }
        }
        let answers: Vec<String> = answers.iter().map(|packet| short(packet)).collect();
        assert_eq!(answers, said.all("out").collect::<Vec<_>>(), "{client}");
    }
}
