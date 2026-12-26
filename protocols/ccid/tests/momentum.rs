// SPDX-License-Identifier: GPL-3.0-only

//! The same computer asks Momentum's own reader and card (`tools/oracle`) and ours.

mod support;

use oxiflipper_ccid::{Atr, Commands, Reader, asked};
use oxiflipper_golden::{Case, open};
use support::{say, test_card};

/// Where ours says something else on purpose, and what it says to each message. All the rest is the same.
fn different() -> Vec<(&'static str, Vec<String>)> {
    let turned_on = "800200000000010000003B00";
    let answers = |answers: &[&str]| answers.iter().map(|answer| (*answer).to_owned()).collect::<Vec<_>>();
    let echoed: String = (0..255).map(|byte| format!("{byte:02X}")).collect();
    vec![
        // Theirs says that all went well, and the parameters are longer than it sends.
        (
            "nothing is in the slot",
            answers(&[
                "81000000000000020000",
                "8000000000000142FE00",
                "8200000000000242FE00",
                "8000000000000942FE00",
                "81000000000004020000",
            ]),
        ),
        ("a card goes out", answers(&[turned_on, "81000000000002020000", "8000000000000942FE00"])),
        // Theirs stays on.
        (
            "a card is turned off",
            answers(&[turned_on, "81000000000002010000", "81000000000003010000", "8000000000000941FE00"]),
        ),
        // Theirs gives what was left of the answer before.
        ("the parameters of T=0", answers(&[turned_on, "820500000000020000001100000A00"])),
        // Theirs says nothing, and takes the next one for more of the same.
        ("a message that nobody knows", answers(&[turned_on, "83000000000002400000"])),
        (
            "a message that nobody knows, and one more",
            answers(&[turned_on, "83000000000002400000", "81000000000003000000"]),
        ),
        // Theirs waits, and takes the next one for the end of the command.
        (
            "a command that was cut, and one more message",
            answers(&[turned_on, "80000000000009400100", "81000000000003000000"]),
        ),
        // Theirs has the data of the answer before in front of the error.
        (
            "an error after some data",
            answers(&[
                turned_on,
                "8004000000000900000062639000",
                "800200000000090000006D00",
                "800200000000090000009000",
            ]),
        ),
        // Theirs takes the 0 for no room at all.
        ("instruction 02 with room for 256", answers(&[turned_on, "8004000000000900000062639000"])),
        // Theirs takes 254 at the most.
        ("instruction 04 with 255 bytes", answers(&[turned_on, &format!("80010100000009000000{echoed}9000")])),
    ]
}

/// What a computer and the card did, and the packets that came back for each message.
fn replay(case: &Case) -> Vec<Vec<Vec<u8>>> {
    let (mut command, mut answer) = ([0; 261], [0; 256]);
    let mut reader = Reader::new(Commands::Short, &mut command, &mut answer);
    let mut answers = Vec::new();
    for (key, value) in case.fields() {
        match (key, value) {
            ("card", "in") => reader.insert(),
            ("card", _) => assert!(reader.remove().is_none(), "the card was doing nothing"),
            ("in", message) => answers.push(say(&mut reader, Atr::SHORTEST, test_card, &from_hex(message))),
            _ => {}
        }
    }
    answers
}

fn recorded(case: &Case) -> Vec<Vec<Vec<u8>>> {
    let mut answers: Vec<Vec<Vec<u8>>> = Vec::new();
    for (key, value) in case.fields() {
        match key {
            "in" => answers.push(Vec::new()),
            "out" => {
                let packet = if value == "nothing" { Vec::new() } else { from_hex(value) };
                answers.last_mut().expect("something was asked").push(packet);
            }
            _ => {}
        }
    }
    answers
}

#[test]
fn it_answers_as_momentum_but_where_that_is_wrong() {
    let mut different = different();
    for case in open("ccid/talks").cases() {
        let ours = replay(case);
        let theirs = recorded(case);
        let Some(at) = different.iter().position(|(name, _)| *name == case.name()) else {
            assert_eq!(ours, theirs, "{}", case.name());
            continue;
        };
        let (name, expected) = different.remove(at);
        assert_ne!(ours, theirs, "{name}: nothing is different any more");
        let ours: Vec<String> = ours.iter().map(|packets| hex(&packets.concat())).collect();
        assert_eq!(ours, expected, "{name}");
    }
    assert!(different.is_empty(), "not recorded: {different:?}");
}

#[test]
fn it_describes_itself_as_momentum_does() {
    const VOLTAGE: usize = 5;
    let golden = open("ccid/describe");
    let [case] = golden.cases() else { panic!("there is one reader") };
    // Before it are the descriptors of the configuration and of the interface.
    let mut theirs = case.hex("configuration")[9 + 9..][..54].to_vec();
    assert_eq!(theirs[VOLTAGE], 0, "it means 5 V, which is 1, and says that it gives none");
    theirs[VOLTAGE] = 1;
    assert_eq!(theirs, Commands::Short.descriptor());

    assert_eq!(asked(0x02).map(Vec::from), Some(case.hex("clocks")));
}

fn from_hex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes().as_chunks::<2>().0;
    let byte = |pair: &[u8; 2]| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok();
    digits.iter().map(|pair| byte(pair).unwrap_or_else(|| panic!("{text} is not hex"))).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}
