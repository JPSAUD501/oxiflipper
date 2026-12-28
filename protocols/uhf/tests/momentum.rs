// SPDX-License-Identifier: GPL-3.0-only

//! The same bytes on the line and the same tags in the file as in Momentum's app.

use oxiflipper_golden::{Case, open};
use oxiflipper_uhf::bridge::{Bridge, Said};
use oxiflipper_uhf::frame::{About, Answer, Command, Frames, Refusal};
use oxiflipper_uhf::saved::{Entry, New};
use oxiflipper_uhf::{Bank, Lock, Region, Target, Words};

fn number<T: std::str::FromStr>(word: &str) -> T {
    word.parse().unwrap_or_else(|_| panic!("{word} is no number"))
}

fn bank(word: &str) -> Bank {
    [Bank::Reserved, Bank::Epc, Bank::Tid, Bank::User][number::<usize>(word)]
}

fn command(ask: &str) -> Command {
    let words: Vec<&str> = ask.split(' ').collect();
    match words[..] {
        ["about", which] => Command::About(About::ALL[number::<usize>(which)]),
        ["poll"] => Command::Poll,
        ["select", code] => Command::Select(Words::of_digits(code).expect("it is a code")),
        ["read", password, of, address, count] => {
            Command::Read { password: number(password), bank: bank(of), address: number(address), count: number(count) }
        }
        ["write", password, of, address, words] => Command::Write {
            password: number(password),
            bank: bank(of),
            address: number(address),
            words: Words::of_digits(words).expect("they are words"),
        },
        ["lock", password, target, lock] => Command::Lock {
            password: number(password),
            target: match target {
                "kill" => Target::KillPassword,
                "access" => Target::AccessPassword,
                "epc" => Target::Epc,
                "tid" => Target::Tid,
                "user" => Target::User,
                _ => panic!("{target}"),
            },
            lock: match lock {
                "off" => Lock::Off,
                "off-forever" => Lock::OffForever,
                "on" => Lock::On,
                "on-forever" => Lock::OnForever,
                _ => panic!("{lock}"),
            },
        },
        ["kill", password] => Command::Kill { password: number(password) },
        ["speed", speed] => Command::Speed(number(speed)),
        ["power", power] => Command::SetPower(number(power)),
        ["region", region] => Command::SetRegion(match region {
            "1" => Region::China900,
            "2" => Region::Usa,
            "3" => Region::Europe,
            "4" => Region::China800,
            "6" => Region::Korea,
            _ => panic!("{region}"),
        }),
        _ => panic!("{ask}"),
    }
}

fn answer(bytes: &[u8]) -> Option<Answer> {
    let mut frames = Frames::new();
    let mut answers = bytes.iter().filter_map(|byte| frames.feed(*byte));
    let answer = answers.next();
    assert_eq!(answers.next(), None);
    answer
}

fn hex(digits: &str) -> Vec<u8> {
    let digits: Vec<u8> = digits.bytes().filter(|digit| *digit != b' ').collect();
    let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok();
    digits.chunks(2).map(|pair| byte(pair).expect("they are digits")).collect()
}

#[test]
fn each_command_and_its_answer_are_the_same() {
    let file = open("apps/uhf");
    let asked = file.cases().iter().filter(|case| case.find("ask").is_some());
    let mut count = 0;
    for case in asked {
        let mut ours: Option<(&str, _)> = None;
        let mut heard = None;
        for (key, value) in case.fields() {
            match (key, heard) {
                ("ask", _) => ours = Some((value, command(value).packet())),
                ("send", _) => {
                    // What it sends without being asked here is how it looks for the length of a bank.
                    if let Some((ask, ours)) = ours.take() {
                        // It leaves the first of the two bits as it is, which locks for good what is locked now.
                        let is_mended = ask.ends_with(" off-forever");
                        assert_eq!(ours.bytes() != hex(value), is_mended, "{ask}");
                        count += 1;
                    }
                }
                ("hear", _) => heard = answer(&hex(value)),
                // It takes the sum of the frame for one more letter.
                ("label", Some(Answer::About(_, label))) => {
                    assert!(value.trim_start_matches('"').starts_with(label.text()) && !label.text().is_empty());
                }
                ("status", Some(answer)) => {
                    assert_eq!(value == "ok", !matches!(answer, Answer::Refused(_)), "{}: {answer:?}", case.name());
                }
                ("control", Some(Answer::Seen { epc, .. })) => assert_eq!(epc.control().0, number(value)),
                ("crc", Some(Answer::Seen { epc, .. })) => assert_eq!(epc.crc(), number(value)),
                ("epc", Some(Answer::Seen { epc, .. })) => assert_eq!(epc.code().to_string(), value),
                ("words", Some(Answer::Read { words, .. })) => assert_eq!(words.to_string(), value),
                ("speed" | "too many" | "bank" | "found", _) => {}
                other => panic!("{}: {other:?} {value}", case.name()),
            }
        }
    }
    assert!(count > 70, "{count}");
}

/// The examples of "Common Control Commands" for the M100, as M5Stack has it for its UHF unit.
#[test]
fn the_examples_of_the_document() {
    const PASSWORD: u32 = 0xFFFF;
    let code = "30751FEB705C5904E3D50D70";
    let words = [0x12, 0x34, 0x56, 0x78];
    let commands = [
        (Command::About(About::Hardware), "BB 00 03 00 01 00 04 7E"),
        (Command::Poll, "BB 00 22 00 00 22 7E"),
        (Command::PollMany(10_000), "BB 00 27 00 03 22 27 10 83 7E"),
        (Command::Stop, "BB 00 28 00 00 28 7E"),
        (Command::Selected, "BB 00 0B 00 00 0B 7E"),
        (
            Command::Read { password: PASSWORD, bank: Bank::User, address: 0, count: 2 },
            "BB 00 39 00 09 00 00 FF FF 03 00 00 00 02 45 7E",
        ),
        (
            Command::Write {
                password: PASSWORD,
                bank: Bank::User,
                address: 0,
                words: Words::of(&words).expect("they fit"),
            },
            "BB 00 49 00 0D 00 00 FF FF 03 00 00 00 02 12 34 56 78 6D 7E",
        ),
        (
            Command::Lock { password: PASSWORD, target: Target::AccessPassword, lock: Lock::On },
            "BB 00 82 00 07 00 00 FF FF 02 00 80 09 7E",
        ),
        (Command::Kill { password: PASSWORD }, "BB 00 65 00 04 00 00 FF FF 67 7E"),
        (Command::Speed(19_200), "BB 00 11 00 02 00 C0 D3 7E"),
        (Command::Query, "BB 00 0D 00 00 0D 7E"),
        (Command::SetQuery(0x1020), "BB 00 0E 00 02 10 20 40 7E"),
        (Command::SetRegion(Region::China900), "BB 00 07 00 01 01 09 7E"),
        (Command::Region, "BB 00 08 00 00 08 7E"),
        (Command::Power, "BB 00 B7 00 00 B7 7E"),
        (Command::SetPower(2000), "BB 00 B6 00 02 07 D0 8F 7E"),
    ];
    for (command, theirs) in commands {
        assert_eq!(command.packet().bytes(), hex(theirs), "{command:?}");
    }

    let Some(Answer::Seen { epc, strength }) = answer(&hex(&format!("BB 02 22 00 11 C9 34 00 {code} 3A 76 EF 7E")))
    else {
        panic!("it is a tag");
    };
    assert_eq!((epc.code().to_string().as_str(), strength), (code, -55));

    let with_tag = |command: &str, rest: &str| format!("BB 01 {command} 0E 34 00 {code} {rest} 7E");
    let refusals = [
        ("BB 01 FF 00 01 15 16 7E".to_owned(), Refusal::NoTag),
        ("BB 01 FF 00 01 09 0A 7E".to_owned(), Refusal::Unanswered),
        (with_tag("FF 00 10 16", "75"), Refusal::Password),
        (with_tag("FF 00 10 A3", "02"), Refusal::Overrun),
    ];
    for (theirs, refusal) in refusals {
        assert_eq!(answer(&hex(&theirs)), Some(Answer::Refused(refusal)), "{theirs}");
    }
    let read = Words::of(&words).expect("they fit");
    let answers = [
        (with_tag("39 00 13", "12 34 56 78 B0"), Answer::Read { epc, words: read }),
        (with_tag("49 00 10", "00 A9"), Answer::Did(0x49)),
        (with_tag("82 00 10", "00 E2"), Answer::Did(0x82)),
        (with_tag("65 00 10", "00 C5"), Answer::Did(0x65)),
        ("BB 01 0C 00 01 00 0E 7E".to_owned(), Answer::Did(0x0C)),
        ("BB 01 08 00 01 01 0B 7E".to_owned(), Answer::Region(Region::China900)),
        ("BB 01 0D 00 02 10 20 40 7E".to_owned(), Answer::Query(0x1020)),
        ("BB 01 B7 00 02 07 D0 91 7E".to_owned(), Answer::Power(2000)),
    ];
    for (theirs, ours) in answers {
        assert_eq!(answer(&hex(&theirs)), Some(ours), "{theirs}");
    }
}

fn text(case: &Case, key: &str) -> String {
    String::from_utf8(case.quoted(key)).expect("it is text")
}

#[test]
fn a_raspberry_pi_gets_the_same_lines() {
    let file = open("apps/uhf");
    for case in file.cases().iter().filter(|case| case.name().starts_with("a Raspberry Pi")) {
        let mut bridge = Bridge::new();
        let mut sent = Vec::new();
        let mut first = Vec::new();
        let mut written = None;
        for line in case.all("hear") {
            for byte in oxiflipper_golden::unquote(line) {
                match bridge.feed(byte) {
                    Some(Said::Answer(text)) => sent.push(oxiflipper_golden::quote(text.as_bytes())),
                    Some(Said::Value(bank, 0, value)) => first.push((bank, value.to_owned())),
                    Some(Said::Count(_, count)) => assert_eq!(count, 2),
                    Some(Said::Written(_, is_done)) => written = Some(is_done),
                    Some(Said::Value(..) | Said::Finished) | None => {}
                }
            }
        }
        assert_eq!(sent, case.all("send").collect::<Vec<_>>());
        match written {
            Some(is_done) => assert_eq!(is_done, case.find("file").is_some(), "{}", case.name()),
            None => {
                let banks =
                    [(Bank::Tid, "tid"), (Bank::Epc, "epc"), (Bank::Reserved, "passwords"), (Bank::User, "user")];
                assert_eq!(first, banks.map(|(bank, key)| (bank, text(case, key))));
            }
        }
    }
}

#[test]
fn a_saved_tag_is_the_same_line() {
    let file = open("apps/uhf");
    let mut count = 0;
    for case in file.cases().iter().filter(|case| case.name().starts_with("saved")) {
        let line = text(case, "line");
        let entry = Entry::read(&line).expect("it is a tag");
        let ours = [entry.name, entry.epc, entry.tid, entry.passwords, entry.control, entry.crc, entry.user];
        let keys = ["name", "epc", "tid", "passwords", "control", "crc", "user"];
        // Theirs has no control in a short line, and loses the memory.
        let is_whole = case.find("control").is_some();
        for (ours, key) in ours.into_iter().zip(keys).take(if is_whole { 7 } else { 4 }) {
            assert_eq!(ours, text(case, key), "{key}");
        }
        if is_whole {
            assert_eq!(entry.to_string(), line);
        } else {
            assert_eq!(entry.user, text(case, "crc"));
        }
        count += 1;
    }
    assert_eq!(count, 3);

    // What was read from it is written as it was, but for the sum, which is made from the code.
    let line = "Gate:30751FEB705C5904E3D50D70:E2801160600002054E1B1234:0000000012345678:0011223344556677:3400:3A76";
    let entry = Entry::read(line).expect("it is a tag");
    let tag = entry.tag().expect("it has a code");
    assert_eq!(New { name: entry.name, tag: &tag }.to_string(), line);
}
