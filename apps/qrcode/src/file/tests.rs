// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Card;
use oxiflipper_stage::Slot;

use super::*;

fn read_bytes(text: &[u8]) -> Result<(Text, Wish), Problem> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("One.qrcode", text);
    read(&mut slot, "One.qrcode")
}

fn read_text(text: &str) -> Result<(Text, Wish), Problem> {
    read_bytes(text.as_bytes())
}

/// Both are in the README of Momentum's app.
#[test]
fn the_files_that_momentum_describes_open() {
    let (text, wish) = read_text("Filetype: QRCode\nVersion: 0\nMessage: your content here\n").expect("a file");
    assert_eq!((text.as_str(), wish), ("your content here", Wish::default()));

    let whole = "Filetype: QRCode\nVersion: 1\nQRMode: B\nQRVersion: 6\nQRECC: L\n\
        Message: your content here\nMessage: multi-line content is possible\n";
    let (text, wish) = read_text(whole).expect("a file");
    assert_eq!(text.as_str(), "your content here\nmulti-line content is possible");
    assert_eq!(wish, Wish { mode: Some(Mode::Bytes), version: Some(6), level: Some(Level::Low) });
}

#[test]
fn the_first_of_two_wishes_counts() {
    let twice = "Filetype: QRCode\nVersion: 1\nQRMode: B\nQRMode: N\nQRVersion: 6\nQRVersion: 2\nQRECC: ?\nQRECC: L\n\
        Message: 123\n";
    let (_, wish) = read_text(twice).expect("a file");
    assert_eq!(wish, Wish { mode: Some(Mode::Bytes), version: Some(6), level: None });
}

/// The dots of these four bytes are in `crates/golden/recorded/apps/qr.golden`.
#[test]
fn the_bytes_of_a_file_go_into_the_code_as_they_are() {
    for bytes in [&b"Jos\xe9"[..], "José".as_bytes()] {
        let file = [b"Filetype: QRCode\nVersion: 1\nMessage: ", bytes, b"\n"].concat();
        assert_eq!(read_bytes(&file).expect("a file").0.bytes(), bytes);
    }
}

#[test]
fn a_file_that_is_not_right_is_refused() {
    let content = |text: &str| match read_text(text) {
        Err(Problem::File(Fault::Content(error))) => Some(error.fault),
        _ => None,
    };
    assert_eq!(content("Filetype: QRCode\nVersion: 1\nQRMode: B\n"), Some(Wrong::Missing("Message")));
    assert_eq!(content("Filetype: QRCode\nVersion: 9\nMessage: a\n"), Some(Wrong::OtherVersion(9)));
    let long = format!("Filetype: QRCode\nVersion: 0\nMessage: {:0>773}\n", 1);
    assert!(matches!(read_text(&long), Err(Problem::TooLong)));
}

#[test]
fn what_is_saved_reads_back() {
    let mut slot = Slot::new(Card::In(&[]));
    let text = Text::new("https://example.com/?a=1#b: c").expect("a text");
    assert_eq!(save(&mut slot, "Site.qrcode", &text), Ok(()));
    let (back, _) = read(&mut slot, "Site.qrcode").expect("a file");
    assert_eq!(back.as_str(), text.as_str());
    assert_eq!(save(&mut slot, "Site.qrcode", &text), Err(Trouble::Taken));
}
