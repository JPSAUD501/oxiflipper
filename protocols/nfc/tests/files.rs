// SPDX-License-Identifier: GPL-3.0-only

//! `.nfc` files against what Momentum makes of them.

use oxiflipper_files::{Error, Fault, parts};
use oxiflipper_golden::open;
use oxiflipper_nfc::file::{Head, HeadReader, Load, Stored, load, save};
use oxiflipper_nfc::{Protocol, a, b, blocks};

const START: &str = "Filetype: Flipper NFC device\nVersion: 4\n";

fn text(card: &impl Stored) -> String {
    let mut writer = save(card);
    let mut text = Vec::new();
    // A buffer smaller than most lines, as on a device that has little room.
    let mut piece = [0; 7];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn head(file: &[u8]) -> Result<Head, Error> {
    let mut reader = HeadReader::new();
    let mut head = None;
    parts(file, |part| {
        if head.is_none() {
            head = reader.read(&part)?;
        }
        Ok(())
    })?;
    head.ok_or(reader.missing())
}

/// Opens a file as its own family does, and saves it again.
fn save_again(file: &[u8]) -> Option<Result<String, Error>> {
    fn open<L: Load + Default, S: Stored>(
        file: &[u8],
        protocol: Protocol,
        card: impl Fn(&L) -> Option<S>,
    ) -> Result<String, Error> {
        let mut loading = L::default();
        load(file, protocol, &mut loading)?;
        Ok(text(&card(&loading).expect("a file that was opened has everything")))
    }

    let protocol = match head(file) {
        Ok(head) => head.protocol,
        Err(error) => return Some(Err(error)),
    };
    Some(match protocol {
        Protocol::Iso14443_3a => open(file, protocol, a::Loading::identity),
        Protocol::Iso14443_3b => open(file, protocol, b::Loading::identity),
        Protocol::Iso14443_4a => open(file, protocol, blocks::Loading::card),
        Protocol::Iso14443_4b => open(file, protocol, |card: &b::Loading| card.identity().map(blocks::CardB)),
        _ => return None,
    })
}

/// What Momentum saves, without the comment that both always write.
fn without_types(file: &str) -> String {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).flat_map(|line| [line, "\n"]).collect()
}

const RECORDED: [&str; 2] = ["nfc/files", "nfc/captures"];

#[test]
fn the_head_says_what_momentum_reads() {
    for case in RECORDED.map(open).iter().flat_map(|golden| golden.cases()) {
        let name = case.name();
        let file = case.quoted("file");
        if name == "a version that is not there yet" {
            // It cannot know what a later version changed, and it opens the file all the same.
            assert!(matches!(head(&file), Err(Error { line: 2, fault: Fault::OtherVersion(5) })));
        } else if case.get("protocol") != "none" {
            let head = head(&file).unwrap_or_else(|error| panic!("{name}: {error:?}"));
            assert_eq!(head.protocol.name(), case.get("protocol"), "{name}");
            assert_eq!(head.uid[..], case.hex("uid"), "{name}");
        }
    }
}

#[test]
fn a_card_is_saved_as_momentum_saves_it() {
    let mut count = 0;
    for case in RECORDED.map(open).iter().flat_map(|golden| golden.cases()) {
        let name = case.name();
        let Some(ours) = save_again(&case.quoted("file")) else { continue };
        if case.get("protocol") == "none" || name == "a version that is not there yet" {
            assert!(ours.is_err(), "{name}");
            continue;
        }
        let ours = ours.unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let saved = String::from_utf8(case.quoted("saved")).expect("it is text");
        assert_eq!(without_types(&ours), format!("{START}{saved}"), "{name}");
        assert_eq!(save_again(ours.as_bytes()), Some(Ok(ours)), "{name}, opened again");
        count += 1;
    }
    assert_eq!(count, 8);
}

#[test]
fn a_whole_file_is_the_same_byte_for_byte() {
    let golden = open("nfc-base/files");
    for saved in golden.cases()[0].all("saved") {
        let saved = String::from_utf8(oxiflipper_golden::unquote(saved)).expect("it is text");
        assert_eq!(save_again(saved.as_bytes()), Some(Ok(saved)));
    }
}

#[test]
fn an_old_file_has_other_names() {
    let golden = open("nfc-base/files");
    for case in &golden.cases()[1..] {
        let ours = Protocol::with_old_name(case.name());
        let (protocol, model) = ours.map_or(("none", None), |(protocol, model)| (protocol.name(), model));
        assert_eq!((protocol, model), (case.get("protocol"), case.find("name")), "{}", case.name());
    }
}

#[test]
fn an_ats_is_kept_as_momentum_keeps_it() {
    let golden = open("nfc/answers");
    for case in golden.cases() {
        let Some(answer) = case.name().strip_prefix("ats ") else { continue };
        let answer: Vec<u8> = (0..answer.len()).step_by(2).map(|at| byte(&answer[at..at + 2])).collect();
        let ats = blocks::Ats::new(&answer);
        let Some(ats) = ats else {
            assert_eq!(case.get("saved"), "none", "{}", case.name());
            continue;
        };
        let uid = a::Uid::Four([0; 4]);
        let card = blocks::CardA { identity: a::Identity { uid, atqa: [0; 2], sak: 0 }, ats };
        let saved = String::from_utf8(case.quoted("saved")).expect("it is text");
        assert!(text(&card).ends_with(&format!("UID: 00 00 00 00\n{saved}")), "{}", case.name());
    }
}

fn byte(digits: &str) -> u8 {
    u8::from_str_radix(digits, 16).expect("two digits")
}

#[test]
fn a_fault_says_where_it_is() {
    let fault = |rest: &str| save_again(format!("{START}{rest}").as_bytes()).and_then(Result::err);
    let error = |line, fault| Some(Error { line, fault });
    assert_eq!(fault("UID: 01 02 03 04\n"), error(3, Fault::Missing("Device type")));
    assert_eq!(fault("Device type: Some card\n"), error(3, Fault::Unknown));
    assert_eq!(fault("Device type: ISO14443-3A\n"), error(3, Fault::Missing("UID")));
    assert_eq!(fault("Device type: ISO14443-3A\nUID: 01 02\n"), error(4, Fault::OutOfRange));
    assert_eq!(fault("Device type: ISO14443-3A\nUID: 01 02 03 04\nSAK: 08\n"), error(5, Fault::Missing("ATQA")));
    // Momentum drops the bytes of these two without a word.
    let card = "Device type: ISO14443-4A\nUID: 01 02 03 04\nATQA: 00 04\nSAK: 20\n";
    assert_eq!(fault(&format!("{card}TB(1): 81\nT1...Tk: 80\n")), error(8, Fault::Missing("T0")));
    assert_eq!(fault(&format!("{card}T0: 05\nT1...Tk: ")), error(8, Fault::TooFew));
}
