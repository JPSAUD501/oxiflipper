// SPDX-License-Identifier: GPL-3.0-only

//! What is on a tag against what Momentum's app puts there.

use oxiflipper_golden::{Case, open};
use oxiflipper_kit::{Card, Language};
use oxiflipper_ndef::{Area, Meaning, wrapped};
use oxiflipper_nfc_maker::{
    message::{Encryption, ROOM, Security, What},
    tag::{Numbers, Tag},
};
use oxiflipper_stage::Slot;

fn ours(case: &Case) -> Vec<u8> {
    let given: Vec<String> = case.all("with").map(|text| text.trim_matches('"').to_owned()).collect();
    let texts: Vec<&str> = given.iter().map(String::as_str).collect();
    let number = |at: usize| given[at].parse::<u16>().expect("a number");
    let what = match (case.get("kind"), texts.as_slice()) {
        ("empty", []) => What::Nothing,
        ("bluetooth", [_]) => What::Bluetooth(std::array::from_fn(|at| {
            u8::from_str_radix(&given[0][2 * at..2 * at + 2], 16).expect("it is hex")
        })),
        ("https", [text]) => What::Web(text),
        ("url", [text]) => What::Link(text),
        ("mail", [text]) => What::Mail(text),
        ("phone", [text]) => What::Phone(text),
        ("text", [text]) => What::Text(Language::English, text),
        ("contact", [first, last, mail, phone, page]) => What::Contact { first, last, mail, phone, page },
        ("wifi", [network, key, ..]) => What::Wifi {
            network,
            key,
            security: Security::ALL.into_iter().find(|one| *one as u16 == number(2)).expect("we have it"),
            encryption: Encryption::ALL.into_iter().find(|one| *one as u16 == number(3)).expect("we have it"),
        },
        (kind, _) => panic!("{kind} is not known"),
    };
    let mut message = [0; ROOM];
    let length = what.write(&mut message).expect("there is room");
    message[..length].to_vec()
}

/// What is between the marks around it.
fn message(tag: &[u8]) -> &[u8] {
    let start = if tag[1] == 0xFF { 4 } else { 2 };
    &tag[start..tag.len() - 1]
}

/// The link or the contact in it, as a phone reads it.
fn said(message: &[u8]) -> String {
    let area = Area::type_4(&message, message.len());
    let all = area.messages().next().expect("a message");
    let record = all.records().next().expect("a record");
    match record.meaning() {
        Meaning::Link(link) => link.letters().collect(),
        Meaning::Contact(contact) => contact.text().letters().collect(),
        other => panic!("{other:?} is not one of them"),
    }
}

#[test]
fn a_tag_says_what_momentum_makes_it_say() {
    let golden = open("apps/nfc_maker");
    for case in golden.cases() {
        let (ours, tag) = (ours(case), case.hex("tag"));
        match case.get("kind") {
            // Ours has the shortest start that a link can have.
            "https" | "url" => assert_eq!(said(&ours), said(message(&tag)), "{}", case.name()),
            // Ours does not say which program made it.
            "contact" => {
                let theirs = said(message(&tag)).replace("PRODID:-//MomentumFW//VERSION//EN\r\n", "");
                assert_eq!(said(&ours), theirs, "{}", case.name());
            }
            _ => assert_eq!(wrapped(&ours).collect::<Vec<u8>>(), tag, "{}", case.name()),
        }
    }
}

/// The lines that are the same in both files when the tag is.
fn lines(file: &str) -> Vec<&str> {
    // How fast ours talks is on purpose what our emulated card does, and it says how large the file of the message is.
    let is_ours = |line: &&str| !["T0:", "TA(1):", "TB(1):", "Oxiflipper"].iter().any(|start| line.starts_with(start));
    file.lines().filter(is_ours).collect()
}

#[test]
fn a_tag_is_the_file_that_momentum_saves() {
    let (golden, messages) = (open("apps/nfc_maker_tags"), open("apps/nfc_maker"));
    for case in golden.cases() {
        let tag = Tag::ALL.into_iter().find(|tag| tag.name() == case.get("tag")).expect("we have it");
        let said = messages.cases().iter().find(|said| said.name() == case.get("message")).expect("it is there");
        let said = said.hex("tag");
        let mut memory = [0; ROOM];
        let length = message(&said).len();
        memory[..length].copy_from_slice(message(&said));

        let theirs = String::from_utf8(case.quoted("file")).expect("a file is text");
        // Theirs says that the counter of a SLIX2 has room for a message too.
        let theirs = match tag {
            Tag::Slix2 => theirs.replace("Data Content: E1 40 28", "Data Content: E1 40 27"),
            _ => theirs,
        };
        let number = theirs.lines().find_map(|line| line.strip_prefix("UID: ")).expect("it has a number");
        let number: Vec<u8> = number.split(' ').map(|byte| u8::from_str_radix(byte, 16).expect("it is hex")).collect();
        let mut numbers = Numbers::default();
        assert!(numbers.set(Some(tag), &number), "{}", case.name());

        let mut slot = Slot::new(Card::In(&[]));
        tag.save(&mut slot, "/ext/nfc/Tag.nfc", numbers, &mut memory, length).expect("the card has room");
        let ours = slot.text("/ext/nfc/Tag.nfc").expect("it is there");
        assert_eq!(lines(ours), lines(&theirs), "{}", case.name());
    }
}
