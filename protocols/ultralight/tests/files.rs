// SPDX-License-Identifier: GPL-3.0-only

//! `.nfc` files against what Momentum makes of them, and new cards against those that it makes.

use oxiflipper_files::Error;
use oxiflipper_golden::open;
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{load, save};
use oxiflipper_ultralight::{Card, Loading, Model};

const START: &str = "Filetype: Flipper NFC device\nVersion: 4\n";

fn text(card: &Card) -> String {
    let mut writer = save(card);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn card(file: &str) -> Result<Card, Error> {
    let mut card = Card::new();
    load(file.as_bytes(), Protocol::Ultralight, &mut Loading::new(&mut card)).map(|_| card)
}

/// What Momentum saves, without the comment that both always write.
fn without_types(file: &str) -> String {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).flat_map(|line| [line, "\n"]).collect()
}

fn quoted(text: Vec<u8>) -> String {
    String::from_utf8(text).expect("it is text")
}

#[test]
fn a_card_is_saved_as_momentum_saves_it() {
    let mut count = 0;
    for golden in ["nfc/files", "nfc/captures"].map(open) {
        for case in golden.cases().iter().filter(|case| case.get("protocol") == "NTAG/Ultralight") {
            let ours = card(&quoted(case.quoted("file"))).unwrap_or_else(|error| panic!("{}: {error:?}", case.name()));
            assert_eq!(ours.model().name(), case.get("name"), "{}", case.name());
            let saved = text(&ours);
            assert_eq!(without_types(&saved), format!("{START}{}", quoted(case.quoted("saved"))), "{}", case.name());
            assert_eq!(card(&saved), Ok(ours), "{}, opened again", case.name());
            count += 1;
        }
    }
    assert!(count >= 5, "{count}");
}

#[test]
fn a_new_card_is_the_one_that_momentum_makes() {
    let mut count = 0;
    for case in open("nfc/blanks").cases().iter().filter(|case| case.get("protocol") == "NTAG/Ultralight") {
        let model = Model::named(case.get("name")).expect("a model");
        let mut card = Card::new();
        card.renew(model, case.name().contains(" H"), [1, 2, 3, 4, 5, 6]);
        assert_eq!(without_types(&text(&card)), format!("{START}{}", quoted(case.quoted("saved"))), "{}", case.name());
        count += 1;
    }
    assert!(count > 5, "{count}");
}
