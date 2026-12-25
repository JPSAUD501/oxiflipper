// SPDX-License-Identifier: GPL-3.0-only

//! Messages from the NFC Forum's own examples and from real cards, and any bytes at all.

use oxiflipper_ndef::{Area, Field, LinkKind, Meaning, Memory, Security, Writer, wrapped};
use proptest::prelude::*;

fn hex(text: &str) -> Vec<u8> {
    let digits: String = text.split_whitespace().collect();
    (0..digits.len()).step_by(2).map(|at| u8::from_str_radix(&digits[at..at + 2], 16).expect("hex")).collect()
}

type Find = fn(&dyn Memory) -> Option<Area<'_>>;

/// Everything that a message says, a line for each record.
fn said(area: &Area<'_>) -> Vec<String> {
    area.messages()
        .flat_map(|message| message.records())
        .flat_map(|record| {
            let inside = record.inside().map(|record| format!("  {}", line(&record.meaning())));
            std::iter::once(line(&record.meaning())).chain(inside).collect::<Vec<_>>()
        })
        .collect()
}

fn line(meaning: &Meaning<'_>) -> String {
    match meaning {
        Meaning::Nothing => "nothing".into(),
        Meaning::Link(link) => format!("link {link}"),
        Meaning::Text { language, text } => format!("text {language} {text}"),
        Meaning::Poster => "poster".into(),
        Meaning::Contact(contact) => {
            contact.fields().map(|(field, text)| format!("{field:?}={text}")).collect::<Vec<_>>().join("|")
        }
        Meaning::Wifi(wifi) => {
            let key = wifi.key.map(|key| key.to_string());
            format!("wifi {} {key:?} {:?}", wifi.name, wifi.security)
        }
        Meaning::Bluetooth(device) => {
            let name = device.name.map(|name| name.to_string());
            format!("bluetooth {:02X?} {name:?} {:X?} {}", device.address, device.class, device.is_low_energy)
        }
        Meaning::AndroidApp(name) => format!("app {name}"),
        Meaning::Media(kind) => format!("media {kind}"),
        Meaning::External(kind) => format!("external {kind}"),
        Meaning::Unknown => "unknown".into(),
        Meaning::Broken => "broken".into(),
    }
}

fn direct(message: &str) -> Vec<String> {
    let bytes = hex(message);
    let memory = |at: usize| bytes.get(at).copied();
    said(&Area::type_4(&memory, bytes.len()))
}

#[test]
fn what_the_nfc_forum_gives_as_examples() {
    // From the URI Record Type Definition 1.0: a link, a telephone number, a kind that is a link of its own.
    assert_eq!(direct("D1 01 08 55 01 6E 66 63 2E 63 6F 6D"), ["link http://www.nfc.com"]);
    assert_eq!(direct("D1 01 0D 55 05 2B 33 35 38 39 31 32 33 34 35 36 37"), ["link tel:+35891234567"]);
    // From the Text one, and the same in UTF-16 with and without a byte order.
    assert_eq!(direct("D1 01 0A 54 02 65 6E 48 65 6C 6C 6F 21 21"), ["text en Hello!!"]);
    assert_eq!(direct("D1 01 09 54 82 70 74 00 E9 D8 3D DE 00"), ["text pt \u{e9}\u{1F600}"]);
    assert_eq!(direct("D1 01 0C 54 85 70 74 2D 42 52 FF FE 6F 00 E1 00"), ["text pt-BR o\u{e1}"]);
}

#[test]
fn a_message_in_chunks_is_one() {
    // The payload `http://www.nfc.com` in three parts, and another record after it.
    let message = "B1 01 03 55 01 6E 66  36 00 02 63 2E  16 00 03 63 6F 6D  51 01 04 54 02 65 6E 21";
    assert_eq!(direct(message), ["link http://www.nfc.com", "text en !"]);
}

#[test]
fn a_bad_record_leaves_the_others() {
    let message = "91 01 08 55 01 6E 66 63 2E 63 6F 6D  13 00 01 00  51 01 20 54 02 65 6E 48";
    // The last one says that it is longer than the message.
    assert_eq!(direct(message), ["link http://www.nfc.com", "link ", "text en H"]);
    let bytes = hex(message);
    let memory = |at: usize| bytes.get(at).copied();
    let area = Area::type_4(&memory, bytes.len());
    let cut: Vec<bool> = area.messages().flat_map(|message| message.records()).map(|record| record.is_cut).collect();
    assert_eq!(cut, [false, false, true]);
}

#[test]
fn a_device_and_a_network_say_who_they_are() {
    // From the NFC Forum's Bluetooth Secure Simple Pairing Using NFC, its example of a static handover.
    let device = "D2 20 21 6170706C69636174696F6E2F766E642E626C7565746F6F74682E65702E6F6F62
        21 00 01 07 80 80 BF A1 04 0D 20 06 08 11 09 44 65 76 69 63 65 4E 61 6D 65 00 00 00 00 00 00";
    let said = direct(device);
    assert!(said[0].starts_with("bluetooth [A1, BF, 80, 80, 07, 01] Some(\"DeviceName"), "{said:?}");
    assert!(said[0].ends_with("Some(80620) false"), "{said:?}");
}

#[test]
fn a_contact_is_taken_apart() {
    let card = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Silva;Ana;;;\r\nFN:Ana Silva\r\nitem1.TEL;TYPE=CELL:+55 11 9\r\n\
        NOTE:one\\, two\\nand a long\r\n  line\r\nX-OTHER:no\r\nEMAIL:ana@example.org\r\nEND:VCARD\r\n";
    let mut memory = [0; 400];
    let mut message = Writer::new(&mut memory);
    message.contact(card);
    let length = message.finish().expect("it fits");
    let lines = said(&Area::type_4(&&memory[..], length));
    let expected =
        "NameParts=Silva;Ana;;;|Name=Ana Silva|Phone=+55 11 9|Note=one, two\nand a long line|Email=ana@example.org";
    assert_eq!(lines, [expected]);
}

/// Everything that can be written says the same when it is read, whatever card it is on.
#[test]
fn what_is_written_is_read() {
    let mut memory = [0; 900];
    let mut message = Writer::new(&mut memory);
    message.link("https://www.example.org/a");
    message.link("sms:+5511999998888");
    message.text("pt-BR", "Ol\u{e1}");
    message.poster("mailto:a@example.org", "en", &"long ".repeat(60));
    message.wifi("Casa", "a secret", Security::WpaOrWpa2);
    message.wifi("Open", "", Security::Open);
    message.bluetooth([1, 2, 3, 4, 5, 6], "Speaker", false);
    message.bluetooth([1, 2, 3, 4, 5, 6], "Watch", true);
    message.android_app("org.example.app");
    let length = message.finish().expect("it fits");
    let expected = [
        "link https://www.example.org/a".to_owned(),
        "link sms:+5511999998888".to_owned(),
        "text pt-BR Ol\u{e1}".to_owned(),
        "poster".to_owned(),
        "  link mailto:a@example.org".to_owned(),
        format!("  text en {}", "long ".repeat(60)),
        "wifi Casa Some(\"a secret\") Some(WpaOrWpa2)".to_owned(),
        "wifi Open None Some(Open)".to_owned(),
        "bluetooth [01, 02, 03, 04, 05, 06] Some(\"Speaker\") None false".to_owned(),
        "bluetooth [01, 02, 03, 04, 05, 06] Some(\"Watch\") None true".to_owned(),
        "app org.example.app".to_owned(),
    ];
    let message = &memory[..length];
    assert_eq!(said(&Area::type_4(&message, length)), expected);

    // On an NTAG216, after the mark that says where its locks are.
    let mut ntag = vec![0; 924];
    ntag[12..21].copy_from_slice(&[0xE1, 0x10, 0x6D, 0, 1, 3, 0xA0, 0x0C, 0x34]);
    // On a card of ISO15693 with so many blocks that it says its size in the second half.
    let mut large = vec![0; 4096];
    large[..8].copy_from_slice(&[0xE1, 0x40, 0, 0, 0, 0, 1, 0xFF]);
    // On a MIFARE Classic 4K, in sectors before and after the second half of the directory.
    let mut classic = vec![0; 4096];
    for sector in [15, 17, 31, 39] {
        let entry = if sector < 16 { 16 + 2 * sector } else { 1024 + 2 * (sector - 16) };
        classic[entry..entry + 2].copy_from_slice(&[3, 0xE1]);
    }
    let kinds: [(&mut Vec<u8>, Find); 3] = [
        (&mut ntag, |memory| Area::type_2(memory)),
        (&mut large, |memory| Area::type_5(memory)),
        (&mut classic, |memory| Area::classic(memory)),
    ];
    for (bytes, find) in kinds {
        let places: Vec<usize> = {
            let memory = |at: usize| bytes.get(at).copied();
            let area = find(&memory).expect("it is made for messages");
            (area.free()..).map_while(|at| area.address(at)).collect()
        };
        assert!(places.len() < bytes.len());
        // Classic has room for less here, and it says what it has.
        wrapped(message).zip(&places).for_each(|(byte, place)| bytes[*place] = byte);
        let memory = |at: usize| bytes.get(at).copied();
        let read = said(&find(&memory).expect("it still is"));
        let is_whole = message.len() + 5 <= places.len();
        let count = if is_whole { expected.len() } else { 5 };
        assert_eq!(read[..count], expected[..count]);
    }
}

#[test]
fn a_felica_has_one_message() {
    let mut memory = [0; 48];
    memory[..16].copy_from_slice(&hex("10 04 01 00 0D 00 00 00 00 00 01 00 00 0C 00 2F"));
    memory[16..28].copy_from_slice(&hex("D1 01 08 55 01 6E 66 63 2E 63 6F 6D"));
    let area = Area::type_3(&&memory[..]).map(|area| said(&area));
    assert_eq!(area, Some(vec!["link http://www.nfc.com".to_owned()]));
    memory[13] = 0x0D;
    assert_eq!(Area::type_3(&&memory[..]), None);
}

#[test]
fn a_link_says_what_it_is_for() {
    let kind = |link: &str| {
        let mut memory = [0; 64];
        let mut message = Writer::new(&mut memory);
        message.link(link);
        let length = message.finish().expect("it fits");
        let memory = &memory[..length];
        let area = Area::type_4(&memory, length);
        let record = area.messages().next().and_then(|message| message.records().next()).expect("a record");
        match record.meaning() {
            Meaning::Link(link) => link.link_kind(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(kind("https://example.org"), LinkKind::Web);
    assert_eq!(kind("TEL:123"), LinkKind::Call);
    assert_eq!(kind("geo:1,2"), LinkKind::Place);
    assert_eq!(kind("upi://pay"), LinkKind::Other);
}

#[test]
fn an_empty_field_is_no_field() {
    let mut memory = [0; 64];
    let mut message = Writer::new(&mut memory);
    message.contact("TEL:\r\nFN:A");
    let length = message.finish().expect("it fits");
    let memory = &memory[..length];
    let area = Area::type_4(&memory, length);
    let record = area.messages().next().and_then(|message| message.records().next()).expect("a record");
    let Meaning::Contact(contact) = record.meaning() else { panic!("it is a contact") };
    let fields: Vec<(Field, bool)> = contact.fields().map(|(field, text)| (field, text.is_empty())).collect();
    assert_eq!(fields, [(Field::Phone, true), (Field::Name, false)]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Whatever is on a card, and whichever of its bytes are not known, reading it comes to an end.
    #[test]
    fn any_card_is_read(
        start in prop::sample::select(vec!["", "E1 10 12 00", "E1 40 00 00", "E1 10 FF 00 E1 10 FF FF"]),
        bytes in prop::collection::vec(prop_oneof![
            4 => any::<u8>().prop_map(Some),
            4 => prop::sample::select(vec![0x03, 0x01, 0x91, 0x51, 0xD1, 0xB1, 0x36, 0x16, 0x54, 0x55, 0xE1, 0x10, 0x04]).prop_map(Some),
            1 => Just(None),
        ], 0..300),
        shift in 0..13_usize,
    ) {
        let all: Vec<Option<u8>> = std::iter::repeat_n(Some(0), shift).chain(hex(start).into_iter().map(Some)).chain(bytes).collect();
        let memory = |at: usize| all.get(at).copied().flatten();
        let areas = [Area::type_2(&memory), Area::type_3(&memory), Area::type_5(&memory), Area::classic(&memory)];
        for area in areas.into_iter().flatten().chain([Area::type_4(&memory, all.len())]) {
            area.free();
            prop_assert!(said(&area).len() <= 4 * all.len() + 4);
        }
    }

    #[test]
    fn a_text_comes_back(language in "[a-z]{2}", text in any::<String>(), before in 0..300_usize) {
        let mut memory = vec![0; 4000];
        let mut message = Writer::new(&mut memory);
        message.text("xx", &"a".repeat(before));
        message.text(&language, &text);
        let Some(length) = message.finish() else { return Ok(()) };
        let memory = &memory[..length];
        let read = said(&Area::type_4(&memory, length));
        prop_assert_eq!(&read[1], &format!("text {language} {text}"));
    }
}
