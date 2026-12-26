// SPDX-License-Identifier: GPL-3.0-only

//! Each number that Momentum shows of a card is one that we show too, under a name of ours.

use std::collections::HashMap;

use oxiflipper_golden::open;
use oxiflipper_rfid::{Card, Facts, FdxB, Protocol};
use oxiflipper_rfid_words::*;

const ENGLISH: Style = Style { words: |words| words.english, is_metric: true };
const PORTUGUESE: Style = Style { words: |words| words.portuguese, is_metric: true };

/// The card of a name such as `Radio_Key 02652DAB16E0`. What comes after the data is about the case.
fn card(name: &str) -> Card {
    let mut words = name.split(' ');
    let mut word = || words.next().expect("it has a protocol and data");
    let protocol = Protocol::named(&word().replace('_', " ")).expect("it is one of ours");
    let digits = word();
    let byte = |at| u8::from_str_radix(&digits[at..at + 2], 16).expect("it is hex");
    let data: Vec<u8> = (0..digits.len()).step_by(2).map(byte).collect();
    Card::new(protocol, &data).expect("it is as long as the protocol wants")
}

/// What we call the thing that Momentum has before a colon. None is what it says in another way, and why.
fn ours(protocol: Protocol, label: &str) -> Option<Words> {
    Some(match (protocol, label) {
        // It calls the mark of these two what is something else in the others.
        (Protocol::Idteck, "FC") | (_, "Blk[1]") => MARK,
        (Protocol::Keri, "ID") => INTERNAL,
        (Protocol::GProx2, "CRC") => CHECKSUM,
        (_, "FC" | "code") => FACILITY,
        (_, "Card" | "number" | "ID" | "CIN" | "Blk[2]") => NUMBER,
        (_, "10") => PRINTED,
        (_, "8") => PRINTED_SHORT,
        (_, "CL") => WAVES,
        (_, "V") => VERSION,
        (_, "Format" | "LEN") => BITS,
        (_, "Code") => COUNTRY,
        (_, "Animal") => ANIMAL,
        (_, "Region") => REGION,
        (_, "Level") => ISSUE,
        (_, "Mode") => MODE,
        (_, "Type") => KIND,
        (_, "XOR") => KEY,
        (_, "P") => PROFILE,
        (_, "Year") => YEAR,
        (_, "Parity") => PARITY,
        (_, "Checksum") => CHECKSUM,
        // The end of an Electra card goes on to the end of a block there, the bits of HID are wrong, those of an animal
        // are five numbers in one, no recorded card has a temperature, and the name of a country comes from a file.
        (_, "Epilogue" | "Data" | "Bits" | "Temperature" | "Country") => return None,
        // The two sums of a Paradox. We say whether they are the same.
        (Protocol::Paradox, "CRC") => return None,
        _ => panic!("what is {label} in {}?", protocol.name()),
    })
}

#[test]
fn what_momentum_shows_is_there() {
    for case in open("lfrfid/cards").cases() {
        let (name, card) = (case.name(), card(case.name()));
        let protocol = card.protocol();
        let facts: HashMap<&str, String> =
            facts(&card).map(|fact| (fact.words.english, fact.value.show(ENGLISH).to_string())).collect();
        assert!(!brief(&card, PORTUGUESE).to_string().is_empty(), "{name}");

        let text = String::from_utf8(case.quoted("details")).expect("it is ASCII");
        if text.contains("Unknown") && matches!(protocol, Protocol::Pyramid | Protocol::HidExtended) {
            // It only says that it does not know them. Every Pyramid that is sent has 26 bits, whatever the file says.
            continue;
        }
        let text = text.replace("CL:", "CL: ");
        let words: Vec<&str> = text.split([' ', '\n', ';']).filter(|word| !word.is_empty()).collect();
        for pair in words.windows(2) {
            let &[label, theirs] = pair else { unreachable!("a window of two") };
            let Some(words) = label.strip_suffix(':').and_then(|label| ours(protocol, label)) else { continue };
            let said = facts.get(words.english).unwrap_or_else(|| panic!("{name} has no {}", words.english));
            let same = |ours: &str, theirs: &str| {
                let short = |text: &str| text.trim_start_matches('0').to_uppercase();
                assert_eq!(short(ours), short(theirs), "{} of {name}", words.english);
            };
            match (protocol, theirs) {
                (Protocol::FdxB, theirs) if theirs.contains('-') => {
                    same(&format!("{}{said}", facts["Country"]), &theirs.replace('-', ""));
                }
                // It shows the number in base 16, which is not what is on the key.
                (Protocol::Jablotron, theirs) => same(&format!("{:X}", said.parse::<u64>().expect("digits")), theirs),
                (_, "+") => assert_eq!(said, "Right", "{name}"),
                (_, "-") => assert_eq!(said, "Wrong", "{name}"),
                (_, theirs) => same(said, theirs),
            }
        }
        if protocol == Protocol::Paradox {
            assert_eq!(facts["Checksum"] == "Wrong", text.contains("Mismatch"), "{name}");
        }
    }
}

/// 94 °F, as a chip in an animal sends it: steps of 0.2 degrees from 74 on, and a parity.
#[test]
fn a_temperature_is_as_the_person_writes_it() {
    let chip = FdxB {
        country: 76,
        national: 1,
        is_animal: true,
        has_data: true,
        is_advanced: false,
        reserved: 0,
        user: 0,
        replacement: 0,
        extra: 100,
    };
    let card = Card::of(&Facts::FdxB(chip)).expect("it fits");
    let shown = |style| {
        let fact = facts(&card).find(|fact| fact.words == TEMPERATURE).expect("the chip measured it");
        fact.value.show(style).to_string()
    };
    assert_eq!(shown(PORTUGUESE), "34,4 °C");
    assert_eq!(shown(Style { is_metric: false, ..ENGLISH }), "94.0 °F");
}
