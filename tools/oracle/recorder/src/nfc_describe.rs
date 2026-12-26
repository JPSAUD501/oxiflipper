// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum tells a person about a card: NDEF records, and what its plugins read out of the cards of buses, laundries
//! and toys. All of these cards are made up. The keys are the ones that a plugin knows its card by.

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{
    Book,
    nfc::{CARD_A, Card, EMV, UID},
    nfc_talk::{capture, file},
};

#[derive(Deserialize)]
struct Described {
    described: Vec<Description>,
}

#[derive(Deserialize, PartialEq)]
pub struct Description {
    pub plugin: String,
    pub text: String,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = cards(oracle);
    book.write("nfc/described", cases);
    let cases = ndef(oracle);
    book.write("nfc/ndef", cases);
}

/// A blank card of Momentum, and what we wrote on it.
#[derive(Clone)]
struct Dump {
    blank: &'static str,
    lines: Vec<(String, Line)>,
}

#[derive(Clone)]
struct Line {
    before: String,
    now: String,
}

impl Dump {
    fn new(oracle: &mut Oracle, blank: &'static str) -> Self {
        let card: Card = oracle.ask(&format!("nfc blank {}", quote(blank.as_bytes()))).expect("Momentum has this card");
        let line = |line: &str| {
            let (name, value) = line.split_once(": ").unwrap_or((line, ""));
            (name.to_owned(), Line { before: value.to_owned(), now: value.to_owned() })
        };
        Self { blank, lines: card.saved.lines().map(line).collect() }
    }

    fn line(&mut self, name: &str) -> &mut Line {
        let found = self.lines.iter_mut().find(|(other, _)| other == name);
        &mut found.unwrap_or_else(|| panic!("{} has no {name}", self.blank)).1
    }

    /// Hex digits. What is not said stays.
    fn write(&mut self, name: &str, digits: &str) {
        let line = self.line(name);
        let mut now: Vec<char> = line.now.chars().collect();
        let places: Vec<usize> = (0..now.len()).filter(|at| now[*at] != ' ').collect();
        for (at, digit) in places.into_iter().zip(digits.chars().filter(|c| *c != ' ')) {
            now[at] = digit;
        }
        line.now = now.into_iter().collect();
    }

    /// Bytes over several pages, one after the other.
    fn write_over(&mut self, first: usize, bytes: &[u8]) {
        let mut rest = bytes;
        for number in first.. {
            if rest.is_empty() {
                break;
            }
            let name = format!("Page {number}");
            let size = self.line(&name).now.split(' ').count();
            let (these, others) = rest.split_at(size.min(rest.len()));
            self.write(&name, &hex(these));
            rest = others;
        }
    }

    fn text(&self) -> String {
        self.lines
            .iter()
            .map(
                |(name, line)| {
                    if line.now.is_empty() { format!("{name}\n") } else { format!("{name}: {}\n", line.now) }
                },
            )
            .collect()
    }

    /// Puts back every byte that changes nothing in the answer, so that a case only shows what counts.
    fn keep_what_counts(mut self, oracle: &mut Oracle, answer: &[Description]) -> Self {
        for at in 0..self.lines.len() {
            let Line { before, now } = self.lines[at].1.clone();
            if before == now {
                continue;
            }
            self.lines[at].1.now = before.clone();
            if describe(oracle, &self.text()) == answer {
                continue;
            }
            self.lines[at].1.now = now;
            for byte in (0..before.len()).step_by(3) {
                let now = self.lines[at].1.now.clone();
                self.lines[at].1.now.replace_range(byte..byte + 2, &before[byte..byte + 2]);
                if describe(oracle, &self.text()) != answer {
                    self.lines[at].1.now = now;
                }
            }
        }
        self
    }

    fn add_to(&self, case: &mut Case) {
        case.add("blank", self.blank);
        for (name, line) in &self.lines {
            if line.now != line.before {
                case.add("change", format!("{name}: {}", line.now));
            }
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

pub fn describe(oracle: &mut Oracle, text: &str) -> Vec<Description> {
    let question = format!("nfc describe {}", quote(text.as_bytes()));
    oracle.ask(&question).map_or_else(|_| Vec::new(), |Described { described }| described)
}

fn add_answer(case: &mut Case, described: &[Description]) {
    if described.is_empty() {
        case.add("described", "no");
    }
    for Description { plugin, text } in described {
        case.add(plugin, quote(&crate::bytes(text)));
    }
}

const ULTRALIGHT: &str = "Mifare Ultralight";
const NTAG: &str = "NTAG213";

struct Made {
    name: &'static str,
    blank: &'static str,
    written: &'static [(&'static str, &'static str)],
}

const CARDS: &[Made] = &[
    Made {
        name: "TRT",
        blank: ULTRALIGHT,
        written: &[("Page 8", "0000 0190"), ("Page 9", "30B143C0"), ("Page 11", "0B143C00"), ("Page 12", "02")],
    },
    Made {
        name: "All-In-One of layout A",
        blank: ULTRALIGHT,
        written: &[("Page 4", "45D91234"), ("Page 5", "56789A00"), ("Page 8", "05")],
    },
    Made {
        name: "All-In-One of layout D",
        blank: ULTRALIGHT,
        written: &[("Page 4", "45D91234"), ("Page 5", "56789D00"), ("Page 9", "0007")],
    },
    Made {
        name: "All-In-One of another layout",
        blank: ULTRALIGHT,
        written: &[("Page 4", "45D91234"), ("Page 5", "56789200")],
    },
    Made {
        name: "Ventra",
        blank: ULTRALIGHT,
        written: &[
            ("Page 3", "03"),
            ("Page 4", "0A0400 F1"),
            ("Page 5", "32 00 03 00"),
            ("Page 6", "000000 02"),
            ("Page 8", "11223344"),
            ("Page 9", "55667788"),
            ("Page 10", "99AABBCC"),
        ],
    },
];

fn cards(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for Made { name, blank, written } in CARDS {
        let mut dump = Dump::new(oracle, blank);
        for (line, digits) in *written {
            dump.write(line, digits);
        }
        cases.push(describe_dump(oracle, name, dump));
    }

    let mut brush = Dump::new(oracle, NTAG);
    brush.write_over(5, b"\0\0\0philips.com/nfcbrushheadtap");
    brush.write("Page 34", "30");
    brush.write("Page 36", "2C2E");
    cases.push(describe_dump(oracle, "Sonicare", brush));

    for (name, text) in files(oracle) {
        let described = describe(oracle, &text);
        let mut case = Case::new(name);
        case.add("file", quote(text.as_bytes()));
        add_answer(&mut case, &described);
        cases.push(case);
    }
    cases
}

fn describe_dump(oracle: &mut Oracle, name: &str, dump: Dump) -> Case {
    let described = describe(oracle, &dump.text());
    if described.is_empty() {
        oracle.note(format!("nobody describes {name}"));
    }
    let dump = if described.is_empty() { dump } else { dump.keep_what_counts(oracle, &described) };
    let mut case = Case::new(name);
    dump.add_to(&mut case);
    add_answer(&mut case, &described);
    case
}

/// Cards of protocols that have no blank one.
fn files(oracle: &Oracle) -> Vec<(&'static str, String)> {
    const OPAL: &str = "15CD5B07 45 02409A00 40FDFC83 38 EFBE";
    // Two trips: one with BART between two stations, and one with a bus of Muni.
    const TRIP: &str = "10 00 0004 0000 00FA 0000 0000 E9F1C2D0 E9F1CC60 0009 0025 00000000 00000000";
    const RIDE: &str = "10 00 0012 0000 00C8 0000 04D2 E9F0A100 00000000 0000 0000 00000000 00000000";
    const CASH: &str = "0000 002A E9F1CC60 0403 000000000000 0007 04D2 0000 00000000 00000000 00000000";
    let history = format!("{TRIP} {RIDE} {}", "00".repeat(448));
    let wallet: [(u8, u8, &str); 4] = [
        (2, 1, CASH),
        (6, 1, "00 01 FF FF FF FF FF FF FF FF FF FF FF FF FF FF"),
        (8, 0, "00 499602D2"),
        (14, 0, &history),
    ];

    let mut mykey: Vec<String> = (0..128).map(|block| format!("Block {block}: 00 00 00 00\n")).collect();
    for (block, bytes) in [
        (0, "FF FF FF FF"),
        (1, "FF FF FF FF"),
        (2, "FF FF FF FF"),
        (3, "FF FF FF FF"),
        (4, "FF FF FF FF"),
        (5, "00 00 00 7F"),
        (6, "01 02 03 04"),
        (7, "11 22 33 44"),
        (8, "15 08 19 00"),
        (0x12, "00 00 00 2A"),
        (0x34, "0A 98 01 F4"),
        (0x35, "0B 18 03 20"),
        (0x36, "FF FF FF FF"),
        (0x3C, "11 22 33 54"),
    ] {
        mykey[block] = format!("Block {block}: {bytes}\n");
    }
    let mykey = format!("ST25TB Type: X4K\n{}System OTP Block: FF FF FF FE\n", mykey.concat());

    // The Amusement IC cards say what they are in the block with their number.
    let felica = capture(oracle, "Felica");
    let number = "Block 17: 00 00 29 9F FA 53 AB 75 87 6E 57 4E";
    assert!(felica.contains(number), "Momentum's capture has this block");
    let game = felica.replace(number, &number.replace("57 4E", "00 78"));

    vec![
        ("Opal", desfire("31 45 53", &[(7, 0, OPAL)])),
        ("Clipper", desfire("90 11 F2", &wallet)),
        ("Clipper without its history", desfire("91 11 F2", &wallet[..2])),
        (
            "ITSO",
            desfire("16 02 A0", &[(15, 0, &format!("1234 6335 9701 2345 6789 0100 0000 27D8 {}", "00".repeat(16)))]),
        ),
        ("myki", desfire("00 11 F2", &[(15, 0, "C9 B4 04 00 15 CD 5B 01")])),
        ("MyKey", file("ST25TB", "D0 02 1F 22 33 44 55 66", &mykey)),
        ("Amusement IC", game),
        ("EMV", file("EMV", UID, &format!("{CARD_A}{EMV}"))),
    ]
}

/// A DESFire card with one application: the number, the kind and the bytes of each of its files.
fn desfire(application: &str, files: &[(u8, u8, &str)]) -> String {
    let id = application.replace(' ', "").to_lowercase();
    let start = format!("Application {id}");
    let numbers: Vec<String> = files.iter().map(|(number, ..)| format!("{number:02X}")).collect();
    let mut text = format!(
        "{CARD_A}PICC Version: 04 01 01 01 00 18 05 04 01 01 02 01 11 05 04 11 22 33 44 55 80 00 11 22 33 44 01 21\n\
         PICC Change Key ID: 00\nPICC Config Changeable: true\nPICC Free Create Delete: false\nPICC Free Directory List: \
         true\nPICC Key Changeable: true\nPICC Flags: 00\nPICC Max Keys: 01\nPICC Key 0 Version: 10\nApplication Count: \
         1\nApplication IDs: {application}\n{start} Change Key ID: 00\n{start} Config Changeable: true\n{start} Free Create \
         Delete: false\n{start} Free Directory List: true\n{start} Key Changeable: true\n{start} Flags: 00\n{start} Max Keys: \
         01\n{start} Key 0 Version: 10\n{start} File IDs: {}\n",
        numbers.join(" ")
    );
    for (number, kind, bytes) in files {
        let digits: Vec<char> = bytes.chars().filter(|c| *c != ' ').collect();
        let bytes: Vec<String> = digits.chunks(2).map(|pair| pair.iter().collect()).collect();
        text += &format!(
            "{start} File {number} Type: {kind:02}\n{start} File {number} Communication Settings: 00\n{start} File {number} \
             Access Rights: 00 E0\n{start} File {number} Size: {}\n{start} File {number}: {}\n",
            bytes.len(),
            bytes.join(" ")
        );
    }
    file("Mifare DESFire", UID, &text)
}

const FIRST: u8 = 0x80;
const LAST: u8 = 0x40;
const CHUNK: u8 = 0x20;
const SHORT: u8 = 0x10;
const WITH_ID: u8 = 0x08;
const ONLY: u8 = FIRST | LAST | SHORT;

const WELL_KNOWN: u8 = 1;
const MEDIA: u8 = 2;

fn one(kind: u8, name: &str, payload: &[u8]) -> Vec<u8> {
    ndef_record(ONLY | kind, name, payload)
}

fn ndef_record(head: u8, name: &str, payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![head, name.len() as u8];
    if head & SHORT == 0 {
        bytes.extend((payload.len() as u32).to_be_bytes());
    } else {
        bytes.push(payload.len() as u8);
    }
    if head & WITH_ID != 0 {
        bytes.push(2);
    }
    bytes.extend(name.as_bytes());
    if head & WITH_ID != 0 {
        bytes.extend(b"id");
    }
    bytes.extend(payload);
    bytes
}

/// A field of what a phone gets to join a WiFi.
fn wifi(id: u16, value: &[u8]) -> Vec<u8> {
    [&id.to_be_bytes()[..], &(value.len() as u16).to_be_bytes(), value].concat()
}

fn join_wifi(name: &[u8], how: u16, password: &[u8]) -> Vec<u8> {
    let inside = [
        wifi(0x1026, &[1]),
        wifi(0x1045, name),
        wifi(0x1003, &how.to_be_bytes()),
        wifi(0x100F, &[0, 8]),
        wifi(0x1027, password),
    ];
    one(MEDIA, "application/vnd.wfa.wsc", &wifi(0x100E, &inside.concat()))
}

fn messages() -> Vec<(&'static str, Vec<u8>)> {
    let link = one(WELL_KNOWN, "U", b"\x04example.org/oxi");
    let title = ndef_record(LAST | SHORT | WELL_KNOWN, "T", b"\x02enOxiflipper");
    let vcard = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Body;No\r\nTEL:+55 11 5555-0100\r\nEND:VCARD\r\n";
    let wifi_types = [0x01, 0x02, 0x08, 0x10, 0x20, 0x22, 0x40];
    let mut messages = vec![
        ("a link", link.clone()),
        ("a link without a known start", one(WELL_KNOWN, "U", b"\x00https://example.org")),
        ("a link that starts with a number that nobody knows", one(WELL_KNOWN, "U", b"\x7Fexample.org")),
        ("a link with escaped letters", one(WELL_KNOWN, "U", b"\x01example.org/a%20b%c3%a9%zz%2")),
        ("a phone number", one(WELL_KNOWN, "U", b"\x05+551155550100")),
        ("a phone number written out", one(WELL_KNOWN, "U", b"\x00tel:+551155550100")),
        ("a mail address", one(WELL_KNOWN, "U", b"\x06nobody@example.org")),
        ("a mail address written out", one(WELL_KNOWN, "U", b"\x00mailto:nobody@example.org")),
        ("another address", one(WELL_KNOWN, "U", b"\x00geo:-23.5,-46.6")),
        ("a short address", one(WELL_KNOWN, "U", b"\x00ab")),
        ("text", one(WELL_KNOWN, "T", b"\x02enHello, world")),
        ("text of a language with a longer name", one(WELL_KNOWN, "T", b"\x05pt-BROla, mundo")),
        ("text that is not in English", one(WELL_KNOWN, "T", "\u{2}ptOlá".as_bytes())),
        ("text in UTF-16", one(WELL_KNOWN, "T", b"\x82en\x00H\x00i")),
        ("text of two lines", one(WELL_KNOWN, "T", b"\x02enone\ntwo")),
        ("a Bluetooth address", one(MEDIA, "application/vnd.bluetooth.ep.oob", b"\x08\x00\x01\x02\x03\x04\x05\x06")),
        (
            "a Bluetooth address and a name",
            one(MEDIA, "application/vnd.bluetooth.ep.oob", b"\x0C\x00\x01\x02\x03\x04\x05\x06\x03\x09hi"),
        ),
        ("a contact", one(MEDIA, "text/vcard", vcard.as_bytes())),
        ("a contact with nothing around it", one(MEDIA, "text/vcard", b"N:Body;No\nTEL:5550100")),
        ("a contact of the older kind", one(MEDIA, "text/x-vCard", vcard.as_bytes())),
        ("a WiFi whose password is too long", join_wifi(b"oxi", 0x20, &[b'a'; 65])),
        ("a WiFi whose name is not text", join_wifi(b"caf\xC3\xA9", 0x20, b"password")),
        ("a WiFi without a network", one(MEDIA, "application/vnd.wfa.wsc", &wifi(0x104A, &[0x10]))),
        ("another kind of file", one(MEDIA, "text/plain", b"Hello")),
        ("a file that is not text", one(MEDIA, "image/png", b"\x89PNG\r\n\x1a\n")),
        ("a well-known kind that is not shown", one(WELL_KNOWN, "Hs", b"\x13\x00\x01")),
        ("an app of Android", one(4, "android.com:pkg", b"org.example.app")),
        ("an address as a kind", one(3, "https://example.org", b"x")),
        ("an unknown kind", one(5, "", b"\x01\x02\x03\x04\x05")),
        ("a kind without a name", one(WELL_KNOWN, "", b"\x04example.org")),
        ("the first letter of a smart poster", one(WELL_KNOWN, "S", &link)),
        ("an empty record", one(0, "", b"")),
        ("a record with a name of its own", ndef_record(ONLY | WITH_ID | WELL_KNOWN, "U", b"\x04example.org")),
        ("a record with a long length", ndef_record(FIRST | LAST | WELL_KNOWN, "U", b"\x04example.org")),
        ("a record in pieces", ndef_record(ONLY | CHUNK | WELL_KNOWN, "T", b"\x02enHello")),
        ("two records", [ndef_record(FIRST | SHORT | WELL_KNOWN, "U", b"\x04example.org"), title.clone()].concat()),
        ("two records that both say that they are the first", [link.clone(), link.clone()].concat()),
        ("a record that does not say that it is the last", ndef_record(FIRST | SHORT | WELL_KNOWN, "U", b"\x04a.org")),
        ("a record that is cut", link[..10].to_vec()),
        (
            "a smart poster",
            one(WELL_KNOWN, "Sp", &[ndef_record(FIRST | SHORT | WELL_KNOWN, "U", b"\x04example.org"), title].concat()),
        ),
        ("a smart poster with nothing on it", one(WELL_KNOWN, "Sp", b"")),
    ];
    for how in wifi_types {
        let name = match how {
            0x01 => "an open WiFi",
            0x02 => "a WiFi with WPA",
            0x08 => "a WiFi with WPA Enterprise",
            0x10 => "a WiFi with WPA2 Enterprise",
            0x20 => "a WiFi with WPA2",
            0x22 => "a WiFi with WPA and WPA2",
            _ => "a WiFi with something newer",
        };
        messages.push((name, join_wifi(b"oxi", how, b"password")));
    }
    messages
}

/// A message on a card that keeps it among other things.
fn wrapped(message: &[u8]) -> Vec<u8> {
    [&[0x03, message.len() as u8], message, &[0xFE]].concat()
}

fn ndef(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    // The message as it is, on the card that has nothing else.
    for (name, message) in messages() {
        let described = describe(oracle, &type_4(&message));
        let mut case = Case::new(name);
        case.add("message", hex(&message));
        add_answer(&mut case, &described);
        cases.push(case);
    }

    let link = one(WELL_KNOWN, "U", b"\x04example.org");
    let text = one(WELL_KNOWN, "T", b"\x02enHello");
    let long = one(WELL_KNOWN, "T", &[b"\x02en".as_slice(), &[b'a'; 60]].concat());
    let not_yet_long = wrapped(&link);
    let memories = [
        ("a card with a link", not_yet_long.clone()),
        ("a card with two messages", [&[0x03, link.len() as u8], &link[..], &wrapped(&text)].concat()),
        (
            "a card that starts with other things",
            [b"\x00\x00\x01\x03\xA0\x0C\x34\xFD\x02\xAB\xCD", &wrapped(&link)[..]].concat(),
        ),
        ("a card with an empty message", wrapped(&[])),
        ("a card with a length of three bytes", [&[0x03, 0xFF, 0x00, link.len() as u8], &link[..], &[0xFE]].concat()),
        ("a card without an end", not_yet_long[..not_yet_long.len() - 1].to_vec()),
        ("a card with something that nobody knows", [b"\x42\x01\x00", &wrapped(&link)[..]].concat()),
        ("a card with a message over several blocks", wrapped(&long)),
        ("a card with a message that is longer than it", vec![0x03, 0xFE, 0xD1, 0x01, 0xFA, 0x54, 0x02, 0x65, 0x6E]),
    ];
    for (name, memory) in &memories {
        let mut ntag = Dump::new(oracle, NTAG);
        ntag.write_over(4, &[0; 144]);
        ntag.write_over(4, memory);
        let vicinity = vicinity(memory);
        let mut case = Case::new(*name);
        case.add("memory", hex(memory));
        for (card, text) in [("ntag", ntag.text()), ("slix", vicinity)] {
            let described = describe(oracle, &text);
            case.add(card, described.first().map_or("no".into(), |found| quote(&crate::bytes(&found.text))));
        }
        cases.push(case);
    }
    cases
}

fn type_4(message: &[u8]) -> String {
    let mut lines = format!("{CARD_A}NDEF Data Size: {}\n", message.len());
    for line in message.chunks(16) {
        lines += &format!("NDEF Data: {}\n", spaced(line));
    }
    file("Type 4 Tag", UID, &lines)
}

fn vicinity(memory: &[u8]) -> String {
    const BLOCKS: usize = 80;
    let mut bytes = vec![0xE1, 0x40, 0x28, 0x01];
    bytes.extend(memory);
    bytes.resize(BLOCKS * 4, 0);
    let rest = "Capabilities: Default\nPassword Privacy: 00 00 00 00\nPassword Destroy: 00 00 00 00\nPassword EAS: 00 00 00 \
                00\nPrivacy Mode: false\nLock EAS: false\n";
    let security = spaced(&[0; BLOCKS]);
    file(
        "SLIX",
        "E0 04 01 10 11 22 33 44",
        &format!(
            "DSFID: 00\nAFI: 00\nIC Reference: 01\nLock DSFID: false\nLock AFI: false\nBlock Count: {BLOCKS}\nBlock Size: \
             04\nData Content: {}\nSecurity Status: {security}\n{rest}",
            spaced(&bytes)
        ),
    )
}

fn spaced(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}
