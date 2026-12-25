// SPDX-License-Identifier: GPL-3.0-only

//! `.nfc` files of bank cards against what Momentum makes of them.

use oxiflipper_emv::{Date, Loading, Saved};
use oxiflipper_files::{Error, Fault};
use oxiflipper_golden::open;
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{load, save};

fn opened(file: &str) -> Result<Loading, Error> {
    let mut loading = Loading::default();
    load(file.as_bytes(), Protocol::Emv, &mut loading)?;
    Ok(loading)
}

fn save_again(file: &str) -> Result<String, Error> {
    let loading = opened(file)?;
    let talk = loading.talk().expect("a file that was opened has everything");
    let card = Saved(&talk, loading.card());
    let mut writer = save(&card);
    let mut text = Vec::new();
    let mut piece = [0; 7];
    loop {
        match writer.fill(&mut piece) {
            0 => return Ok(String::from_utf8(text).expect("a file is text")),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn recorded() -> (String, String) {
    let golden = open("nfc/files");
    let case = golden.cases().iter().find(|case| case.name() == "EMV").expect("it was recorded");
    let text = |key| String::from_utf8(case.quoted(key)).expect("it is text");
    (text("file"), format!("Filetype: Flipper NFC device\nVersion: 4\n{}", text("saved")))
}

fn without_types(file: &str) -> String {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).flat_map(|line| [line, "\n"]).collect()
}

#[test]
fn a_card_is_saved_as_momentum_saves_it() {
    let (file, saved) = recorded();
    let ours = save_again(&file).expect("Momentum opens it");
    assert_eq!(without_types(&ours), saved);
    assert_eq!(save_again(&ours), Ok(ours));
}

/// A card gives 00 76 for Brazil and 09 86 for its money. Momentum keeps them as a number and writes the last byte first.
#[test]
fn a_country_is_read_the_way_momentum_writes_it() {
    let (file, _) = recorded();
    let file = file.replace("Country code: 00 76", "Country code: 76 00").replace("code: 09 86", "code: 86 09");
    let loading = opened(&file).expect("it opens");
    let card = loading.card();
    assert_eq!((card.country(), card.currency()), (Some(76), Some(986)));
    assert_eq!(card.expires(), Some(Date { year: 2030, month: 12, day: Some(31) }));
    assert_eq!(card.number().map(|number| number.digits().count()), Some(16));
}

#[test]
fn what_momentum_forgets_is_kept() {
    let (file, _) = recorded();
    let ours = "Transaction counter: 259\nLast online transaction counter: 258\n\
        Transaction 1: 01 03 00 00 00 01 23 45 09 86 00 76 26 12 24 18 30 59\n\
        Transaction 2: 01 02 00 00 00 00 05 00 ?? ?? ?? ?? 26 12 23 ?? ?? ??\n";
    let file = format!("{file}{ours}");
    assert!(save_again(&file).expect("it opens").ends_with(ours));

    let loading = opened(&file).expect("it opens");
    let card = loading.card();
    assert_eq!((card.counter(), card.last_online()), (Some(259), Some(258)));
    let [first, second] = card.payments() else { panic!("two payments") };
    assert_eq!((first.amount(), first.currency(), first.country()), (Some(12345), Some(986), Some(76)));
    assert_eq!((second.amount(), second.currency(), second.time()), (Some(500), None, None));
    assert_eq!(second.date(), Some(Date { year: 2026, month: 12, day: Some(23) }));
}

/// Momentum writes four bytes from where it keeps one: the tries of the PIN, a byte of nothing, and the counter.
#[test]
fn the_line_of_the_pin_has_more_than_the_pin() {
    let (file, _) = recorded();
    let tries = |line: &str| {
        let loading = opened(&file.replace("PIN try counter: 3", line)).expect("it opens");
        (loading.card().pin_tries(), loading.card().counter())
    };
    assert_eq!(tries("PIN try counter: 3"), (Some(3), None));
    assert_eq!(tries(&format!("PIN try counter: {}", 3 + (259 << 16))), (Some(3), Some(259)));
    assert_eq!(tries("PIN try counter: 255"), (None, None));
}

#[test]
fn a_fault_says_what_it_is() {
    let (file, _) = recorded();
    let fault = |from: &str, to: &str| {
        assert_eq!(file.matches(from).count(), 1, "{from}");
        save_again(&file.replace(from, to)).map_err(|error| error.fault).err()
    };
    assert_eq!(fault("Country code: 00 76\n", ""), Some(Fault::Missing("Country code")));
    // Momentum writes past its own memory with these.
    assert_eq!(fault("PAN length: 8", "PAN length: 200"), Some(Fault::TooFew));
    assert_eq!(fault("AID: A0 00 00 00 03 10 10", &format!("AID: {}", "A0 ".repeat(17))), Some(Fault::TooMany));
    // Most cards do not say whose they are.
    assert_eq!(fault("Cardholder name: NOBODY/AT ALL\n", ""), None);
}

/// Nothing that is shown while looking for a mistake can have the number of somebody's card.
#[test]
fn nothing_of_a_card_reaches_a_log() {
    let (file, _) = recorded();
    let file = file.replace("PAN: 00 00 00 00 00 00 00 00", "PAN: 12 34 56 78 90 12 34 56");
    let loading = opened(&file).expect("it opens");
    let shown = format!("{:?} {:?}", loading, loading.card().application());
    assert!(!shown.contains("NOBODY") && !shown.contains("MADE UP") && !shown.contains("18, 52"), "{shown}");
}
