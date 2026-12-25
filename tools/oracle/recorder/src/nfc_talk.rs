// SPDX-License-Identifier: GPL-3.0-only

//! Momentum's readers and cards in conversation. What a reader is told, and what it makes of that.

use std::fmt::Write;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::{Answer, Heard, Oracle, answer_reader};
use serde::Deserialize;

use crate::nfc::{CAPTURES, Card, add_card};
use crate::nfc_cards::{self as cards, frame_a, native};
use crate::{Book, read};

const UID: &str = "04 11 22 33 44 55 80";
const UID_15693: &str = "E0 16 24 11 22 33 44 55";
const VICINITY: &str = "DSFID: 01\nAFI: 02\nIC Reference: 03\nLock DSFID: true\nLock AFI: false\nBlock Count: \
                        4\nBlock Size: 04\nData Content: 00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F\nSecurity \
                        Status: 01 00 01 00\n";
const ISO14443_4A: &str = "ATQA: 03 44\nSAK: 20\nT0: 75\nTA(1): 77\nTB(1): 81\nTC(1): 02\nT1...Tk: 80\n";

/// How the protocol sets the radio up. The app then has it for as long as it reads or plays the card.
#[derive(Deserialize)]
struct Radio {
    guard_us: u32,
    poll_fc: u32,
    poll_poll_us: u32,
    listen_fc: u32,
}

#[derive(Deserialize)]
struct Talk {
    talk: Vec<String>,
    ends: Option<String>,
    protocols: Option<Vec<String>>,
    card_after: Option<Card>,
    #[serde(flatten)]
    card: Card,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = radio(oracle);
    book.write("nfc/radio", cases);
    let cases = known_cards(oracle);
    book.write("nfc/readers", cases);
    let cases = classic(oracle);
    book.write("nfc/classic", cases);
    let cases = made_up_cards(oracle);
    book.write("nfc/made_up_cards", cases);
    let cases = bad_answers(oracle);
    book.write("nfc/bad_answers", cases);
    let cases = scans(oracle);
    book.write("nfc/scans", cases);
    let cases = emulations(oracle);
    book.write("nfc/emulations", cases);
}

fn radio(oracle: &mut Oracle) -> Vec<Case> {
    #[derive(Deserialize)]
    struct Answer {
        radio: Radio,
    }

    let mut cases = Vec::new();
    for protocol in ["ISO14443-3A", "ISO14443-3B", "ISO15693-3", "FeliCa", "ST25TB"] {
        let question = format!("nfc read \"{protocol}\" answers");
        let Ok(Answer { radio }) = oracle.ask(&question) else { continue };
        let mut case = Case::new(protocol);
        case.add("guard_us", radio.guard_us);
        case.add("reader_waits_fc", radio.poll_fc);
        case.add("between_questions_us", radio.poll_poll_us);
        let card = match protocol {
            "ISO14443-3A" => Some(file(protocol, "DE AD BE EF", "ATQA: 00 04\nSAK: 08\n")),
            "ISO15693-3" => Some(file(protocol, UID_15693, VICINITY)),
            "FeliCa" => Some(capture(oracle, "Felica")),
            _ => None,
        };
        if let Some(card) = card
            && let Ok(Answer { radio }) = oracle.ask(&format!("nfc emulate {}", quote(card.as_bytes())))
        {
            case.add("card_waits_fc", radio.listen_fc);
        }
        cases.push(case);
    }
    cases
}

/// Adds each line of a conversation, in its order. How long a reader waits is only written when it changes.
fn add_talk(case: &mut Case, talk: &Talk) {
    let mut waited = "";
    for line in &talk.talk {
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            ">" => {
                let (frame, wait) = rest.split_once(' ').unwrap_or((rest, ""));
                if wait != waited {
                    case.add("wait", wait);
                    waited = wait;
                }
                case.add("reader", frame);
            }
            "<" => case.add("card", rest),
            "*" => case.add("app", rest),
            _ => case.add("field", key),
        }
    }
}

fn add_answer(case: &mut Case, talk: &Talk) {
    add_talk(case, talk);
    if let Some(ends) = &talk.ends {
        case.add("ends", ends);
    }
    if let Some(protocols) = &talk.protocols {
        case.add("protocols", protocols.join(", "));
    }
    if talk.card.protocol.is_some() {
        add_card(case, &talk.card);
    }
    if let Some(card) = &talk.card_after {
        let start = card.saved.find("Device type: ").expect("every saved card says what it is");
        case.add("card_after", quote(&card.saved.as_bytes()[start..]));
    }
}

pub fn capture(oracle: &Oracle, name: &str) -> String {
    read(&oracle.momentum(CAPTURES).join(name).with_extension("nfc"))
}

pub fn file(kind: &str, uid: &str, rest: &str) -> String {
    format!("Filetype: Flipper NFC device\nVersion: 4\nDevice type: {kind}\nUID: {uid}\n{rest}")
}

/// The app reads a card that Momentum plays.
fn read_card(oracle: &mut Oracle, name: &str, reader: &str, card: &str) -> Option<Case> {
    let question = format!("nfc read {reader} card {}", quote(card.as_bytes()));
    let talk: Talk = oracle.ask(&question).ok()?;
    let mut case = Case::new(name);
    if let Some((_, options)) = reader.rsplit_once("\" ") {
        case.add("options", options);
    }
    case.add("card_file", quote(card.as_bytes()));
    add_answer(&mut case, &talk);
    Some(case)
}

fn known_cards(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut add = |oracle: &mut Oracle, name: &str, reader: &str, card: &str| {
        cases.extend(read_card(oracle, name, reader, card));
    };

    let ultralight = capture(oracle, "Ultralight_11");
    add(oracle, "Ultralight EV1", "NTAG/Ultralight", &ultralight);
    let locked = capture(oracle, "Ntag213_locked");
    add(oracle, "NTAG213 that wants a password", "NTAG/Ultralight", &locked);
    let c = capture(oracle, "Ultralight_C");
    add(oracle, "Ultralight C", "NTAG/Ultralight", &c);
    // Nobody could read the key of the captured card, so it has one of zeros. The dictionary has the maker's first.
    let dictionary = "\"NTAG/Ultralight\" dictionary 49454D4B41455242214E4143554F594600000000000000000000000000000000";
    add(oracle, "Ultralight C and a dictionary", dictionary, &c);

    add(oracle, "ISO15693-3", "ISO15693-3", &file("ISO15693-3", UID_15693, VICINITY));
    let slix = |private: bool| {
        file(
            "SLIX",
            "E0 04 02 00 11 22 33 44",
            &format!(
                "{VICINITY}Capabilities: Default\nPassword Privacy: 11 22 33 44\nPassword Destroy: 55 66 77 \
                 88\nPassword EAS: 99 AA BB CC\nPrivacy Mode: {private}\nLock EAS: true\n"
            ),
        )
    };
    add(oracle, "SLIX", "SLIX", &slix(false));
    // The file has the bytes of a password the other way round.
    add(oracle, "SLIX that hides, with its password", "\"SLIX\" password 44332211", &slix(true));

    add(oracle, "ISO14443-4A", "ISO14443-4A", &file("ISO14443-4A", UID, ISO14443_4A));
    add(oracle, "ISO14443-3A", "ISO14443-3A", &file("ISO14443-3A", "DE AD BE EF", "ATQA: 00 04\nSAK: 08\n"));
    let ndef = |data: &str| {
        let size = data.split(' ').count();
        file("Type 4 Tag", UID, &format!("{ISO14443_4A}NDEF Data Size: {size}\nNDEF Data: {data}\n"))
    };
    let link = ndef("D1 01 0B 55 04 61 2E 65 78 61 6D 70 6C 65");
    add(oracle, "Type 4 Tag", "\"Type 4 Tag\"", &link);
    let other = ndef("D1 01 05 54 02 65 6E 68 69");
    let write = format!("\"Type 4 Tag\" write {}", quote(other.as_bytes()));
    add(oracle, "Type 4 Tag that is written", &write, &link);
    cases
}

/// A MIFARE Classic Mini. Sector 2 has a key A of its own, and sector 1 a block that holds a value.
fn mini(first: u8, key: &str) -> String {
    let mut blocks = String::from("Block 0: DE AD BE EF 22 09 04 00 01 02 03 04 05 06 07 08\n");
    for block in 1..20 {
        let _ = match block {
            1 => writeln!(blocks, "Block 1: {first:02X} {}", ["01"; 15].join(" ")),
            5 => writeln!(blocks, "Block 5: 64 00 00 00 9B FF FF FF 64 00 00 00 05 FA 05 FA"),
            11 => writeln!(blocks, "Block 11: {key} FF 07 80 69 B0 B1 B2 B3 B4 B5"),
            _ if block % 4 == 3 => {
                writeln!(blocks, "Block {block}: A0 A1 A2 A3 A4 A5 FF 07 80 69 B0 B1 B2 B3 B4 B5")
            }
            _ => writeln!(blocks, "Block {block}: {}", vec![format!("{block:02X}"); 16].join(" ")),
        };
    }
    let start = "ATQA: 00 04\nSAK: 09\nMifare Classic type: MINI\nData format version: 2\n";
    file("Mifare Classic", "DE AD BE EF", &format!("{start}{blocks}"))
}

fn classic(oracle: &mut Oracle) -> Vec<Case> {
    const KEYS: &str = "FFFFFFFFFFFFA0A1A2A3A4A5B0B1B2B3B4B5";
    let card = mini(1, "A0 A1 A2 A3 A4 A5");
    let known = format!("\"Mifare Classic\" known {}", quote(card.as_bytes()));
    let write = format!("\"Mifare Classic\" write {}", quote(mini(0x77, "A0 A1 A2 A3 A4 A5").as_bytes()));
    let dictionary = format!("\"Mifare Classic\" dictionary {KEYS}");
    let odd = mini(1, "11 22 33 44 55 66");
    [
        ("its keys are known", known.as_str(), &card),
        ("a dictionary that lacks a key", &dictionary, &odd),
        ("write one block", &write, &card),
    ]
    .into_iter()
    .filter_map(|(name, reader, card)| read_card(oracle, name, reader, card))
    .collect()
}

/// Reads a card that is not Momentum's.
fn read_ours(oracle: &mut Oracle, name: &str, reader: &str, card: impl FnMut(Heard<'_>) -> Answer) -> Option<Case> {
    let question = answer_reader(oracle, reader, card).ok()?;
    let talk: Talk = oracle.ask(&question).ok()?;
    let mut case = Case::new(name);
    add_answer(&mut case, &talk);
    Some(case)
}

fn made_up_cards(oracle: &mut Oracle) -> Vec<Case> {
    use cards::Card;
    let a =
        |mut card: Card| Box::new(move |heard: Heard<'_>| card.hears(&heard)) as Box<dyn FnMut(Heard<'_>) -> Answer>;
    [
        ("ISO14443-3B", a(Card::b())),
        ("ISO14443-4B", a(Card::b())),
        ("ST25TB", Box::new(|heard: Heard<'_>| cards::st25tb(&heard))),
        ("Mifare DESFire", a(Card::a(native(cards::DESFIRE, cards::DESFIRE_APPLICATION)))),
        ("Mifare Plus", a(Card::a(native(cards::PLUS, &[])))),
        ("NTAG4xx", a(Card::a(native(cards::NTAG_424, &[])))),
        ("EMV", a(Card::a(cards::bank))),
        ("FeliCa", Box::new(|heard: Heard<'_>| cards::felica(&heard))),
    ]
    .into_iter()
    .filter_map(|(protocol, card)| read_ours(oracle, protocol, &format!("nfc read \"{protocol}\""), card))
    .collect()
}

fn bad_answers(oracle: &mut Oracle) -> Vec<Case> {
    const HERE: &str = "0400 DEADBEEF22 08B6DD";
    let halted = frame_a(vec![0x20]);
    let cases = [
        ("nobody answers", "ISO14443-3A", "silence silence silence silence".to_owned()),
        ("the check byte of the UID is wrong", "ISO14443-3A", "0400 DEADBEEF23".into()),
        ("the SAK has a wrong CRC", "ISO14443-3A", "0400 DEADBEEF22 08B6DE".into()),
        ("the card leaves before its SAK", "ISO14443-3A", "0400 DEADBEEF22 silence".into()),
        ("the ATS does not come", "ISO14443-4A", format!("0400 DEADBEEF22 {halted} silence")),
        ("the ATS has a wrong CRC", "ISO14443-4A", format!("0400 DEADBEEF22 {halted} 02780000")),
        ("a MIFARE Classic says no", "Mifare Classic", format!("{HERE} 04/4")),
        ("nobody answers REQB", "ISO14443-3B", "silence".into()),
        ("nobody answers the inventory", "ISO15693-3", "silence".into()),
        ("only the start of a frame answers the inventory", "ISO15693-3", "incomplete".into()),
        ("what answers the inventory is no frame", "ISO15693-3", "bad-format".into()),
        ("the inventory has a wrong CRC", "ISO15693-3", "0000554433221124 16E00000".replace(' ', "")),
        ("nobody answers the polling", "FeliCa", "silence".into()),
    ];
    let mut recorded = Vec::new();
    for (name, protocol, answers) in cases {
        let Ok(talk) = oracle.ask::<Talk>(&format!("nfc read \"{protocol}\" answers {answers}")) else { continue };
        let mut case = Case::new(name);
        case.add("protocol", protocol);
        add_answer(&mut case, &talk);
        recorded.push(case);
    }
    recorded
}

/// The app does not know what card it is, so it tries each protocol.
fn scans(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for name in ["Ntag213_locked", "Slix_cap_default", "Felica"] {
        let card = capture(oracle, name);
        let Ok(talk) = oracle.ask::<Talk>(&format!("nfc scan card {}", quote(card.as_bytes()))) else { continue };
        let mut case = Case::new(name);
        add_answer(&mut case, &talk);
        cases.push(case);
    }
    let mut desfire = cards::Card::a(native(cards::DESFIRE, cards::DESFIRE_APPLICATION));
    cases.extend(read_ours(oracle, "DESFire", "nfc scan", move |heard| desfire.hears(&heard)));
    let mut bank = cards::Card::a(cards::bank);
    cases.extend(read_ours(oracle, "EMV", "nfc scan", move |heard| bank.hears(&heard)));
    cases
}

fn emulations(oracle: &mut Oracle) -> Vec<Case> {
    let ntag = capture(oracle, "Ntag213_locked");
    let four = file("ISO14443-4A", UID, ISO14443_4A);
    let iso15693 = file("ISO15693-3", UID_15693, VICINITY);
    let felica = capture(oracle, "Felica");
    // A frame that starts with `=` goes as it is, and the others get their CRC.
    let cases: [(&str, &str, &str, &[&str]); 9] = [
        (
            "NTAG213 answers a phone",
            &ntag,
            "iso14443a",
            &[
                "60", "30 00", "3A 00 03", "3C 00", "39 02", "again", "30 2D", "again", "3A 03 00", "again", "1A 00",
                "again", "77",
            ],
        ),
        (
            "NTAG213 is written with its password",
            &ntag,
            "iso14443a",
            &["1B 95 3F 52 FF", "A2 04 03 04 D1 01", "30 04", "A2 02 FF FF FF FF", "30 00"],
        ),
        (
            "NTAG213 without its password",
            &ntag,
            "iso14443a",
            &["30 04", "again", "A2 04 03 04 D1 01", "again", "1B 12 34 56 78"],
        ),
        ("NTAG213 is sent to sleep", &ntag, "iso14443a", &["50 00", "=26/7", "=52/7", "=9320", "off", "=26/7"]),
        ("ISO14443-4A", &four, "iso14443a", &["E0 80", "D0 11 00", "02 00 A4 04 00", "B2", "C2", "=26/7"]),
        (
            "ISO15693-3 answers a phone",
            &iso15693,
            "iso13239",
            &[
                "26 01 00",
                "02 2B",
                "02 20 00",
                "42 20 00",
                "02 23 00 03",
                "02 23 02 05",
                "02 20 04",
                "02 2C 00 03",
                "22 20 554433221124 16E0 01",
                "22 20 554433221124 16E1 01",
                "02 A5",
            ],
        ),
        (
            "ISO15693-3 is written",
            &iso15693,
            "iso13239",
            &[
                "02 21 01 AABBCCDD",
                "02 20 01",
                "02 21 00 AABBCCDD",
                "02 27 55",
                "02 29 66",
                "02 22 01",
                "02 21 01 11223344",
            ],
        ),
        (
            "ISO15693-3 is quiet",
            &iso15693,
            "iso13239",
            &["22 02 554433221124 16E0", "26 01 00", "02 20 00", "off", "26 01 00"],
        ),
        (
            "FeliCa Lite",
            &felica,
            "felica",
            &["06 00 FFFF 00 00", "06 00 88B4 01 00", "06 00 1234 00 00", "0C 04 0000000000000000"],
        ),
    ];
    let mut recorded = Vec::new();
    for (name, card, crc, frames) in cases {
        let mut question = format!("nfc emulate {}", quote(card.as_bytes()));
        if crc == "iso14443a" {
            question += &choose(card);
        }
        for frame in frames {
            question += " ";
            question += &match *frame {
                // A card that says no waits to be found again.
                "again" => choose(card),
                "off" => "off".into(),
                frame => frame.strip_prefix('=').map_or_else(|| with_crc(oracle, crc, frame), str::to_owned),
            };
        }
        let Ok(talk) = oracle.ask::<Talk>(&question) else { continue };
        let mut case = Case::new(name);
        case.add("card_file", quote(card.as_bytes()));
        add_answer(&mut case, &talk);
        recorded.push(case);
    }
    recorded
}

/// How a reader finds a card of type A with a UID of 7 bytes, and chooses it.
fn choose(card: &str) -> String {
    let uid = card.lines().find_map(|line| line.strip_prefix("UID: ")).expect("a card has a UID");
    let uid: Vec<u8> = uid.split(' ').map(|byte| u8::from_str_radix(byte, 16).expect("it is hex")).collect();
    let first = [0x88, uid[0], uid[1], uid[2]];
    let second = [uid[3], uid[4], uid[5], uid[6]];
    let part = |level: u8, part: [u8; 4]| {
        let check = part.iter().fold(0, |check, byte| check ^ byte);
        format!(" {level:02X}20 {}", frame_a([&[level, 0x70], part.as_slice(), &[check]].concat()))
    };
    format!(" 26/7{}{}", part(0x93, first), part(0x95, second))
}

fn with_crc(oracle: &mut Oracle, kind: &str, frame: &str) -> String {
    #[derive(Deserialize)]
    struct Crc {
        crc: String,
    }

    let frame = frame.replace(' ', "");
    let Crc { crc } = oracle.ask(&format!("nfc crc {kind} {frame}")).expect("Momentum can count");
    frame + &crc
}
