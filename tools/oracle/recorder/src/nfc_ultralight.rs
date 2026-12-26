// SPDX-License-Identifier: GPL-3.0-only

//! MIFARE Ultralight, NTAG and Type 4 Tags: Momentum's cards and readers in conversation, and what it finds in a message.

use std::fmt::Write;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes, read};

#[derive(Deserialize)]
struct Heard {
    talk: Vec<String>,
    #[serde(default)]
    outcome: String,
    saved: String,
    /// What a writer left on the card.
    card: Option<String>,
}

#[derive(Deserialize)]
struct Blank {
    saved: String,
}

#[derive(Deserialize)]
struct Password {
    password: String,
}

#[derive(Deserialize)]
struct Found {
    has_message: bool,
    text: String,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let tags = tags(oracle);
    let cases = tags.iter().map(|tag| {
        let mut case = Case::new(tag.name);
        case.add("file", quote(tag.file.as_bytes()));
        case
    });
    book.write("nfc-ultralight/tags", cases.collect());
    let cases = cards(oracle, &tags);
    book.write("nfc-ultralight/cards", cases);
    let cases = readers(oracle, &tags);
    book.write("nfc-ultralight/readers", cases);
    let cases = passwords(oracle);
    book.write("nfc-ultralight/passwords", cases);
    let cases = type_4(oracle);
    book.write("nfc-ultralight/type-4", cases);
    let cases = messages(oracle);
    book.write("nfc-ultralight/messages", cases);
}

/// A tag with something on every page, as a file.
#[derive(Clone)]
struct Tag {
    name: &'static str,
    /// Before anything was changed.
    original: String,
    file: String,
    /// The pages for whoever uses it, and the first page with its settings.
    user: std::ops::Range<u16>,
    settings: Option<u16>,
}

impl Tag {
    /// The same one with other pages.
    fn with(&self, pages: &[(u16, &str)]) -> Self {
        let mut tag = self.clone();
        for (at, page) in pages {
            set(&mut tag.file, *at, page);
        }
        tag
    }

    /// Which tag it is, and what is another one on it.
    fn add_to(&self, case: &mut Case) {
        case.add("tag", self.name);
        add_changes(case, "with", &self.original, &self.file);
    }
}

fn set(file: &mut String, at: u16, page: &str) {
    let line = format!("\nPage {at}: ");
    let start = file.find(&line).unwrap_or_else(|| panic!("there is no page {at}")) + line.len();
    file.replace_range(start..start + page.len(), page);
}

fn tags(oracle: &mut Oracle) -> Vec<Tag> {
    let mut tags = Vec::new();
    let mut add = |name: &'static str, mut file: String, user: std::ops::Range<u16>, settings| {
        for at in user.clone() {
            let [high, low] = at.to_be_bytes();
            set(&mut file, at, &format!("{low:02X} {:02X} {high:02X} A5", !low));
        }
        tags.push(Tag { name, original: file.clone(), file, user, settings });
    };
    for (name, user, settings) in [
        ("Mifare Ultralight", 4..16, None),
        ("Mifare Ultralight EV1 11", 4..16, Some(16)),
        ("Mifare Ultralight EV1 21", 4..36, Some(37)),
        ("NTAG203", 4..40, None),
        ("NTAG213", 4..40, Some(41)),
        ("NTAG215", 4..130, Some(131)),
        ("NTAG216", 4..226, Some(227)),
        ("NTAG I2C 1k", 4..226, None),
        ("NTAG I2C 2k", 4..480, None),
        ("NTAG I2C Plus 1k", 4..226, Some(227)),
        ("NTAG I2C Plus 2k", 4..226, Some(227)),
    ] {
        let Ok(Blank { saved }) = oracle.ask(&format!("nfc blank {}", quote(name.as_bytes()))) else { continue };
        add(name, saved, user, settings);
    }
    // Momentum makes no new one, and its capture has nothing on it.
    let capture = oracle.momentum("applications/debug/unit_tests/resources/unit_tests/nfc/Ultralight_C.nfc");
    add("Mifare Ultralight C", read(&capture), 4..40, None);
    tags
}

fn add_talk(case: &mut Case, talk: &[String]) {
    for line in talk {
        match line.split_once(' ') {
            Some((who @ ("reader" | "card" | "password"), what)) => case.add(who, what),
            _ => case.add("then", line),
        }
    }
}

/// Only the lines that are other ones than before.
fn add_changes(case: &mut Case, key: &str, before: &str, after: &str) {
    let lines =
        |text: &str| -> Vec<String> { text.lines().filter(|line| !line.starts_with('#')).map(str::to_owned).collect() };
    let (before, after) = (lines(before), lines(after));
    assert_eq!(before.len(), after.len(), "{}: the two files are not alike", case.name());
    for (_, line) in before.iter().zip(&after).filter(|(before, after)| before != after) {
        case.add(key, line);
    }
}

const GUARDED: [(&str, u8); 2] = [("guarded from writing", 0), ("guarded from reading", 0x80)];

/// Momentum's card with whatever a reader can say. A `wake` comes after everything that sends it to sleep.
fn cards(oracle: &mut Oracle, tags: &[Tag]) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut be = |name: String, tag: &Tag, frames: &str| {
        let question = format!("nfc-ultralight card {} {frames}", quote(tag.file.as_bytes()));
        let Ok(heard) = oracle.ask::<Heard>(&question) else { return };
        let mut case = Case::new(name);
        tag.add_to(&mut case);
        add_talk(&mut case, &heard.talk);
        add_changes(&mut case, "after", &tag.file, &heard.saved);
        cases.push(case);
    };

    const SETTLED: &str = "wake +60 +3C00 wake +3C01 wake +1A00 wake +3902 wake +3903 wake +3E01 wake +3E03 wake \
                           +A50103000000 +3901 wake +1BFFFFFFFF wake +1B00000000 wake +4B wake +5000 wake";
    for tag in tags {
        let (first, last) = (tag.user.start, tag.user.end - 1);
        let [middle, last] = [first + 5, last].map(|at| (at & 0xFF) as u8);
        let end = tag.settings.map_or(last, |settings| settings as u8 + 3);
        let frames = format!(
            "{SETTLED} +3000 +30{middle:02X} +30{end:02X} +30FF wake +3A0305 wake +3A0503 wake +3AF0FF wake \
             +A2{middle:02X}01020304 +30{middle:02X} +A2FF01020304 wake +A60607 wake +A2030000000F +A20200006001 \
             +3002 +A20511111111 wake +A20711111111 wake +C2FF +00000000 wake +30{middle:02X}"
        );
        be(tag.name.to_owned(), tag, &frames);

        let Some(settings) = tag.settings else { continue };
        for (guard, reads) in GUARDED {
            let access = format!("{reads:02X} 05 00 00");
            let pages = [
                (settings, "04 00 00 08"),
                (settings + 1, &access),
                (settings + 2, "01 02 03 04"),
                (settings + 3, "AB CD 00 00"),
            ];
            let guarded = tag.with(&pages);
            be(
                format!("{}, {guard}", tag.name),
                &guarded,
                "wake +3006 +3008 wake +3A060A wake +A20611223344 +A20811223344 wake +1B09090909 wake +1B01020304 \
                 +3006 +3008 +A20811223344 +3A0609",
            );
        }
    }

    let find = |name: &str| tags.iter().find(|tag| tag.name == name).expect("it is in the list");
    let ntag = find("NTAG213");
    for (name, settings) in [
        ("shows its number", ["50 00 06 FF", "00 05 00 00"]),
        ("shows its counter", ["A0 00 07 FF", "10 05 00 00"]),
        ("shows both", ["F0 00 05 FF", "10 05 00 00"]),
    ] {
        let tag = ntag.with(&[(41, settings[0]), (42, settings[1])]);
        be(format!("NTAG213 that {name}"), &tag, "wake +3004 +3007 +3A0509 off wake +3004 +3902");
    }
    let limited = ntag.with(&[(41, "04 00 00 08"), (42, "83 05 00 00"), (43, "01 02 03 04")]);
    be(
        "NTAG213 that counts wrong passwords".into(),
        &limited,
        "wake +1B09090909 wake +1B09090909 wake +1B09090909 wake +1B01020304 +3008",
    );
    let mut full = ntag.with(&[(42, "10 05 00 00")]);
    full.file = full.file.replace("Counter 2: 0\n", "Counter 2: 16777215\n");
    be("NTAG213 with a full counter".into(), &full, "wake +3004 +3902 off wake +3004 +3902");
    let ev1 = find("Mifare Ultralight EV1 11");
    be("Mifare Ultralight EV1 11 that counts".into(), ev1, "wake +A500FEFFFF00 +3900 +A500010000AA +3900 +3E00");

    let sectors = find("NTAG I2C 2k");
    be(
        "NTAG I2C 2k in its other sectors".into(),
        sectors,
        "wake +C2FF +01000000 +3000 +30DC +30E0 +A20501020304 +3005 +C2FF +00000000 +3000 +C2FF +03000000 +C2FF \
         +07000000",
    );
    let plus = find("NTAG I2C Plus 2k");
    be(
        "NTAG I2C Plus 2k in its other sectors".into(),
        plus,
        "wake +C2FF +01000000 +3000 +3010 +A20501020304 +3005 +C2FF +00000000 +3000 +30EC",
    );
    cases
}

const KEY: [&str; 4] = ["42 52 45 41", "4B 4D 45 49", "46 59 4F 55", "43 41 4E 21"];
/// The same as a reader is given it.
const KEY_AS_TYPED: &str = "425245414B4D454946594F5543414E21";

/// Momentum's readers with its own cards.
fn readers(oracle: &mut Oracle, tags: &[Tag]) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut ask = |name: String, tag: &Tag, what: &str, with: &str| {
        let word = if what == "write" { quote(with.as_bytes()) } else { with.to_owned() };
        let question = format!("nfc-ultralight ultralight {what} {} {word}", quote(tag.file.as_bytes()));
        let Ok(heard) = oracle.ask::<Heard>(&question) else { return };
        let mut case = Case::new(name);
        tag.add_to(&mut case);
        case.add("asked", what);
        if what == "write" {
            add_changes(&mut case, "new", &tag.original, with);
        } else {
            case.add("secrets", with);
        }
        add_talk(&mut case, &heard.talk);
        case.add("outcome", &heard.outcome);
        if what == "write" {
            add_changes(&mut case, "after", &tag.file, heard.card.as_deref().expect("it had a card"));
        } else {
            add_changes(&mut case, "after", &tag.file, &heard.saved);
        }
        cases.push(case);
    };

    for tag in tags {
        // The long ones say nothing that the others do not, and an NTAG I2C is read a page at a time.
        if ["NTAG215", "NTAG216"].contains(&tag.name) || tag.name.starts_with("NTAG I2C") {
            continue;
        }
        ask(tag.name.to_owned(), tag, "read", "-");
    }
    let find = |name: &str| tags.iter().find(|tag| tag.name == name).expect("it is in the list");
    let ntag = find("NTAG213");
    let guarded = ntag.with(&[(41, "04 00 00 08"), (42, "80 05 00 00"), (43, "01 02 03 04"), (44, "AB CD 00 00")]);
    ask("NTAG213 with its password".into(), &guarded, "read", "01020304");
    ask("NTAG213 without its password".into(), &guarded, "read", "-");
    ask("NTAG213 with another password".into(), &guarded, "read", "09090909");

    let key = [44, 45, 46, 47].into_iter().zip(KEY).chain([(42, "08 00 00 00"), (43, "00 00 00 00")]);
    let locked = find("Mifare Ultralight C").with(&key.collect::<Vec<_>>());
    ask("Mifare Ultralight C with its key".into(), &locked, "read", KEY_AS_TYPED);
    ask("Mifare Ultralight C without its key".into(), &locked, "read", "-");
    let list = format!("{},{KEY_AS_TYPED}", "00".repeat(16));
    ask("Mifare Ultralight C with a list of keys".into(), &locked, "keys", &list);

    for name in ["Mifare Ultralight EV1 11", "Mifare Ultralight EV1 21", "NTAG213"] {
        let tag = find(name);
        let pages: Vec<_> = tag.user.clone().map(|at| (at, format!("5A {at:02X} 00 01"))).collect();
        let pages: Vec<_> = pages.iter().map(|(at, page)| (*at, page.as_str())).collect();
        ask(format!("{name}, written"), tag, "write", &tag.with(&pages).file);
    }
    let locked = ntag.with(&[(2, "00 48 20 00")]);
    ask("NTAG213 with a locked page, written".into(), &locked, "write", &ntag.file);
    cases
}

fn passwords(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for maker in ["amiibo", "xiaomi"] {
        for uid in ["04112233445566", "04FFEEDDCCBBAA", "04000000000000", "1D3C9A00FE5781"] {
            let Ok(Password { password }) = oracle.ask(&format!("nfc-ultralight password {maker} {uid}")) else {
                continue;
            };
            let mut case = Case::new(format!("{maker} {uid}"));
            case.add("password", password);
            cases.push(case);
        }
    }
    cases
}

const TYPE_4: &str = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: Type 4 Tag\nUID: 04 11 22 33 44 55 80\nATQA: \
                      03 44\nSAK: 20\nT0: 78\nTA(1): 80\nTB(1): 71\nTC(1): 00\n";

fn type_4_file(message: &[u8]) -> String {
    let mut file = format!("{TYPE_4}NDEF Data Size: {}\n", message.len());
    for line in message.chunks(16) {
        file.push_str("NDEF Data:");
        line.iter().for_each(|byte| write!(file, " {byte:02X}").expect("there is room"));
        file.push('\n');
    }
    file
}

fn type_4(oracle: &mut Oracle) -> Vec<Case> {
    let link = b"\xD1\x01\x0CU\x01flipper.net";
    let long: Vec<u8> = (0..700_u16).map(|at| at as u8 ^ (at >> 8) as u8).collect();
    let mut cases = Vec::new();

    // What an app sends, whole commands and no blocks.
    let mut be = |name: &str, message: &[u8], commands: &str| {
        let file = type_4_file(message);
        let question = format!("nfc-ultralight card {} {commands}", quote(file.as_bytes()));
        let Ok(heard) = oracle.ask::<Heard>(&question) else { return };
        let mut case = Case::new(name);
        case.add("file", quote(file.as_bytes()));
        case.add("asked", "commands");
        add_talk(&mut case, &heard.talk);
        cases.push(case);
    };
    const APPLICATION: &str = "00A4040007D276000085010100";
    const CONTAINER: &str = "00A4000C02E103";
    const MESSAGE: &str = "00A4000C02E104";
    be("a phone reads", link, &format!("{APPLICATION} {CONTAINER} 00B000000F {MESSAGE} 00B0000002 00B000020F"));
    be(
        "a phone writes",
        link,
        &format!("{APPLICATION} {MESSAGE} 00D60000020000 00D6000203D00000 00D60000020003 00B0000005"),
    );
    be(
        "what is not there",
        link,
        &format!(
            "{CONTAINER} 00B000000F 00A4040007D276000085010200 {APPLICATION} 00B000000F 00A4000C02E105 {CONTAINER} \
             00B0000F01 00B0000E05 00D6000001AA {MESSAGE} 00B0002001 00B0001008 00B0810010"
        ),
    );
    be(
        "other commands",
        link,
        &format!("9060000000 00CA000000 00A4 00A4040007D27600 {APPLICATION} 00A4000C023F00 {MESSAGE}"),
    );
    be("names of files", link, "00A4000C02E110 00A4020C02E104 00B0000003 00A4040007D276000085010000 00B0000003");
    be("up to the end", link, &format!("{APPLICATION} {MESSAGE} 00D607FC0401020304 00D607FD0401020304"));
    be("nothing in it", &[], &format!("{APPLICATION} {MESSAGE} 00B000000F 00B0000201"));

    let mut talk = |name: &str, card: Option<&[u8]>, what: &str, new: Option<&[u8]>, answers: &str| {
        let card = card.map(type_4_file);
        let new = new.map(type_4_file);
        let word = |file: &Option<String>| file.as_ref().map(|file| quote(file.as_bytes()));
        let words = [Some(word(&card).unwrap_or("-".into())), word(&new), Some(answers.to_owned())];
        let words: Vec<_> = words.into_iter().flatten().collect();
        let Ok(heard) = oracle.ask::<Heard>(&format!("nfc-ultralight type4 {what} {}", words.join(" "))) else {
            return;
        };
        let mut case = Case::new(name);
        if let Some(file) = &card {
            case.add("file", quote(file.as_bytes()));
        }
        case.add("asked", what);
        if let Some(file) = &new {
            case.add("new", quote(file.as_bytes()));
        }
        add_talk(&mut case, &heard.talk);
        case.add("outcome", &heard.outcome);
        let start = heard.saved.find("Device type: ").expect("every saved card says what it is");
        case.add("saved", quote(&bytes(&heard.saved[start..])));
        cases.push(case);
    };
    talk("a link is read", Some(link), "read", None, "");
    talk("a long message is read", Some(&long), "read", None, "");
    talk("no message is read", Some(&[]), "read", None, "");
    talk("a link is written", Some(&long), "write", Some(link), "");
    talk("a long message is written", Some(link), "write", Some(&long), "");
    let end = "04112233445566112233445512249100";
    let ntag = format!("0404023000110591AF 0404020102110591AF {end}");
    talk("an NTAG 424 DNA says what it is", None, "version", None, &ntag);
    let desfire = format!("0401010100180591AF 0401010104180591AF {end}");
    talk("a DESFire says what it is", None, "version", None, &desfire);

    // A DESFire that nobody formatted. Its answers follow from what it was told before, so they are found one by one.
    let new = type_4_file(link);
    let mut answers: Vec<String> = Vec::new();
    loop {
        let question = format!("nfc-ultralight type4 write - {} {}", quote(new.as_bytes()), answers.join(" "));
        let Ok(heard) = oracle.ask::<Heard>(&question) else { break };
        let asked: Vec<_> = heard.talk.iter().filter_map(|line| line.strip_prefix("reader ")).collect();
        if asked.len() <= answers.len() {
            break;
        }
        answers.push(a_desfire_says(&asked[..=answers.len()]));
    }
    let mut case = Case::new("a DESFire is made a Type 4 Tag");
    if let Ok(heard) =
        oracle.ask::<Heard>(&format!("nfc-ultralight type4 write - {} {}", quote(new.as_bytes()), answers.join(" ")))
    {
        case.add("asked", "write");
        case.add("new", quote(new.as_bytes()));
        add_talk(&mut case, &heard.talk);
        case.add("outcome", &heard.outcome);
        cases.push(case);
    }
    cases
}

/// What a new DESFire says to the last of these commands.
fn a_desfire_says(commands: &[&str]) -> String {
    let was_told = |start: &str| commands.iter().any(|command| command.starts_with(start));
    let (last, before) = commands.split_last().expect("it was asked");
    let is_second_part = || before.last().is_some_and(|command| command.starts_with("9060"));
    let answer = match last.get(..4).unwrap_or(last) {
        "9060" => "0401010100180591AF",
        "90AF" if is_second_part() => "0401010104180591AF",
        "90AF" => "04112233445566112233445512249100",
        "9064" => "009100",
        "905A" | "90CA" | "90CD" => "9100",
        "00A4" if last.starts_with("00A404") && !was_told("90CA") => "6A82",
        "00A4" if last.contains("E103") && !was_told("90CD00000901") => "6A82",
        "00A4" if last.contains("E104") && !was_told("90CD00000902") => "6A82",
        "00B0" => {
            let most = usize::from_str_radix(&last[8..], 16).expect("hex");
            let written = before.iter().find_map(|command| command.strip_prefix("00D600000F")).unwrap_or_default();
            return format!("{}9000", &written[..written.len().min(2 * most)]);
        }
        _ => "9000",
    };
    answer.to_owned()
}

/// One record as it is on a tag. The length has one byte.
fn record_of(flags: u8, kind: &[u8], payload: &[u8]) -> Vec<u8> {
    [&[flags, kind.len() as u8, payload.len() as u8], kind, payload].concat()
}

const WIFI: &[u8] = b"\x10\x0E\x00\x2F\x10\x26\x00\x01\x01\x10\x45\x00\x04Home\x10\x03\x00\x02\x00\x20\x10\x0F\x00\x02\
                      \x00\x08\x10\x27\x00\x0812345678\x10\x20\x00\x06\xFF\xFF\xFF\xFF\xFF\xFF";
const CONTACT: &[u8] =
    b"BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ana Souza\r\nTEL;TYPE=CELL:+5511999990000\r\nEMAIL:ana@example.\
                         org\r\nEND:VCARD\r\n";

fn messages(oracle: &mut Oracle) -> Vec<Case> {
    let link = record_of(0xD1, b"U", b"\x04example.org/a%20b");
    let bluetooth = b"\x08\x00\x66\x55\x44\x33\x22\x11";
    let named = b"\x1B\x00\x66\x55\x44\x33\x22\x11\x0B\x09Headphones\x04\x0D\x04\x04\x24";
    let title = [record_of(0x91, b"U", b"\x02example.org"), record_of(0x51, b"T", b"\x02enTitle")].concat();
    let several = [
        record_of(0x91, b"U", b"\x05+5511999990000"),
        record_of(0x11, b"U", b"\x06ana@example.org"),
        record_of(0x51, b"T", b"\x02enHello"),
    ]
    .concat();
    let broken = [record_of(0x91, b"U", b"\x01a.org"), record_of(0xD1, b"T", b"\x02enHello")].concat();
    let chunks = [record_of(0xB1, b"U", b"\x01exam"), record_of(0x56, b"", b"ple.org")].concat();
    let long = [&[0xC1, 1, 0, 0, 1, 0x2C][..], b"T\x02en", &[b'x'; 297]].concat();
    let with_name = [&[0xD9, 1, 4, 2][..], b"Uid\x03a.b"].concat();
    let direct: [(&str, Vec<u8>); 26] = [
        ("a link", link.clone()),
        ("a link without a prefix", record_of(0xD1, b"U", b"\x00https://example.org")),
        ("a link with a prefix that nobody knows", record_of(0xD1, b"U", b"\x63example.org")),
        ("a link with another start", record_of(0xD1, b"U", b"\x00geo:-23.55,-46.63")),
        ("a phone number", record_of(0xD1, b"U", b"\x05+5511999990000")),
        ("a mail address", record_of(0xD1, b"U", b"\x06ana@example.org")),
        ("a text", record_of(0xD1, b"T", b"\x02enHello")),
        ("a text in Brazilian Portuguese", record_of(0xD1, b"T", b"\x05pt-BRmundo")),
        ("a text in UTF-16", record_of(0xD1, b"T", b"\x82en\x00H\x00i")),
        ("a contact", record_of(0xD2, b"text/vcard", CONTACT)),
        ("a network", record_of(0xD2, b"application/vnd.wfa.wsc", WIFI)),
        // Without the part that says that the rest is a network.
        ("a network of another kind of phone", record_of(0xD2, b"application/vnd.wfa.wsc", &WIFI[4..])),
        ("a Bluetooth device", record_of(0xD2, b"application/vnd.bluetooth.ep.oob", bluetooth)),
        ("a Bluetooth device with a name", record_of(0xD2, b"application/vnd.bluetooth.ep.oob", named)),
        ("a poster", record_of(0xD1, b"Sp", &title)),
        ("several records", several),
        ("a second message inside", broken),
        ("a record in chunks", chunks),
        ("a long record", long),
        ("a record with a name", with_name),
        ("a kind that nobody knows", record_of(0xD1, b"Xy", b"abc")),
        ("a file", record_of(0xD2, b"text/plain", b"abc")),
        ("an Android app", record_of(0xD4, b"android.com:pkg", b"com.example.app")),
        ("a link of its own", record_of(0xD3, b"https://example.org", b"")),
        ("an empty record", record_of(0xD0, b"", b"")),
        ("a record that is cut", link[..12].to_vec()),
    ];
    let mut all: Vec<_> = Vec::new();
    for (name, message) in direct {
        all.push((name, "type 4", type_4_file(&message), vec![(0, message)]));
    }

    // The same link where each kind of card has it.
    let marked = [&[3, link.len() as u8][..], &link, &[0xFE]].concat();
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ");
    let locks = [&[1, 3, 0xA0, 0x10, 0x44][..], &marked].concat();
    let holes = [&[0, 0, 2, 1, 0xFF][..], &marked].concat();
    let two = [&marked[..marked.len() - 1], &marked].concat();
    for (name, model, start, data) in [
        ("on an NTAG213", "NTAG213", "E1 10 12 00", &marked),
        ("on an NTAG215 after its locks", "NTAG215", "E1 10 3E 00", &locks),
        ("on an NTAG216 after nothing and something", "NTAG216", "E1 10 6D 00", &holes),
        ("two on an NTAG213", "NTAG213", "E1 10 12 00", &two),
        ("on an NTAG I2C 1k", "NTAG I2C 1k", "E1 10 6D 00", &marked),
        ("on an NTAG213 that is not for messages", "NTAG213", "00 00 00 00", &marked),
        ("on an Ultralight", "Mifare Ultralight EV1 21", "E1 10 10 00", &marked),
    ] {
        let Ok(Blank { saved: mut file }) = oracle.ask(&format!("nfc blank {}", quote(model.as_bytes()))) else {
            continue;
        };
        set(&mut file, 3, start);
        let mut data = data.clone();
        data.resize(data.len().next_multiple_of(4), 0);
        for (at, page) in data.chunks(4).enumerate() {
            set(&mut file, 4 + at as u16, &hex(page));
        }
        let start = start.split(' ').map(|byte| u8::from_str_radix(byte, 16).expect("hex")).collect();
        all.push((name, "type 2", file, vec![(12, start), (16, data)]));
    }

    let padded = |data: &[u8]| {
        let mut data = data.to_vec();
        data.resize(data.len().next_multiple_of(16), 0);
        data
    };
    let directory = |blocks: usize, sectors: &[usize]| {
        let mut directory = vec![0; 16 * blocks];
        sectors.iter().for_each(|sector| directory[2 * sector..2 * sector + 2].copy_from_slice(&[3, 0xE1]));
        directory
    };
    let blocks = padded(&marked);
    // Sector 1 is of something else.
    let other = vec![0x55; 16];
    for (name, kind, memory) in [
        ("on a MIFARE Classic 1K", "1K", vec![(16, directory(2, &[1])), (64, blocks.clone())]),
        ("on a MIFARE Classic 1K in its last sector", "1K", vec![(16, directory(2, &[15])), (15 * 64, blocks.clone())]),
        (
            "on a MIFARE Classic 4K in sector 17",
            "4K",
            vec![(16, directory(2, &[])), (64, other.clone()), (1024, directory(3, &[1])), (17 * 64, blocks.clone())],
        ),
        (
            "on a MIFARE Classic 4K in sector 32",
            "4K",
            vec![(16, directory(2, &[])), (64, other.clone()), (1024, directory(3, &[16])), (128 * 16, blocks.clone())],
        ),
    ] {
        let count: usize = if kind == "1K" { 64 } else { 256 };
        let mut file = format!(
            "Filetype: Flipper NFC device\nVersion: 4\nDevice type: Mifare Classic\nUID: DE AD BE EF\nATQA: 00 04\nSAK: \
             08\nMifare Classic type: {kind}\nData format version: 2\n"
        );
        for at in 0..count {
            let is_last = if at < 128 { at % 4 == 3 } else { at % 16 == 15 };
            let mut block = [0; 16];
            if is_last {
                block =
                    [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x78, 0x77, 0x88, 0xC1, 0xB0, 0xB1, 0xB2, 0xB3, 0xB4, 0xB5];
            }
            for (start, data) in &memory {
                if let Some(data) = (at * 16).checked_sub(*start).and_then(|start| data.get(start..start + 16)) {
                    block.copy_from_slice(data);
                }
            }
            writeln!(file, "Block {at}: {}", hex(&block)).expect("there is room");
        }
        all.push((name, "classic", file, memory));
    }

    let mut memory = [&[0xE1, 0x40, 4, 1][..], &marked].concat();
    memory.resize(32, 0);
    let file = format!(
        "Filetype: Flipper NFC device\nVersion: 4\nDevice type: SLIX\nUID: E0 04 02 00 11 22 33 44\nDSFID: 01\nAFI: \
         02\nIC Reference: 03\nLock DSFID: false\nLock AFI: false\nBlock Count: 8\nBlock Size: 04\nData Content: \
         {}\nSecurity Status: {}\nCapabilities: Default\nPassword Privacy: 11 22 33 44\nPassword Destroy: 55 66 77 \
         88\nPassword EAS: 99 AA BB CC\nPrivacy Mode: false\nLock EAS: false\n",
        hex(&memory),
        hex(&[0; 8]),
    );
    all.push(("on a SLIX", "type 5", file, vec![(0, memory)]));

    let mut cases = Vec::new();
    for (name, kind, file, memory) in all {
        let Ok(found) = oracle.ask::<Found>(&format!("nfc-ultralight ndef {}", quote(file.as_bytes()))) else {
            continue;
        };
        let mut case = Case::new(name);
        case.add("type", kind);
        for (at, bytes) in memory {
            case.add("memory", format!("{at} {}", hex(&bytes).replace(' ', "")));
        }
        match found.has_message {
            true => case.add("text", quote(&bytes(&found.text))),
            false => case.add("text", "none"),
        }
        cases.push(case);
    }
    cases
}
