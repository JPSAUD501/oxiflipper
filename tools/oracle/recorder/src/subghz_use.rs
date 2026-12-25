// SPDX-License-Identifier: GPL-3.0-only

//! What a person does with one saved remote, one thing after the other. Momentum remembers between them.

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::subghz::{Created, body};
use crate::{Book, bytes};

#[derive(Deserialize)]
struct Step {
    has_buttons: Option<bool>,
    sent: Option<Vec<String>>,
    sent_on_release: Option<Vec<String>>,
    text: Option<String>,
}

#[derive(Deserialize)]
struct Used {
    steps: Vec<Step>,
    after: String,
}

/// Up can start the programming of a receiver, and then the next press is not what it was before.
const EVERY_KEY: &str = "ok up ok down left right ok again ok";
const COUNTER: &str = "counter 4660 ok counter 0 ok";

/// How to make a remote (see `subghz create`), what it is, and what a person does with it.
const USES: [(&str, &str, &[&str]); 12] = [
    (
        "KeeLoq",
        "KeeLoq 0x1A34567 0x2 0x41 0 Test_Simple",
        &[EVERY_KEY, COUNTER, "mode 1 ok ok ok mode 0 ok", "step 5 ok up ok"],
    ),
    ("KeeLoq of BFT", "KeeLoq 0x1A34567 0x2 0x41 0x1A34567 BFT", &[EVERY_KEY, "up up up ok", "up again ok"]),
    ("KeeLoq of Aprimatic", "KeeLoq 0x1A34567 0x2 0x41 0 Aprimatic", &[EVERY_KEY]),
    ("KeeLoq of Dea_Mio", "KeeLoq 0x1A34567 0x2 0x41 0 Dea_Mio", &[EVERY_KEY]),
    ("Faac SLH", "\"Faac SLH\" 0x1A345678 0x6 0x41 0x89ABCDEF Test_Faac", &[EVERY_KEY, COUNTER, "up up ok"]),
    ("Star Line", "\"Star Line\" 0x1A3456 0x2 0x41 0 Test_Simple", &[EVERY_KEY, COUNTER]),
    ("Nice FloR-S", "\"Nice FloR-S\" 0x1A34567 0x2 0x41 0 flor", &[EVERY_KEY, COUNTER, "mode 1 ok ok mode 0 ok"]),
    ("Alutech AT-4N", "\"Alutech AT-4N\" 0x1A345678 0x44 0x41 0", &[EVERY_KEY, COUNTER, "mode 1 ok ok mode 0 ok"]),
    ("CAME Atomo", "\"CAME Atomo\" 0x1A345678 0x2 0x41 0", &[EVERY_KEY, COUNTER, "mode 1 ok ok mode 0 ok"]),
    ("Somfy Telis", "\"Somfy Telis\" 0x1A3456 0x2 0x41 0", &[EVERY_KEY, COUNTER]),
    ("Security+ 2.0", "\"Security+ 2.0\" 0x1A345678 0x68 0x41 0", &[EVERY_KEY, "counter 305419896 ok"]),
    ("Phoenix_V2", "Phoenix_V2 0x1A345678 0x2 0x41 0", &[EVERY_KEY, COUNTER]),
];

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let mut cases = Vec::new();
    for (name, remote, uses) in USES {
        let Ok(created) = oracle.ask::<Created>(&format!("subghz create {remote}")) else { continue };
        for person in uses {
            let question = format!("subghz use {} {person}", quote(&bytes(&created.file)));
            let Ok(used) = oracle.ask::<Used>(&question) else { continue };
            let mut case = Case::new(format!("{name}: {person}"));
            case.add("file", quote(&bytes(body(&created.file))));
            for (step, does) in used.steps.iter().zip(steps_of(person)) {
                case.add("app", does);
                if step.has_buttons == Some(false) {
                    case.add("has_buttons", false);
                }
                if let Some(sent) = step.sent.as_ref().filter(|sent| !sent.is_empty()) {
                    case.add("sent", sent.join(" "));
                }
                if let Some(sent) = step.sent_on_release.as_ref().filter(|sent| !sent.is_empty()) {
                    case.add("sent_on_release", sent.join(" "));
                }
                if let Some(text) = &step.text {
                    case.add("text", quote(&bytes(text)));
                }
            }
            case.add("after", quote(&bytes(body(&used.after))));
            cases.push(case);
        }
    }
    book.write("subghz/uses", cases);
}

/// Some take a number.
fn steps_of(person: &str) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for word in person.split(' ') {
        match steps.last_mut() {
            Some(last) if word.starts_with(|c: char| c.is_ascii_digit()) => *last += &format!(" {word}"),
            _ => steps.push(word.to_owned()),
        }
    }
    steps
}
