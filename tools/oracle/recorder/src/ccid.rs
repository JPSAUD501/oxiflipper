// SPDX-License-Identifier: GPL-3.0-only

//! A reader with a smart card in it, and a computer that asks it.

use oxiflipper_golden::Case;
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::Book;

const SET_PARAMETERS: u8 = 0x61;
const TURN_ON: u8 = 0x62;
const TURN_OFF: u8 = 0x63;
const GET_STATE: u8 = 0x65;
const ESCAPE: u8 = 0x6B;
const TRANSFER: u8 = 0x6F;

#[derive(Deserialize)]
struct Described {
    device: String,
    configuration: String,
    abort: Option<String>,
    clocks: Option<String>,
    data_rates: Option<String>,
}

#[derive(Deserialize)]
struct Seen {
    packets: Vec<(u32, String)>,
}

enum Step {
    Insert,
    Remove,
    /// One message of the computer, whether it is a good one or not.
    Say(Vec<u8>),
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let seen: Described = oracle.ask("ccid describe").expect("it has no troubles");
    let mut case = Case::new("the reader");
    case.add("device", seen.device);
    case.add("configuration", seen.configuration);
    for (request, answer) in [("abort", seen.abort), ("clocks", seen.clocks), ("data_rates", seen.data_rates)] {
        if let Some(answer) = answer {
            case.add(request, answer);
        }
    }
    book.write("ccid/describe", vec![case]);

    let cases = talks().into_iter().filter_map(|(name, steps)| talk(oracle, name, &steps)).collect();
    book.write("ccid/talks", cases);
}

fn talk(oracle: &mut Oracle, name: String, steps: &[Step]) -> Option<Case> {
    let mut question = "ccid talk".to_owned();
    // The first moment is when the computer finds the reader.
    for (at, step) in (1..).zip(steps) {
        match step {
            Step::Insert => question += &format!(" {at}:insert"),
            Step::Remove => question += &format!(" {at}:remove"),
            Step::Say(message) => {
                for packet in message.chunks(64) {
                    question += &format!(" {at}:{}", hex(packet));
                }
            }
        }
    }
    let seen: Seen = oracle.ask(&question).ok()?;
    let mut case = Case::new(name);
    for (at, step) in (1..).zip(steps) {
        match step {
            Step::Insert => case.add("card", "in"),
            Step::Remove => case.add("card", "out"),
            Step::Say(message) => case.add("in", hex(message)),
        }
        for (_, packet) in seen.packets.iter().filter(|(when, _)| *when == at) {
            case.add("out", if packet.is_empty() { "nothing" } else { packet });
        }
    }
    Some(case)
}

fn talks() -> Vec<(String, Vec<Step>)> {
    let turn_on = || message(TURN_ON, 0, 1, 0, &[]);
    let with_card = |then: Vec<Step>| [Step::Insert, turn_on()].into_iter().chain(then).collect::<Vec<_>>();
    let command = |bytes: &[u8]| with_card(vec![ask(bytes)]);
    let echo = |length: u8, wanted: u8| {
        let data: Vec<u8> = (0..length).collect();
        command(&[&[0x01, 0x04, 0, 0, length], &data[..], &[wanted]].concat())
    };

    let mut talks: Vec<(String, Vec<Step>)> = vec![
        (
            "nothing is in the slot".into(),
            vec![
                message(GET_STATE, 0, 0, 0, &[]),
                turn_on(),
                message(SET_PARAMETERS, 0, 2, 0, &[0x11, 0, 0, 10, 0]),
                ask(&[1, 1, 0, 0]),
                message(TURN_OFF, 0, 4, 0, &[]),
            ],
        ),
        (
            "a card goes in and is turned on".into(),
            with_card(vec![message(GET_STATE, 0, 2, 0, &[]), message(GET_STATE, 0, 0xFF, 0, &[])]),
        ),
        ("a card goes out".into(), with_card(vec![Step::Remove, message(GET_STATE, 0, 2, 0, &[]), ask(&[1, 1, 0, 0])])),
        (
            "a card is turned off".into(),
            with_card(vec![message(TURN_OFF, 0, 2, 0, &[]), message(GET_STATE, 0, 3, 0, &[]), ask(&[1, 1, 0, 0])]),
        ),
        ("the parameters of T=0".into(), with_card(vec![message(SET_PARAMETERS, 0, 2, 0, &[0x11, 0, 0, 10, 0])])),
        ("another slot".into(), {
            with_card(vec![
                message(GET_STATE, 1, 2, 0, &[]),
                message(TURN_ON, 1, 3, 0, &[]),
                message(TURN_OFF, 1, 4, 0, &[]),
                message(TRANSFER, 1, 5, 0, &[1, 1, 0, 0]),
            ])
        }),
        ("a message that nobody knows".into(), with_card(vec![message(ESCAPE, 0, 2, 0, &[1, 2])])),
        ("a message that nobody knows, and one more".into(), {
            with_card(vec![message(ESCAPE, 0, 2, 0, &[1, 2]), message(GET_STATE, 0, 3, 0, &[])])
        }),
        ("a command that was cut, and one more message".into(), {
            let mut cut = bytes_of(TRANSFER, 0, 9, 0, &[1, 4, 0, 0, 2, 0xCA, 0xFE, 2]);
            cut.truncate(15);
            with_card(vec![Step::Say(cut), message(GET_STATE, 0, 3, 0, &[])])
        }),
        ("an error after some data".into(), {
            with_card(vec![ask(&[1, 2, 0, 0, 2]), ask(&[1, 9, 0, 0]), ask(&[1, 1, 0, 0])])
        }),
    ];
    let commands: [(&str, &[u8]); 21] = [
        ("instruction 01", &[1, 1, 0, 0]),
        ("instruction 01 with parameters", &[1, 1, 3, 4]),
        ("instruction 02", &[1, 2, 0, 0, 2]),
        ("instruction 02 with room for more", &[1, 2, 0, 0, 255]),
        ("instruction 02 with room for 256", &[1, 2, 0, 0, 0]),
        ("instruction 02 with too little room", &[1, 2, 0, 0, 1]),
        ("instruction 02 with no room", &[1, 2, 0, 0]),
        ("instruction 02 with data", &[1, 2, 0, 0, 1, 7, 2]),
        ("instruction 02 with parameters", &[1, 2, 1, 0, 2]),
        ("instruction 03", &[1, 3, 0, 0, 2, 0xCA, 0xFE]),
        ("instruction 03 with too much", &[1, 3, 0, 0, 3, 0xCA, 0xFE, 0]),
        ("instruction 03 with parameters", &[1, 3, 0, 1, 2, 0xCA, 0xFE]),
        ("instruction 04 with too little room", &[1, 4, 0, 0, 2, 0xCA, 0xFE, 1]),
        ("instruction 04 with parameters", &[1, 4, 1, 1, 2, 0xCA, 0xFE, 2]),
        ("another instruction", &[1, 5, 0, 0]),
        ("another class", &[0, 1, 0, 0]),
        ("three bytes", &[1, 1, 0]),
        ("less data than it says", &[1, 3, 0, 0, 5, 1, 2]),
        ("more data than it says", &[1, 3, 0, 0, 1, 1, 2, 3]),
        ("data of no length", &[1, 3, 0, 0, 0, 2]),
        ("a long command", &[1, 3, 0, 0, 0, 0, 2, 0xCA, 0xFE]),
    ];
    talks.extend(commands.map(|(name, bytes)| (name.to_owned(), command(bytes))));
    // With 52 and 116 bytes the answer ends with its packet, and the client of the app sends 2, 15 and 240.
    for length in [2, 15, 51, 52, 53, 116, 240, 254, 255] {
        talks.push((format!("instruction 04 with {length} bytes"), echo(length, length)));
    }
    talks
}

fn ask(command: &[u8]) -> Step {
    message(TRANSFER, 0, 9, 0, command)
}

fn message(kind: u8, slot: u8, number: u8, own: u8, data: &[u8]) -> Step {
    Step::Say(bytes_of(kind, slot, number, own, data))
}

fn bytes_of(kind: u8, slot: u8, number: u8, own: u8, data: &[u8]) -> Vec<u8> {
    let length = u32::try_from(data.len()).expect("a message is short").to_le_bytes();
    [&[kind], &length[..], &[slot, number, own, 0, 0], data].concat()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}
