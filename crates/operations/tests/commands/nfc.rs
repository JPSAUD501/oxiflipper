// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;
use oxiflipper_nfc::blocks::{Answering, Application, Ats, Message, Work};
use oxiflipper_nfc::{Technology, a, b};
use oxiflipper_ultralight::{Card, Emulated, Model};

use crate::bench::Bench;

const PASSWORD: [u8; 4] = [1, 2, 3, 4];

/// An NTAG213 with some of its last pages behind a password, as the recording has it.
fn ntag(first_guarded: u8) -> Card {
    let mut card = Card::new();
    card.renew(Model::Ntag213, false, [1; 6]);
    card.set_uid(a::Uid::Seven([0x04, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66]));
    for (at, page) in [
        (3, [0xE1, 0x10, 0x12, 0]),
        (4, [3, 0, 0xFE, 0]),
        (41, [4, 0, 0, first_guarded]),
        // It counts who reads it.
        (42, [0x90, 5, 0, 0]),
        (43, PASSWORD),
    ] {
        card.set(at, page);
    }
    card.version = [0, 4, 4, 2, 1, 0, 0x0F, 3];
    card.signature = core::array::from_fn(|at| at as u8 * 7);
    card.counters = [None, None, Some(4)];
    card.tearing = [None, None, Some(0xBD)];
    card
}

fn hold(bench: &Bench, card: Card) {
    let card = Box::leak(Box::new(card));
    bench.room.device.near.put(Technology::A, a::Chip::new(card.identity, Emulated::new(card, 7)));
}

/// What is near the antenna when somebody types this.
pub fn is_near(bench: &Bench, line: &str) {
    if line.starts_with("mfu ") {
        hold(bench, ntag(41));
    }
}

/// It takes every command but one, which it does not answer.
struct Yes;

impl Application for Yes {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        answer.extend(&[0x90, 0]);
        if command == [1] { Work::Silence } else { Work::Done }
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

fn hold_blocks_a(bench: &Bench) {
    let identity = a::Identity { uid: a::Uid::Four([8, 1, 2, 3]), atqa: [0, 4], sak: 0x20 };
    let ats = Ats::new(&[0x05, 0x75, 0x77, 0x81, 0x02]).expect("it is whole");
    bench.room.device.near.put(Technology::A, a::Chip::new(identity, Answering::new(ats, Yes)));
}

fn hold_blocks_b(bench: &Bench) {
    let identity = b::Identity { uid: [1, 2, 3, 4], application: [0; 4], protocol: [0, 0x71, 0x71] };
    bench.room.device.near.put(Technology::B, b::Chip::new(identity, Answering::new(Ats::default(), Yes)));
}

/// It says a SLIX by its number, or not.
fn hold_v(bench: &Bench, is_slix: bool) {
    let card = Box::leak(Box::new(oxiflipper_iso15693::Card::<[u8; 512]>::new()));
    card.uid = [0xE0, if is_slix { 4 } else { 7 }, 1, 0x50, 0x12, 0x34, 0x56, 0x78];
    card.format(8, 4);
    for at in 0..8 {
        card.write(at, &[at as u8; 4]);
    }
    bench.room.device.near.put(Technology::V, oxiflipper_iso15693::Chip::<()>::new(card));
}

/// The inner command line, which is there with its greeting.
fn open() -> Bench {
    let mut bench = Bench::new();
    bench.ask("nfc");
    bench
}

const PROMPT: &str = "\r\n[\x1b[32mnfc\x1b[0m]>: ";

/// Types a line, and has the answer once the command is over.
#[track_caller]
fn ask(bench: &mut Bench, line: &str) -> String {
    bench.send(format!("{line}\r").as_bytes());
    for _ in 0..100 {
        bench.wait(100);
        if bench.has_said(PROMPT) {
            break;
        }
    }
    let seen = bench.says();
    let answer = seen.strip_prefix(&format!("{line}\r\n")).and_then(|seen| seen.strip_suffix(PROMPT));
    answer.unwrap_or_else(|| panic!("{seen:?}")).into()
}

#[test]
fn bytes_go_to_a_card_and_a_kept_field_is_for_the_next_ones() {
    let mut bench = open();
    hold(&bench, ntag(41));
    let page = "03 00 FE 00 ";
    let said = ask(&mut bench, "raw -p 14a -d 3004 -sc");
    assert!(said.starts_with("UID: 04 11 22 33 44 55 66  ATQA: 4400 SAK: 00\r\nTx: 30 04 26 EE \r\nRx: 03 00 FE 00 "));
    // The card hears no command in what has no check, and one that nobody chose hears nothing.
    let said = ask(&mut bench, "raw -p 14a -d 3004 -s");
    assert!(said.ends_with("Tx: 30 04 \r\nError: \"Timeout\"\r\n"), "{said}");
    assert_eq!(ask(&mut bench, "raw -p 14a -d 3004 -c"), "Tx: 30 04 26 EE \r\nError: \"Timeout\"\r\n");
    assert!(!bench.is_sending());

    ask(&mut bench, "raw -skc -p 14a -d 3004");
    assert!(bench.is_sending() && bench.is_marked());
    let said = ask(&mut bench, "raw -kc -p 14a -d 3004");
    assert!(said.starts_with("Tx: 30 04 26 EE \r\nRx: ") && said.contains(page), "{said}");
    assert!(ask(&mut bench, "raw -p 14b -d 0500 -s").ends_with("Error: \"No card\"\r\n"));
    assert!(!bench.is_sending());

    ask(&mut bench, "raw -skc -p 14a -d 3004");
    assert!(ask(&mut bench, "mfu rdbl -b 4").contains(page));
    assert!(!bench.is_sending());

    ask(&mut bench, "raw -skc -p 14a -d 3004");
    bench.press(Key::Back);
    bench.wait(100);
    assert!(!bench.is_sending() && !bench.is_marked());
}

#[test]
fn payloads_go_to_each_kind_of_card_that_takes_them() {
    let mut bench = open();
    let yes = |tx: &str| format!("\r\nTx: {tx} \r\nRx: 90 00 \r\n");
    hold_blocks_a(&bench);
    let said = ask(&mut bench, "apdu -d 00A4040000 00B0");
    assert_eq!(said, format!("Detected tag: Iso14443_4a\r\n{}{}", yes("00 A4 04 00 00"), yes("00 B0")));
    hold_blocks_b(&bench);
    let said = ask(&mut bench, "apdu -d 00A4040000 01");
    let silence = "\r\nTx: 01 \r\nError: \"Timeout\"\r\n";
    assert_eq!(said, format!("Detected tag: Iso14443_4b\r\n{}{silence}", yes("00 A4 04 00 00")));
    hold_v(&bench, false);
    let block = "\r\nTx: 02 20 03 \r\nRx: 00 03 03 03 03 \r\n";
    assert_eq!(ask(&mut bench, "apdu -d 022003"), format!("Detected tag: Iso15693_3\r\n{block}"));
    assert_eq!(ask(&mut bench, "apdu -p 15 -d 022003"), block);
    assert!(ask(&mut bench, "apdu -p 4a -d 00B0").ends_with("Error: \"No card\"\r\n"));
    bench.room.device.near.take_away();
    assert_eq!(ask(&mut bench, "apdu -d 00B0"), "\x1b[31mError: No card\r\n\x1b[0m");
    let long = format!("apdu -d {}", "00".repeat(256));
    assert!(ask(&mut bench, &long).contains("Too much for key 'd': 255 bytes in a payload"));
}

#[test]
fn a_page_is_read_and_written() {
    let mut bench = open();
    hold(&bench, ntag(41));
    let red = |text: &str| format!("\x1b[31mError: {text}\x1b[0m");
    assert_eq!(ask(&mut bench, "mfu rdbl -b 4"), "\r\nBlock: 4 Data: 03 00 FE 00 \r\n");
    let said = ask(&mut bench, "mfu wrbl -b 5 -d 01020304");
    assert_eq!(said, "\x1b[92m\r\nSuccess\r\n\x1b[0mBlock: 5 Data: 01 02 03 04 \r\n");
    assert_eq!(ask(&mut bench, "mfu rdbl -b 5"), "\r\nBlock: 5 Data: 01 02 03 04 \r\n");
    assert_eq!(ask(&mut bench, "mfu wrbl -b 42 -d 00000000"), red("Auth failed"));
    assert_eq!(ask(&mut bench, "mfu rdbl -b 99"), red("Protocol failure"));
    bench.room.device.near.take_away();
    for line in ["mfu rdbl -b 4", "mfu wrbl -b 4 -d 00000000", "mfu info"] {
        assert_eq!(ask(&mut bench, line), red("Card not present"));
    }
}

#[test]
fn a_card_gets_into_a_file_and_the_device_is_that_card() {
    type Holds = fn(&Bench);
    let mut bench = open();
    let ntag_there: Holds = |bench| hold(bench, ntag(255));
    let cards: [(Holds, &str, &str, &str, bool); 8] = [
        (ntag_there, "mfu", "Mifare Ultralight", "NTAG/Ultralight", true),
        (ntag_there, "14_3a", "Iso14443-3a", "ISO14443-3A", true),
        (hold_blocks_a, "14_4a", "Iso14443-4a", "ISO14443-4A", true),
        (hold_blocks_b, "14_3b", "Iso14443-3b", "ISO14443-3B", false),
        (hold_blocks_b, "14_4b", "Iso14443-4b", "ISO14443-4B", false),
        (|bench| hold_v(bench, false), "15", "Iso15693-3", "ISO15693-3", true),
        (|bench| hold_v(bench, true), "15", "Iso15693-3", "ISO15693-3", true),
        (|bench| hold_v(bench, true), "slix", "Slix", "SLIX", true),
    ];
    for (number, (hold, word, name, kind, can_be)) in cards.into_iter().enumerate() {
        hold(&bench);
        let path = format!("/ext/nfc/{number}.nfc");
        let said = ask(&mut bench, &format!("dump -p {word} -f {path}"));
        assert_eq!(said, format!("Dumping as \"{name}\"\r\nDump saved to '{path}'\r\n"));
        let file = bench.room.device.card.file(&format!("nfc/{number}.nfc")).expect("it was saved");
        assert!(String::from_utf8_lossy(&file).contains(&format!("Device type: {kind}\n")), "{word}");

        bench.send(format!("emulate -f {path}\r").as_bytes());
        bench.wait(500);
        assert_eq!(bench.room.device.near.is_acting(), can_be, "{word}");
        if can_be {
            assert!(bench.has_said("Emulating. Press Ctrl+C to abort"));
            bench.send(b"\x03");
        } else {
            assert!(bench.has_said(&format!("Error. Emulation for {name} is not supported")));
        }
        bench.wait(100);
        bench.says();
        assert!(!bench.is_sending());
    }
    let said = ask(&mut bench, "dump -p mfu -f /ext/nfc/0.nfc");
    assert_eq!(said, "\x1b[31mFile '/ext/nfc/0.nfc' already exists\r\n\x1b[0m");
    let said = ask(&mut bench, "dump -p mfu -f /ext/none/0.nfc");
    assert_eq!(said, "\x1b[31mPath '/ext/none' doesn't exist\r\n\x1b[0m");
    assert_eq!(ask(&mut bench, "emulate -f /ext/nfc/x.nfc"), "\x1b[31mWrong path '/ext/nfc/x.nfc'.\r\n\x1b[0m");
    assert_eq!(ask(&mut bench, "emulate -f /ext/keep.txt"), "\x1b[31mFailed to load '/ext/keep.txt'.\r\n\x1b[0m");
}

#[test]
fn a_dump_says_why_there_is_none() {
    let mut bench = open();
    let red = |text: &str| format!("\x1b[31mError: {text}\r\n\x1b[0m");
    assert_eq!(ask(&mut bench, "dump -t 500"), red("timeout"));
    let said = ask(&mut bench, "dump -p mfu -t 500");
    assert_eq!(said, format!("Dumping as \"Mifare Ultralight\"\r\n{}", red("card not present")));
    hold(&bench, ntag(4));
    let said = ask(&mut bench, "dump -p mfu -k 09090909");
    assert!(said.ends_with(&red("authentication failed")), "{said}");
    let said = ask(&mut bench, "dump -k 01020304 -f /ext/nfc/a.nfc");
    assert!(said.starts_with("Protocols detected: Mifare Ultralight\r\n") && said.contains("Dump saved"), "{said}");
    let file = bench.room.device.card.file("nfc/a.nfc").expect("it was saved");
    assert!(String::from_utf8_lossy(&file).contains("Page 4: 03 00 FE 00\n"));
    // It answers, and nothing there is a card of that kind.
    let said = ask(&mut bench, "dump -p des -t 4000");
    assert!(said.ends_with(&red("failed to read")), "{said}");
}

#[test]
fn a_command_that_waits_ends_with_ctrl_c() {
    let mut bench = open();
    bench.send(b"scanner -t\r");
    bench.wait(3_000);
    assert!(!bench.has_said(PROMPT));
    hold_v(&bench, true);
    bench.wait(1_000);
    let said = bench.says();
    assert!(said.ends_with(&format!("Protocol [1]: Iso15693-3 -> Slix\r\n{PROMPT}")), "{said}");
    bench.room.device.near.take_away();
    for line in ["scanner\r", "field\r", "dump -t 60000\r"] {
        bench.send(line.as_bytes());
        bench.wait(500);
        assert!(line != "field\r" || bench.is_sending());
        bench.send(b"\x03");
        bench.wait(100);
        assert!(bench.has_said(PROMPT) && !bench.is_sending());
        bench.says();
    }
}
