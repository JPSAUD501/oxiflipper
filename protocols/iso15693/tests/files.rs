// SPDX-License-Identifier: GPL-3.0-only

//! Files with tags of ISO15693 against what Momentum makes of them.

use oxiflipper_files::{Error, Fault};
use oxiflipper_golden::open;
use oxiflipper_iso15693::{Card, Loading, Saving};
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{load, save};

const START: &str = "Filetype: Flipper NFC device\nVersion: 4\n";

/// Room for 64 blocks of 4 bytes.
type Small = Card<[u8; 384]>;

fn text(card: &Card) -> String {
    let saving = Saving::new(card);
    let mut writer = save(&saving);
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

fn opened(file: &[u8]) -> Result<Small, Error> {
    let mut card = Small::new();
    load(file, Protocol::Iso15693_3, &mut Loading::new(&mut card))?;
    Ok(card)
}

/// What Momentum saves, without the comment that both always write.
fn without_types(file: &str) -> String {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).flat_map(|line| [line, "\n"]).collect()
}

#[test]
fn a_tag_is_saved_as_momentum_saves_it() {
    let mut count = 0;
    for case in open("nfc/files").cases().iter().filter(|case| case.find("protocol") == Some("ISO15693-3")) {
        let name = case.name();
        let card = opened(&case.quoted("file")).unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let mut saved = String::from_utf8(case.quoted("saved")).expect("it is text");
        if name == "ISO15693-3 of version 3, with locked blocks" {
            // Momentum copies these the wrong way round, and every block of an old file loses its lock.
            saved = saved.replace("Security Status: 00 00 00 00", "Security Status: 01 00 01 00");
        }
        let ours = text(&card);
        assert_eq!(without_types(&ours), format!("{START}{saved}"), "{name}");
        assert_eq!(opened(ours.as_bytes()).as_ref().map(|card| text(card)), Ok(ours), "{name}, opened again");
        count += 1;
    }
    assert_eq!(count, 3);
}

const TAG: &str = "Device type: ISO15693-3\nUID: E0 16 24 11 22 33 44 55\n";

#[test]
fn a_tag_that_was_not_read_to_its_end_says_so_in_its_file() {
    let mut card = Small::new();
    card.uid = [0xE0, 7, 1, 2, 3, 4, 5, 6];
    card.format(5, 2);
    for at in [0, 2, 3] {
        assert!(card.write(at, &[at as u8 + 1; 2]));
    }
    let file = text(&card);
    assert!(file.ends_with(
        "Data Content: 01 01 00 00 03 03 04 04 00 00\n\
         # Block Security Status: 01 = locked, 00 = not locked\n\
         Security Status: 00 00 00 00 00\n\
         Blocks not read: 1 4\n"
    ));
    assert_eq!(opened(file.as_bytes()), Ok(card));
}

/// Tags of 8 kilobytes are larger than what fits, and their file is still a good one.
#[test]
fn a_tag_that_is_too_large_is_kept_to_the_last_block_that_fits() {
    let data = " AB".repeat(4 * 300);
    let security = " 00".repeat(300);
    let memory = format!("Lock DSFID: false\nLock AFI: false\nBlock Count: 300\nBlock Size: 04\nData Content:{data}\n");
    let card = opened(format!("{START}{TAG}{memory}Security Status:{security}\n").as_bytes()).expect("a file");
    assert_eq!((card.blocks(), card.kept()), (300, 64));
    assert_eq!(card.block(63).map(|block| (block.data, block.is_read)), Some((&[0xAB; 4][..], true)));
    assert_eq!(card.missing().collect::<Vec<_>>(), (64..300).collect::<Vec<_>>());
    let again = opened(text(&card).as_bytes()).expect("a file");
    assert_eq!(again, card);
}

#[test]
fn a_fault_says_where_it_is() {
    let fault = |rest: &str| opened(format!("{START}{rest}").as_bytes()).err();
    let error = |line, fault| Some(Error { line, fault });
    assert_eq!(fault("Device type: ISO15693-3\nUID: 01 02 03 04\n"), error(4, Fault::OutOfRange));
    assert_eq!(fault(&format!("{TAG}Block Count: 2\nBlock Size: 02\n")), error(6, Fault::Missing("Data Content")));
    let data = "Block Count: 2\nBlock Size: 02\nData Content: 00 00 00";
    assert_eq!(fault(&format!("{TAG}{data}\n")), error(7, Fault::TooFew));
    assert_eq!(fault(&format!("{TAG}Block Count: 2\nBlock Size: 21\n")), error(6, Fault::OutOfRange));
    let locks = "Lock DSFID: false\nLock AFI: false\n";
    assert_eq!(fault(&format!("{TAG}{locks}{data} 00\nSecurity Status: 00\n")), error(10, Fault::TooFew));
    assert_eq!(fault(&format!("{TAG}{locks}{data} 00\nSecurity Status: 00 00 00\n")), error(10, Fault::TooMany));
}
