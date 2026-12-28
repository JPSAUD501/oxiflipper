// SPDX-License-Identifier: GPL-3.0-only

//! `.nfc` files against what Momentum makes of them.

use oxiflipper_files::Error;
use oxiflipper_golden::open;
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{load, save};
use oxiflipper_type4::{Chip, Container, Loading, Tag, Version};

const START: &str = "Filetype: Flipper NFC device\nVersion: 4\n";

fn text(tag: &Tag<'_>) -> String {
    let mut writer = save(tag);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn save_again(file: &str, protocol: Protocol) -> Result<String, Error> {
    let mut memory = [0; 64];
    let mut tag = Tag::new(&mut memory);
    load(file.as_bytes(), protocol, &mut Loading::new(&mut tag))?;
    Ok(text(&tag))
}

/// What Momentum saves, without the comment that both always write.
fn without_types(file: &str) -> String {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).flat_map(|line| [line, "\n"]).collect()
}

#[test]
fn a_card_is_saved_as_momentum_saves_it() {
    let mut count = 0;
    for case in open("nfc/files").cases() {
        let protocol = match case.get("protocol") {
            "NTAG4xx" => Protocol::Ntag4xx,
            "Type 4 Tag" => Protocol::Type4,
            _ => continue,
        };
        let quoted = |key| String::from_utf8(case.quoted(key)).expect("it is text");
        let ours = save_again(&quoted("file"), protocol).expect("Momentum opens it");
        assert_eq!(without_types(&ours), format!("{START}{}", quoted("saved")), "{}", case.name());
        assert_eq!(save_again(&ours, protocol), Ok(ours), "{}, opened again", case.name());
        count += 1;
    }
    assert_eq!(count, 3);
}

/// Momentum's file has no place for these.
#[test]
fn what_only_we_save_comes_back() {
    let mut memory = [7; 40];
    let mut tag = Tag::new(&mut memory);
    tag.renew([1, 2, 3, 4, 5, 6]);
    tag.write_message(|_| 20);
    tag.container = Some(Container { file: 0xE105, size: 300, writing: 0xFF, ..Container::DEFAULT });
    let mut version = [0; Version::LENGTH];
    version[..4].copy_from_slice(&[4, 4, 8, 0x30]);
    tag.version = Some(Version(version));

    let ours = text(&tag);
    assert!(ours.contains("Oxiflipper container: 00 0F 20 00 F6 00 F6 04 06 E1 05 01 2C 00 FF\n"), "{ours}");
    let mut memory = [0; 40];
    let mut again = Tag::new(&mut memory);
    load(ours.as_bytes(), Protocol::Type4, &mut Loading::new(&mut again)).expect("it is ours");
    assert_eq!((again.container, again.version, again.message()), (tag.container, tag.version, tag.message()));
    assert_eq!(again.version.map(|version| version.chip()), Some(Chip::Ntag424Tamper));
}

/// Momentum keeps whatever a card says, which can be more than there is room for here.
#[test]
fn a_message_that_has_no_room_is_cut_and_says_how_long_it_was() {
    let mut memory = [7; 100];
    let mut tag = Tag::new(&mut memory);
    tag.renew([1, 2, 3, 4, 5, 6]);
    tag.write_message(|_| 100);
    let mut file = text(&tag);
    // The second time it is the file that was cut.
    for _ in 0..2 {
        let mut memory = [0; 40];
        let mut cut = Tag::new(&mut memory);
        load(file.as_bytes(), Protocol::Type4, &mut Loading::new(&mut cut)).expect("it is a good file");
        assert_eq!((cut.message(), cut.length(), cut.is_cut()), (&[7; 40][..], 100, true));
        file = text(&cut);
    }
}
