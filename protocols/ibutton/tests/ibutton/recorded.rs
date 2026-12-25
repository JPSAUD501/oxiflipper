// SPDX-License-Identifier: GPL-3.0-only

//! Against what Momentum answers, which `tools/oracle` recorded.

use oxiflipper_golden::{Case, open};
use oxiflipper_ibutton::{Blank, Cyfral, Dallas, Encoder, Key, LARGEST, Metakom, Protocol, Rom};
use oxiflipper_signal::Pulse;

use crate::shared::{Reader, hear, hex, play, read, save, signed, unhex, unsigned};

fn protocol(name: &str) -> Protocol {
    Protocol::ALL.into_iter().find(|protocol| protocol.name() == name).expect("we know what Momentum knows")
}

fn rom(digits: &str) -> Rom {
    Rom(unhex(digits).try_into().expect("a number has eight bytes"))
}

#[test]
fn files_are_read_and_saved_as_momentum_does() {
    for case in open("ibutton/files").cases() {
        let name = case.name();
        let text = String::from_utf8(case.quoted("file")).expect("it is ASCII");
        let mut memory = [0; LARGEST];
        let read = read(&text, &mut memory);
        if case.find("opens") == Some("false") {
            assert!(read.is_err(), "{name}");
            continue;
        }
        let key = read.unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let (sort, is) = (key.protocol(), |field| case.get(field) == "true");
        assert_eq!((sort.name(), sort.manufacturer()), (case.get("protocol"), case.get("manufacturer")), "{name}");
        // Momentum calls every Metakom valid, and never hears one with a wrong parity.
        if sort != Protocol::Metakom {
            assert_eq!(key.is_right(), is("valid"), "{name}");
        }
        assert_eq!(sort.memory().is_some(), is("has_memory"), "{name}");
        let by_hand = Key::by_hand(sort, key.bytes()).expect("it has as many bytes");
        assert_eq!(by_hand.bytes(), case.hex("after_an_edit"), "{name}");
        let saved = match case.get("saved") {
            "the same" => text,
            _ => String::from_utf8(case.quoted("saved")).expect("it is ASCII"),
        };
        assert_eq!(save(key, &memory), saved, "{name}");
    }
}

#[test]
fn numbers_are_the_keys_that_momentum_reads() {
    for case in open("ibutton/keys").cases().iter().filter(|case| case.get("found") == "true") {
        let key = Dallas::of(rom(case.get("rom")));
        assert_eq!(Protocol::Dallas(key.model).name(), case.get("protocol"), "{}", case.name());
        assert_eq!(key.rom.is_right(), case.get("valid") == "true", "{}", case.name());
    }
}

/// The name of a case is such as "the id of a DS1990 to a rw1990.1".
#[test]
fn a_number_goes_to_the_blanks_that_momentum_writes() {
    for case in open("ibutton/blanks").cases() {
        let Some((of, to)) = case.name().strip_prefix("the id of a ").and_then(|rest| rest.split_once(" to a ")) else {
            continue;
        };
        let Protocol::Dallas(model) = protocol(of) else { panic!("only keys of Dallas have blanks") };
        let blank = match to {
            "rw1990.1" => Some(Blank::Rw1990_1),
            "rw1990.2" => Some(Blank::Rw1990_2),
            "tm01" => Some(Blank::Tm01x),
            "tm2004" => Some(Blank::Tm2004),
            _ => None,
        };
        let is_tried = blank.is_some_and(|blank| model.blanks().contains(&blank));
        assert_eq!(is_tried, case.get("written") == "true", "{}", case.name());
    }
}

#[test]
fn a_reader_hears_what_it_hears_from_momentum() {
    for case in open("ibutton/emulations").cases() {
        let Protocol::Dallas(model) = protocol(case.get("key")) else { panic!("the others are not asked") };
        let family = model.family().expect("each of them has one");
        let key = Dallas { model, rom: crate::rom(family, [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC]) };
        // The same bytes as the recorder has.
        let size = model.memory().map_or(0, |(_, size)| size);
        let mut memory: Vec<u8> = (0..size).map(|at| ((at * 7 + at / 32) % 251) as u8).collect();
        let heard = Reader::new(key, &mut memory).talk(case.get("reader_does"));
        let momentum: Vec<&str> = case.all("reader_hears").collect();
        match case.name() {
            // Momentum does not know the command, which a reader needs when there is more than one key.
            "a DS1992 that is called by its number" => assert_eq!(heard, ["somebody", "00070E15"]),
            // Momentum goes on, so that a reader takes one key for another. Ours is quiet from the wrong bit on, which
            // is bit 48: 0xBD where this key has 0xBC.
            "another key is searched for" => {
                assert_eq!(heard, ["somebody", "01123456789AFEFF FEEDCBA98765FFFF"]);
            }
            // Momentum does not take what a reader writes.
            "a DS1992 that is written" => assert_eq!(heard, ["somebody", "somebody", "000001AABB"]),
            name => assert_eq!(heard, momentum, "{name}"),
        }
    }
}

/// The name of a case starts with the key, such as "Cyfral 1234".
fn sender(case: &Case) -> (Key, Encoder) {
    let name = case.name().split(',').next().unwrap_or_default();
    let (protocol, number) = name.split_once(' ').expect("it has a number");
    match (protocol, &unhex(number)[..]) {
        ("Cyfral", &[a, b]) => (Key::Cyfral(Cyfral([a, b])), Cyfral([a, b]).encoder()),
        ("Metakom", &[a, b, c, d]) => (Key::Metakom(Metakom([a, b, c, d])), Metakom([a, b, c, d]).encoder()),
        _ => panic!("there is no such key: {name}"),
    }
}

#[test]
fn a_key_that_sends_by_itself_sends_what_momentum_does() {
    for case in open("ibutton/signals").cases().iter().filter(|case| case.find("sent").is_some()) {
        let sent = case.pulses("sent");
        let ours: Vec<i32> = play(sender(case).1, 2).into_iter().take(sent.len()).map(signed).collect();
        assert_eq!(ours, sent, "{}", case.name());
    }
}

/// The signals are those that the recorder made, out of five rounds.
#[test]
fn a_key_is_heard_where_momentum_hears_it() {
    for case in open("ibutton/signals").cases() {
        let Some((_, how)) = case.name().split_once(", ") else { continue };
        let (key, encoder) = sender(case);
        let (sent, round) = (play(encoder, 5), play(encoder, 1).len());
        let at = |percent: i32| sent.iter().map(move |pulse| unsigned(signed(*pulse) * percent / 100));
        let signal: Vec<Pulse> = match how {
            "as it is sent" => at(100).collect(),
            "from the middle" => at(100).skip(round / 2 + 1).collect(),
            "10% slower" => at(110).collect(),
            "10% faster" => at(90).collect(),
            "40% slower" => at(140).collect(),
            "40% faster" => at(60).collect(),
            "one pulse is cut short" => {
                let mut signal: Vec<Pulse> = at(100).collect();
                signal[round / 2] = Pulse::new(signal[round / 2].level(), signal[round / 2].length() / 4);
                signal
            }
            "upside down" => at(-100).collect(),
            _ => panic!("nobody told us how to make it: {how}"),
        };
        let heard = hear(signal).first().map(|key| format!("{} {}", key.protocol().name(), hex(key.bytes())));
        let heard = heard.as_deref().unwrap_or("nothing");
        if (key.protocol(), how) == (Protocol::Cyfral, "from the middle") {
            // Momentum misses it, because it waits for a gap that a Cyfral does not make.
            assert_eq!(heard, "Cyfral 1234");
        } else {
            assert_eq!(heard, case.get("heard"), "{}", case.name());
        }
    }
}
