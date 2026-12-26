// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_iso15693 as iso15693;
use oxiflipper_kit::{Card, Language, Trouble};
use oxiflipper_ndef::{Area, Meaning};
use oxiflipper_nfc::{Protocol, a::Uid, file::load};
use oxiflipper_nfc_maker::{
    NfcMaker,
    message::{ROOM, What},
    tag::{Numbers, Tag},
};
use oxiflipper_slix as slix;
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_type4 as type4;
use oxiflipper_ultralight as ultralight;

const NUMBERS: Numbers =
    Numbers { short: [4, 0x11, 0x22, 0x33, 0x44, 0x55, 0x86], slix: [0xE0, 4, 1, 8, 0x11, 0x22, 0x33, 0x44] };

/// The message in a file, and the number of its tag.
fn read(file: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut card = ultralight::Card::new();
    if load(file, Protocol::Ultralight, &mut ultralight::Loading::new(&mut card)).is_ok() {
        let memory = |at: usize| card.page((at / 4) as u16).map(|page| page[at % 4]);
        let area = Area::type_2(&memory).expect("it is made for a message");
        let message = area.messages().next().expect("there is one");
        let start = 16 + if message.length() < 0xFF { 2 } else { 4 };
        let bytes = (start..start + message.length()).map(|at| memory(at).expect("it is there")).collect();
        return (bytes, number(card.identity.uid));
    }
    let (mut card, mut slix) = (iso15693::Card::<[u8; 480]>::new(), slix::Slix::new());
    if load(file, Protocol::Slix, &mut slix::Loading::new(&mut card, &mut slix)).is_ok() {
        let memory = |at: usize| card.block((at / 4) as u16).map(|block| block.data[at % 4]);
        let area = Area::type_5(&memory).expect("it is made for a message");
        let message = area.messages().next().expect("there is one");
        let start = 4 + if message.length() < 0xFF { 2 } else { 4 };
        let bytes = (start..start + message.length()).map(|at| memory(at).expect("it is there")).collect();
        return (bytes, card.uid.to_vec());
    }
    let mut memory = [0; 2048];
    let mut tag = type4::Tag::new(&mut memory);
    load(file, Protocol::Type4, &mut type4::Loading::new(&mut tag)).expect("it is one of the three");
    (tag.message().to_vec(), number(tag.identity.uid))
}

fn number(uid: Uid) -> Vec<u8> {
    let Uid::Seven(uid) = uid else { panic!("it has seven bytes") };
    uid.to_vec()
}

fn link(file: &[u8]) -> String {
    let (message, _) = read(file);
    let message = message.as_slice();
    let area = Area::type_4(&message, message.len());
    let all = area.messages().next().expect("a message");
    let record = all.records().next().expect("a record");
    let Meaning::Link(link) = record.meaning() else { panic!("it is no link") };
    link.letters().collect()
}

#[test]
fn a_full_tag_is_saved_whole() {
    for tag in Tag::ALL {
        let mut message = [0; ROOM];
        // A text with as many letters as there is room for.
        let length = (1..ROOM)
            .rev()
            .find_map(|letters| {
                let length = What::Text(Language::English, &"a".repeat(letters)).write(&mut message)?;
                tag.has_room(length).then_some(length)
            })
            .expect("a letter fits");
        // The long marks and lengths come at once, so there can be a gap of a few bytes.
        assert!(tag.takes(length) + 8 > tag.room(), "{tag:?}: {length}");

        let mut slot = Slot::new(Card::In(&[]));
        let mut numbers = NUMBERS;
        numbers.fit(tag);
        let mut memory = message;
        tag.save(&mut slot, "/ext/nfc/Full.nfc", numbers, &mut memory, length).expect("the card has room");
        let file = slot.bytes("/ext/nfc/Full.nfc").expect("it is there");
        assert!(read(file) == (message[..length].to_vec(), numbers.of(Some(tag)).to_vec()), "{tag:?}");
    }
}

fn stage() -> Stage<NfcMaker> {
    Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape)
}

fn press(stage: &mut Stage<NfcMaker>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

#[test]
fn a_long_link_is_typed_at_once() {
    let mut stage = stage();
    let long = "example.org/".to_owned() + &"way/".repeat(58);
    press(&mut stage, &[Key::Ok]);
    stage.type_text(&long);
    stage.read();
    press(&mut stage, &[Key::Ok]);
    stage.type_text("Garden");
    let file = stage.slot().bytes("/ext/nfc/Garden.nfc").expect("it is saved");
    assert_eq!(link(file), format!("https://{long}"));
}

#[test]
fn nothing_typed_is_lost_when_the_card_has_no_room() {
    let mut stage = stage();
    press(&mut stage, &[Key::Ok]);
    stage.type_text("example.org");
    press(&mut stage, &[Key::Ok]);
    stage.change_slot(|slot| slot.trouble = Some(Trouble::Full));
    stage.type_text("Garden");
    stage.change_slot(|slot| slot.trouble = None);
    assert_eq!(stage.slot().bytes("/ext/nfc/Garden.nfc"), None);

    // It is Save again, with the name that is there.
    press(&mut stage, &[Key::Back, Key::Ok]);
    assert!(stage.is_typing());
    stage.type_text("Garden");
    let file = stage.slot().bytes("/ext/nfc/Garden.nfc").expect("it is saved");
    assert_eq!(link(file), "https://example.org");
}

#[test]
fn a_new_tag_never_takes_the_place_of_another() {
    let mut stage = stage();
    stage.change_slot(|slot| slot.choose("/ext/nfc/Garden.nfc", b"the key of the garden"));
    press(&mut stage, &[Key::Ok]);
    stage.type_text("example.org");
    press(&mut stage, &[Key::Ok]);
    stage.type_text("garden");
    assert!(stage.is_typing(), "the name is taken, so another one is offered");
    assert_eq!(stage.slot().text("/ext/nfc/Garden.nfc"), Some("the key of the garden"));
}

#[test]
fn a_field_that_may_be_empty_is_emptied() {
    let contact = |last: &[&str]| {
        let mut stage = stage();
        press(&mut stage, &[Key::Down, Key::Down, Key::Ok]);
        stage.type_text("Ana");
        for (at, text) in last.iter().enumerate() {
            press(&mut stage, &[Key::Up, Key::Ok][usize::from(at == 0)..]);
            stage.type_text(text);
        }
        // Save is above the first row, and the last answer was for the second one or the third.
        press(&mut stage, &[Key::Up, Key::Up, Key::Up, Key::Ok][usize::from(last.len() != 1)..]);
        stage.type_text("Ana");
        read(stage.slot().bytes("/ext/nfc/Ana.nfc").expect("it is saved")).0
    };
    assert!(contact(&[]) != contact(&["Silva"]));
    assert!(contact(&[]) == contact(&["Silva", ""]));
}
