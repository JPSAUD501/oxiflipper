// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum says about messages, put together from what we find in them.

use std::fmt::Write;

use oxiflipper_golden::{Case, open};
use oxiflipper_ndef::{Area, Format, LinkKind, Meaning, Record, Security};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex")).collect()
}

/// Momentum's words for a record.
fn words(record: &Record<'_>) -> String {
    let payload = record.payload.as_text();
    match record.meaning() {
        Meaning::Link(link) => {
            let (kind, start) = match link.link_kind() {
                LinkKind::Web => ("URL", ""),
                LinkKind::Call => ("Phone", "tel:"),
                LinkKind::Mail => ("Mail", "mailto:"),
                _ => ("URI", ""),
            };
            let link = link.to_string().replace("%20", " ");
            format!("{kind}\n{}", link.strip_prefix(start).expect("it starts so"))
        }
        Meaning::Nothing => "Empty".into(),
        Meaning::Text { text, .. } => format!("Text\n{text}"),
        Meaning::Poster => {
            let inside = record.inside().zip(1..).map(|(record, at)| format!("\x1B*> SP-R{at}: {}", words(&record)));
            format!("SmartPoster\nContained records below\n\n{}", inside.collect::<Vec<_>>().join("\n\n"))
        }
        Meaning::Contact(contact) => {
            let text = contact.text().to_string();
            let is_theirs =
                |line: &&str| !["BEGIN", "VERSION", "END"].contains(&line.split(':').next().unwrap_or_default());
            let fields: Vec<_> = contact.fields().map(|(_, text)| text.to_string()).collect();
            assert!(fields.iter().all(|field| text.contains(field)) && fields.len() == 3, "{fields:?}");
            format!("Contact\n{}", text.lines().filter(is_theirs).collect::<Vec<_>>().join("\r\n") + "\r")
        }
        Meaning::Wifi(wifi) => {
            let security = match wifi.security {
                Some(Security::Wpa2) => "WPA2 Personal",
                other => panic!("no message has {other:?}"),
            };
            format!("WiFi\nSSID: {}\nAUTH: {security}\nPWD: {}", wifi.name, wifi.key.expect("it has one"))
        }
        Meaning::Bluetooth(device) => {
            let [a, b, c, d, e, f] = device.address;
            let name = device.name.map(|name| format!("\n{name}")).unwrap_or_default();
            // They show the bytes in the order of the message.
            format!("BT MAC\n\x1B*{f:02X} {e:02X} {d:02X} {c:02X} |f U D 3\n\x1B*{b:02X} {a:02X}       |\" .{name}")
        }
        Meaning::AndroidApp(name) => {
            format!("Unsupported\nType name format: \x1B*04          |.\nType: android.com:pkg\nPayload: {name}")
        }
        Meaning::Media(kind) => format!("Unknown\nMedia Type: {kind}\nPayload: {payload}"),
        Meaning::Unknown if record.format == Format::WellKnown => {
            format!("Unknown\nWell-known Type: {}\nPayload: {payload}", record.kind.as_text())
        }
        other => format!("{other:?}"),
    }
}

fn everything(area: &Area<'_>) -> String {
    let mut text = String::new();
    for (message, at) in area.messages().zip(1..) {
        for (record, number) in message.records().zip(1..) {
            write!(text, "\x1B*> M{at}-R{number}: {}\n\n", words(&record)).expect("there is room");
        }
    }
    text.trim_end_matches('\n').to_owned()
}

fn ours(case: &Case) -> String {
    let mut bytes = Vec::new();
    for part in case.all("memory") {
        let (at, part) = part.split_once(' ').expect("two words");
        bytes.resize(at.parse().expect("a number"), 0);
        bytes.extend(hex(part));
    }
    let memory = |at: usize| Some(bytes.get(at).copied().unwrap_or(0));
    let area = match case.get("type") {
        "type 2" => Area::type_2(&memory),
        "type 5" => Area::type_5(&memory),
        "classic" => Area::classic(&memory),
        _ => Some(Area::type_4(&memory, bytes.len())),
    };
    area.map(|area| everything(&area)).unwrap_or_default()
}

/// Where Momentum finds nothing, or something else.
const OTHER: [(&str, &str); 10] = [
    // The start of what it shows is the end of the language, which it takes to have two letters.
    ("a text in Brazilian Portuguese", "\x1B*> M1-R1: Text\nmundo"),
    ("a text in UTF-16", "\x1B*> M1-R1: Text\nHi"),
    ("a network of another kind of phone", "\x1B*> M1-R1: WiFi\nSSID: Home\nAUTH: WPA2 Personal\nPWD: 12345678"),
    (
        "a Bluetooth device with a name",
        "\x1B*> M1-R1: BT MAC\n\x1B*66 55 44 33 |f U D 3\n\x1B*22 11       |\" .\nHeadphones",
    ),
    ("a second message inside", "\x1B*> M1-R1: URL\nhttp://www.a.org\n\n\x1B*> M1-R2: Text\nHello"),
    ("a record in chunks", "\x1B*> M1-R1: URL\nhttp://www.example.org"),
    ("a link of its own", "\x1B*> M1-R1: URL\nhttps://example.org"),
    ("a record that is cut", "\x1B*> M1-R1: URL\nhttps://example"),
    ("on an Ultralight", "\x1B*> M1-R1: URL\nhttps://example.org/a b"),
    ("on a MIFARE Classic 4K in sector 17", "\x1B*> M1-R1: URL\nhttps://example.org/a b"),
];

#[test]
fn every_message_says_what_momentum_reads() {
    let mut other = Vec::new();
    for case in open("nfc-ultralight/messages").cases() {
        let theirs = match case.get("text") {
            "none" => String::new(),
            _ => String::from_utf8(case.quoted("text")).expect("it is text"),
        };
        let start = theirs.find("\x1B*> ").unwrap_or(0);
        let theirs = theirs[start..].trim_end_matches('\n');
        let ours = ours(case);
        if ours != theirs {
            other.push((case.name().to_owned(), ours));
        }
    }
    assert_eq!(other, OTHER.map(|(name, ours)| (name.to_owned(), ours.to_owned())));
}
