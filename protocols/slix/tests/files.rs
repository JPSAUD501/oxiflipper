// SPDX-License-Identifier: GPL-3.0-only

//! Files with tags of NXP against what Momentum makes of them.

use oxiflipper_files::{Error, Fault};
use oxiflipper_golden::open;
use oxiflipper_iso15693::Card;
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{load, save};
use oxiflipper_slix::{Loading, Model, Password, Saving, Slix};

const START: &str = "Filetype: Flipper NFC device\nVersion: 4\n";

/// Room for the 80 blocks of a SLIX2.
type Large = Card<[u8; 480]>;

fn text(card: &Card, slix: &Slix) -> String {
    let saving = Saving::new(card, slix).expect("a SLIX");
    let mut writer = save(&saving);
    let mut text = Vec::new();
    let mut piece = [0; 7];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn opened(file: &[u8]) -> Result<(Large, Slix), Error> {
    let (mut card, mut slix) = (Large::new(), Slix::new());
    load(file, Protocol::Slix, &mut Loading::new(&mut card, &mut slix))?;
    Ok((card, slix))
}

/// What Momentum saves, without the comment that both always write.
fn without_types(file: &str) -> String {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).flat_map(|line| [line, "\n"]).collect()
}

#[test]
fn a_tag_is_saved_as_momentum_saves_it() {
    let mut count = 0;
    for golden in ["nfc/files", "nfc/captures"].map(open) {
        for case in golden.cases().iter().filter(|case| case.find("protocol") == Some("SLIX")) {
            let name = case.name();
            let (card, slix) = opened(&case.quoted("file")).unwrap_or_else(|error| panic!("{name}: {error:?}"));
            assert_eq!(Model::of(card.uid).map(Model::name), Some(case.get("name")), "{name}");
            let saved = String::from_utf8(case.quoted("saved")).expect("it is text");
            let ours = text(&card, &slix);
            assert_eq!(without_types(&ours), format!("{START}{saved}"), "{name}");
            assert_eq!(opened(ours.as_bytes()), Ok((card, slix)), "{name}, opened again");
            count += 1;
        }
    }
    assert_eq!(count, 3);
}

#[test]
fn what_only_our_files_say_is_there_after_it_was_saved() {
    let (mut card, mut slix) = (Large::new(), Slix::new());
    card.uid = [0xE0, 4, 1, 0x10, 0, 0, 0, 1];
    (slix.has_eas, slix.has_lost) = (true, true);
    slix.set_password(Password::Eas, [1, 2, 3, 4]);
    let file = text(&card, &slix);
    assert!(
        file.ends_with(
            "Password EAS: 01 02 03 04\n# SLIX Lock Bits\nLock EAS: false\nEAS: true\nSLIX data not complete: true\n"
        ),
        "{file}"
    );
    assert_eq!(opened(file.as_bytes()), Ok((card, slix)));
}

#[test]
fn a_fault_says_where_it_is() {
    let golden = open("nfc/files");
    let case = golden.cases().iter().find(|case| case.name() == "SLIX with a capability that nobody knows");
    let file = case.expect("it is there").quoted("file");
    assert_eq!(opened(&file).err(), Some(Error { line: 7, fault: Fault::Unknown }));

    let fault = |rest: &str| opened(format!("{START}Device type: SLIX\n{rest}").as_bytes()).err();
    assert_eq!(fault("UID: E0 04 01 00 11 22 33 44\n"), Some(Error { line: 4, fault: Fault::OutOfRange }));
    let short = "UID: E0 04 01 08 11 22 33 44\nPassword Read: 01 02 03\n";
    assert_eq!(fault(short), Some(Error { line: 5, fault: Fault::TooFew }));
}
