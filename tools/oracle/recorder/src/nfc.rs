// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::fmt::Write;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes, files_in, read};

pub const CAPTURES: &str = "applications/debug/unit_tests/resources/unit_tests/nfc";

/// Captures that say nothing that another one does not. They are asked, and not recorded.
const SAME_AS_ANOTHER: [&str; 3] = ["Ntag215", "Ntag216", "Slix_cap_default"];

/// Blank cards longer than this are asked, and not recorded: they only have more zeros.
const LONGEST_BLANK: usize = 5_000;

#[derive(Deserialize)]
pub struct Card {
    pub protocol: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    short_name: String,
    #[serde(default)]
    uid: String,
    #[serde(default)]
    pub saved: String,
    #[serde(default)]
    same_again: bool,
}

#[derive(Deserialize)]
struct Blanks {
    blanks: Vec<String>,
}

#[derive(Deserialize)]
struct Crc {
    crc: String,
}

#[derive(Deserialize)]
struct Login {
    nonce: Option<String>,
    reader: String,
    reader_parity: String,
    card: String,
    frame: String,
    frame_parity: String,
}

#[derive(Deserialize)]
struct Nonce {
    after: String,
    weak: bool,
}

#[derive(Deserialize)]
struct Access {
    a: Vec<String>,
    b: Vec<String>,
    value: bool,
}

#[derive(Deserialize)]
struct Version {
    name: String,
    pages: u32,
}

#[derive(Deserialize)]
struct Parsed {
    saved: Option<String>,
}

#[derive(Deserialize)]
struct Signed {
    session_key: String,
    read_mac: String,
    write_mac: String,
}

#[derive(Deserialize)]
struct Terms {
    longest: u32,
    wait: u32,
    rates: Vec<String>,
    address: bool,
    number: bool,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = captures(oracle);
    book.write("nfc/captures", cases);
    let cases = made_up_files(oracle);
    book.write("nfc/files", cases);
    let cases = blanks(oracle);
    book.write("nfc/blanks", cases);
    let cases = answers(oracle);
    book.write("nfc/answers", cases);
    let cases = crcs(oracle);
    book.write("nfc/crc", cases);
    let cases = logins(oracle);
    book.write("nfc/crypto1", cases);
    let cases = nonces(oracle);
    book.write("nfc/nonces", cases);
    let cases = access(oracle);
    book.write("nfc/access", cases);
    let cases = versions(oracle);
    book.write("nfc/versions", cases);
    let cases = signatures(oracle);
    book.write("nfc/felica", cases);
    let cases = terms(oracle);
    book.write("nfc/terms", cases);
    let cases = slix(oracle);
    book.write("nfc/slix", cases);
}

pub fn add_card(case: &mut Case, card: &Card) {
    let Some(protocol) = &card.protocol else {
        case.add("protocol", "none");
        return;
    };
    case.add("protocol", protocol);
    case.add("name", &card.name);
    if card.short_name != card.name {
        case.add("short_name", &card.short_name);
    }
    case.add("uid", &card.uid);
    let start = card.saved.find("Device type: ").expect("every saved card says what it is");
    case.add("saved", quote(&bytes(&card.saved[start..])));
    if !card.same_again {
        case.add("opened_again", "differs");
    }
}

fn open(oracle: &mut Oracle, text: &str) -> Option<Card> {
    oracle.ask(&format!("nfc file {}", quote(text.as_bytes()))).ok()
}

fn captures(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut slix = Vec::new();
    for path in files_in(&oracle.momentum(CAPTURES)) {
        let name = path.file_stem().expect("it has a name").to_string_lossy().into_owned();
        let text = read(&path);
        if !text.starts_with("Filetype: Flipper NFC device") {
            continue;
        }
        let Some(card) = open(oracle, &text) else { continue };
        if card.protocol.is_none() || !card.same_again {
            oracle.note(format!("{name} does not come out of its own file"));
        }
        if ["Slix_cap_default", "Slix_cap_missed"].contains(&name.as_str()) {
            slix.push(card.saved.clone());
        }
        if SAME_AS_ANOTHER.contains(&name.as_str()) {
            continue;
        }
        let mut case = Case::new(name);
        case.add("file", quote(text.as_bytes()));
        add_card(&mut case, &card);
        cases.push(case);
    }
    // Momentum's own test says so.
    if slix.len() != 2 || slix[0] != slix[1] {
        oracle.note("a SLIX without capabilities is not the default one".into());
    }
    cases
}

fn blanks(oracle: &mut Oracle) -> Vec<Case> {
    let Ok(Blanks { blanks }) = oracle.ask("nfc blanks") else { return Vec::new() };
    let mut cases = Vec::new();
    for name in blanks {
        let Ok(card) = oracle.ask::<Card>(&format!("nfc blank {}", quote(name.as_bytes()))) else { continue };
        if !card.same_again {
            oracle.note(format!("blank {name} does not come out of its own file"));
        }
        if card.saved.len() > LONGEST_BLANK {
            continue;
        }
        let mut case = Case::new(name);
        add_card(&mut case, &card);
        cases.push(case);
    }
    cases
}

pub const UID: &str = "04 11 22 33 44 55 80";
pub const CARD_A: &str = "ATQA: 03 44\nSAK: 20\nT0: 75\nTA(1): 77\nTB(1): 81\nTC(1): 02\nT1...Tk: 80\n";
const MADE_BY_NXP: &str = "01 01 01 00 18 05 04 01 01 02 01 11 05 04 11 22 33 44 55 80 00 11 22 33 44 01 21";
const MEMORY: &str = "Block Count: 4\nBlock Size: 04\nData Content: 00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F\n";

pub const EMV: &str = "Cardholder name: NOBODY/AT ALL\nApplication name: MADE UP\nApplication label: MADE UP DEBIT\nPAN \
                   length: 8\nPAN: 00 00 00 00 00 00 00 00\nAID length: 7\nAID: A0 00 00 00 03 10 10\nApplication \
                   interchange profile: 20 00\nCountry code: 00 76\nCurrency code: 09 86\nExpiration year: \
                   30\nExpiration month: 12\nExpiration day: 31\nEffective year: 25\nEffective month: 01\nEffective \
                   day: 01\nPIN try counter: 3\n";

const FELICA_STANDARD: &str = "Data format version: 2
Manufacture id: 01 01 02 03 04 05 06 07
Manufacture parameter: 01 20 00 00 00 00 00 00
IC Type: whatever
System found: 1
System 00: 0003
Area found: 2
Area 000: | Code 0000 | Services #000-#002 |
Area 001: | Code 1000 | Services #001-#002 |
Service found: 3
Service 000: | Code 008B |
Service 001: | Code 1008 |
Service 002: | Code 100F |
Public blocks read: 2
Block 0000: | Service code 008B | Block index 00 | Data: 00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F |
Block 0001: | Service code 100F | Block index 01 | Data: 10 11 12 13 14 15 16 17 18 19 1A 1B 1C 1D 1E 1F |
";

fn made_up_files(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut add = |name: &str, version: u32, kind: &str, uid: &str, rest: &str| {
        let text = format!("Filetype: Flipper NFC device\nVersion: {version}\nDevice type: {kind}\nUID: {uid}\n{rest}");
        let Some(card) = open(oracle, &text) else { return };
        let mut case = Case::new(name);
        case.add("file", quote(text.as_bytes()));
        add_card(&mut case, &card);
        cases.push(case);
    };

    let four = "DE AD BE EF";
    add("ISO14443-3A", 4, "ISO14443-3A", four, "ATQA: 00 04\nSAK: 08\n");
    let ten = "04 01 02 03 04 05 06 07 08 09";
    add("ISO14443-3A with 10 bytes", 4, "ISO14443-3A", ten, "ATQA: 00 84\nSAK: 00\n");
    add("ISO14443-3A with 5 bytes", 4, "ISO14443-3A", "04 01 02 03 04", "ATQA: 00 04\nSAK: 08\n");
    add("version 1", 1, "UID", four, "ATQA: 04 00\nSAK: 08\n");
    add("version 2 has the ATQA the other way round", 2, "UID", four, "ATQA: 04 00\nSAK: 08\n");
    add("version 3", 3, "UID", four, "ATQA: 00 04\nSAK: 08\n");
    add("a version that is not there yet", 5, "ISO14443-3A", four, "ATQA: 00 04\nSAK: 08\n");
    add("a protocol that nobody knows", 4, "Some card", four, "ATQA: 00 04\nSAK: 08\n");
    let card_b = "Application data: 01 02 03 04\nProtocol info: 80 71 85\n";
    add("ISO14443-3B", 4, "ISO14443-3B", "11 22 33 44", card_b);
    add("ISO14443-4B", 4, "ISO14443-4B", "11 22 33 44", card_b);
    add("ISO14443-4A", 4, "ISO14443-4A", UID, CARD_A);
    add("ISO14443-4A without an ATS", 4, "ISO14443-4A", UID, "ATQA: 03 44\nSAK: 20\n");
    let promised = CARD_A.replace("TB(1): 81\n", "");
    add("ISO14443-4A without a byte that T0 promises", 4, "ISO14443-4A", UID, &promised);

    let iso15693 = "E0 16 24 11 22 33 44 55";
    let info = "DSFID: 01\nAFI: 02\nIC Reference: 03\n";
    let locked = "Lock DSFID: true\nLock AFI: false\n";
    let rest = format!("{info}{locked}{MEMORY}Security Status: 01 00 01 00\n");
    add("ISO15693-3", 4, "ISO15693-3", iso15693, &rest);
    add("ISO15693-3 without memory", 4, "ISO15693-3", iso15693, "DSFID: 01\n");
    // The first byte has the locks of DSFID and AFI. The others are the blocks.
    let rest = format!("{info}{MEMORY}Security Status: 03 01 00 01 00\n");
    add("ISO15693-3 of version 3, with locked blocks", 3, "ISO15693", iso15693, &rest);
    let slix = "E0 04 02 00 11 22 33 44";
    let passwords = "Capabilities: AcceptAllPasswords\nPassword Privacy: 11 22 33 44\nPassword Destroy: 55 66 77 \
                     88\nPassword EAS: 99 AA BB CC\nPrivacy Mode: true\nLock EAS: true\n";
    let rest = format!("{info}{locked}{MEMORY}Security Status: 01 00 01 00\n{passwords}");
    add("SLIX with passwords", 4, "SLIX", slix, &rest);
    add("SLIX with a capability that nobody knows", 4, "SLIX", slix, &format!("{locked}Capabilities: Whatever\n"));

    let classic = "ATQA: 00 04\nSAK: 09\nMifare Classic type: MINI\nData format version: 2\n";
    let blocks = mini(&[]);
    add("Mifare Classic", 4, "Mifare Classic", four, &format!("{classic}{blocks}"));
    let holes = mini(&[
        (5, "?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ??"),
        (6, "00 01 02 03 ?? ?? 06 07 08 09 0A 0B 0C 0D 0E 0F"),
        (7, "A0 A1 A2 A3 A4 A5 78 77 88 C1 ?? ?? ?? ?? ?? ??"),
        (11, "?? ?? ?? ?? ?? ?? 78 77 88 C1 B0 B1 B2 B3 B4 B5"),
        (15, "?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ??"),
        (19, "A0 A1 A2 ?? A4 A5 78 77 88 C1 B0 B1 B2 B3 B4 B5"),
    ]);
    add("Mifare Classic with unknown blocks and keys", 4, "Mifare Classic", four, &format!("{classic}{holes}"));
    let first = classic.replace("00 04", "04 00").replace("version: 2", "version: 1");
    add("Mifare Classic of version 2", 2, "Mifare Classic", four, &format!("{first}{blocks}"));
    let rest = format!("{classic}{blocks}");
    add("Mifare Classic whose UID is not the one in block 0", 4, "Mifare Classic", "11 22 33 44", &rest);
    let half: String = blocks.lines().take(12).flat_map(|line| [line, "\n"]).collect();
    add("Mifare Classic with too few blocks", 4, "Mifare Classic", four, &format!("{classic}{half}"));

    let version = format!("PICC Version: 04 {MADE_BY_NXP}\n");
    let plus = format!("{CARD_A}{version}Card Type: Mifare Plus EV1\nSecurity Level: SL3\nMemory Size: 2K\n");
    add("Mifare Plus", 4, "Mifare Plus", UID, &plus);
    let odd = plus.replace("Plus EV1", "Plus Z").replace("SL3", "SL9").replace("2K", "3K");
    add("Mifare Plus with words that nobody knows", 4, "Mifare Plus", UID, &odd);
    add(
        "NTAG 4xx",
        4,
        "NTAG4xx",
        UID,
        &format!("{CARD_A}PICC Version: 04 04 02 30 00 11 05 {} 00\n", &MADE_BY_NXP[18..]),
    );

    let free = "PICC Free Memory: 7424\n";
    let applications = "Application Count: 2\nApplication IDs: 01 02 03 F4 84 40\n";
    let rest = [
        &format!("{CARD_A}{version}{free}"),
        &desfire_keys("PICC", 1),
        applications,
        &desfire_keys("Application 010203", 2),
        &desfire_files("Application 010203"),
        &desfire_keys("Application f48440", 1),
    ];
    add("Mifare DESFire", 4, "Mifare DESFire", UID, &rest.concat());
    for keys in [1, 0] {
        let rest = format!("{CARD_A}{version}{}Application Count: 0\n", desfire_keys("PICC", keys));
        add(&format!("Mifare DESFire without applications, with {keys} keys"), 4, "Mifare DESFire", UID, &rest);
    }

    let mut rest = String::from("ST25TB Type: 512AT\n");
    for i in 0..16 {
        let _ = writeln!(rest, "Block {i}: {i:02X} {:02X} {:02X} {:02X}", i + 1, i + 2, i + 3);
    }
    rest.push_str("System OTP Block: FF FF FF FF\n");
    add("ST25TB", 4, "ST25TB", "D0 02 11 22 33 44 55 66", &rest);

    let ndef = format!(
        "{CARD_A}NDEF Data Size: 20\nNDEF Data: {}\nNDEF Data: {}\n",
        "D1 01 10 55 04 65 78 61 6D 70 6C 65 2E 6F 72 67", "2F 6F 78 69"
    );
    add("Type 4 Tag", 4, "Type 4 Tag", UID, &ndef);
    add("Type 4 Tag that is empty", 4, "Type 4 Tag", UID, &format!("{CARD_A}NDEF Data Size: 0\n"));
    add("EMV", 4, "EMV", UID, &format!("{CARD_A}{EMV}"));
    add("FeliCa Standard", 4, "FeliCa", "01 01 02 03 04 05 06 07", FELICA_STANDARD);

    let pages = |count: u32| {
        let page = |i: u32| format!("Page {i}: {i:02X} {:02X} {:02X} {:02X}\n", i + 1, i + 2, i + 3);
        (0..count).map(page).collect::<String>()
    };
    let start = format!(
        "ATQA: 00 44\nSAK: 00\nData format version: 2\nNTAG/Ultralight type: Mifare Ultralight 11\nSignature: \
         {}\nMifare version: 00 04 03 01 01 00 0B 03\nCounter 0: 0\nTearing 0: BD\nCounter 1: 5\nTearing 1: \
         BD\nCounter 2: 16777215\nTearing 2: 00\nPages total: 20\nPages read: 16\n",
        ["00"; 32].join(" ")
    );
    let rest = format!("{start}{}Failed authentication attempts: 2\n", pages(20));
    add("Ultralight with pages that were not read", 4, "NTAG/Ultralight", UID, &rest);
    let rest = format!("{start}{}", pages(16));
    add("Ultralight with too few pages", 4, "NTAG/Ultralight", UID, &rest);
    cases
}

/// The 20 blocks of a MIFARE Classic Mini, with some of them another way.
fn mini(others: &[(usize, &str)]) -> String {
    let mut text = String::new();
    for i in 0..20 {
        let _ = write!(text, "Block {i}: ");
        if let Some((_, other)) = others.iter().find(|(at, _)| *at == i) {
            text.push_str(other);
        } else if i == 0 {
            text.push_str("DE AD BE EF 22 08 04 00 62 63 64 65 66 67 68 69");
        } else if i % 4 == 3 {
            text.push_str("A0 A1 A2 A3 A4 A5 78 77 88 C1 B0 B1 B2 B3 B4 B5");
        } else {
            let block: Vec<String> = (0..16).map(|j| format!("{:02X}", (i * 16 + j) % 256)).collect();
            text.push_str(&block.join(" "));
        }
        text.push('\n');
    }
    text
}

fn desfire_keys(of: &str, count: usize) -> String {
    let mut text = format!(
        "{of} Change Key ID: 00\n{of} Config Changeable: true\n{of} Free Create Delete: false\n{of} Free Directory \
         List: true\n{of} Key Changeable: true\n{of} Flags: 00\n{of} Max Keys: {count:02X}\n"
    );
    for i in 0..count {
        let _ = writeln!(text, "{of} Key {i} Version: 1{i}");
    }
    text
}

/// One file of each type.
fn desfire_files(of: &str) -> String {
    let files: [(&str, &[&str], &str); 6] = [
        ("00", &["Size: 8"], "01 02 03 04 05 06 07 08"),
        ("01", &["Size: 4"], ""),
        ("02", &["Hi Limit: 1000", "Lo Limit: 0", "Limited Credit Value: 5", "Limited Credit Enabled: true"], "2A"),
        ("03", &["Size: 4", "Max: 3", "Cur: 2"], "01 02 03 04 05 06 07 08"),
        ("04", &["Size: 4", "Max: 3", "Cur: 1"], "01 02 03 04"),
        ("05", &["Key Option: 02", "Key Version: 01", "Counter Limit: 100"], ""),
    ];
    let mut text = format!("{of} File IDs: 01 02 03 04 05 0A\n");
    for (id, (kind, fields, data)) in [1, 2, 3, 4, 5, 10].into_iter().zip(files) {
        let rights = if kind == "01" { "12 34 56 78" } else { "00 E0" };
        let _ = write!(
            text,
            "{of} File {id} Type: {kind}\n{of} File {id} Communication Settings: 03\n{of} File {id} Access Rights: \
             {rights}\n"
        );
        for field in fields {
            let _ = writeln!(text, "{of} File {id} {field}");
        }
        if !data.is_empty() {
            let _ = writeln!(text, "{of} File {id}: {data}");
        }
    }
    text
}

/// What a card says when it is asked, and what is kept of it.
fn answers(oracle: &mut Oracle) -> Vec<Case> {
    const ANSWERS: &[(&str, &[&str])] = &[
        (
            "ats",
            &["067577810280", "0675778102", "0578807100", "0278", "01", "051233", "04105566", "0A7577810280C1052F2F"],
        ),
        (
            "iso15693_system_info",
            &[
                "000F81DCD049080104E0013D030301",
                "000081DCD049080104E0",
                "000481DCD049080104E0FF00",
                "000481DCD049080104E0001F",
                "000281DCD049080104E03D",
                "000F81DCD049080104E0013D0303",
                "010F",
            ],
        ),
        ("desfire_key_settings", &["0F01", "0901", "1F8E", "F043", "0F"]),
        (
            "desfire_file_settings",
            &[
                "000000E0200000",
                "01033412200000",
                "020300E000000000E80300000500000001",
                "030100E0200000050000020000",
                "040100E0200000050000050000",
                "050000E00201",
                "052000E0020100000064",
                "052000E000010064",
                // Two more access rights after the size, with their number before them.
                "008000E02000000211223344",
                "060000E0200000",
                "000000E020",
            ],
        ),
    ];
    let mut cases = Vec::new();
    for (kind, answers) in ANSWERS {
        for answer in *answers {
            let Ok(parsed) = oracle.ask::<Parsed>(&format!("nfc parse {kind} {answer}")) else { continue };
            let mut case = Case::new(format!("{kind} {answer}"));
            case.add("saved", parsed.saved.map_or("none".into(), |saved| quote(&bytes(&saved))));
            cases.push(case);
        }
    }
    cases
}

fn crcs(oracle: &mut Oracle) -> Vec<Case> {
    let all: String = (0..=255).map(|byte| format!("{byte:02X}")).collect();
    let mut cases = Vec::new();
    for kind in ["iso14443a", "iso14443b", "iso13239", "picopass", "felica"] {
        for data in ["00", "0000", "000000", "6000", "050000", "26012B", "0600FFFF0100", &all] {
            let Ok(Crc { crc }) = oracle.ask(&format!("nfc crc {kind} {data}")) else { continue };
            let mut case = Case::new(format!("{kind} {data}"));
            case.add("crc", crc);
            cases.push(case);
        }
    }
    cases
}

fn logins(oracle: &mut Oracle) -> Vec<Case> {
    const LOGINS: [&str; 5] = [
        "FFFFFFFFFFFF 9C599B32 82A4166C EFEA1CDA 3000",
        "A0A1A2A3A4A5 DEADBEEF 01200145 00000000 300426EE",
        "000000000000 00000000 00000000 00000000 00000000000000000000000000000000",
        "123456789ABC 11223344 AABBCCDD 55667788 A00458CD",
        "B0B1B2B3B4B5 04A1B2C3 F1913CC3 FFFFFFFF 000102030405060708090A0B0C0D0E0F3BCD",
    ];
    let mut cases = Vec::new();
    for nested in ["", " nested"] {
        for login in LOGINS {
            let Ok(heard) = oracle.ask::<Login>(&format!("nfc crypto1 {login}{nested}")) else { continue };
            let mut case = Case::new(format!("{login}{nested}"));
            if let Some(nonce) = heard.nonce {
                case.add("nonce", nonce);
            }
            case.add("reader", heard.reader);
            case.add("reader_parity", heard.reader_parity);
            case.add("card", heard.card);
            case.add("frame", heard.frame);
            case.add("frame_parity", heard.frame_parity);
            cases.push(case);
        }
    }
    cases
}

fn nonces(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for nonce in ["82A4166C", "01200145", "00000000", "FFFFFFFF", "11223344"] {
        let mut case = Case::new(nonce);
        for steps in [1, 32, 64, 96] {
            let Ok(Nonce { after, weak }) = oracle.ask(&format!("nfc nonce {nonce} {steps}")) else { continue };
            if steps == 1 {
                case.add("weak", weak);
            }
            case.add(&format!("after_{steps}"), after);
        }
        cases.push(case);
    }
    cases
}

/// The access bits of a sector. Each of its four places has three of them, C1 C2 C3.
fn access_bits(places: [u8; 4]) -> String {
    let row = |bit: u8| (0..4).fold(0, |row, place| row | (places[place] >> bit & 1) << place);
    let (c1, c2, c3) = (row(2), row(1), row(0));
    let bytes = [(c2 ^ 0xF) << 4 | (c1 ^ 0xF), c1 << 4 | (c3 ^ 0xF), c3 << 4 | c2];
    bytes.map(|byte| format!("{byte:02X}")).concat()
}

fn access(oracle: &mut Oracle) -> Vec<Case> {
    let same = (0..8).map(|c| (format!("{c:03b}"), access_bits([c; 4])));
    let mixed = [("000 001 010 011".to_owned(), access_bits([0, 1, 2, 3]))];
    let mut cases = Vec::new();
    for (name, bits) in same.chain(mixed) {
        // In a sector of 16 blocks, each of the first three places is for 5 of them.
        let blocks: &[u32] = if name.len() > 3 { &[4, 5, 6, 7, 128, 132, 133, 142, 143] } else { &[0, 4, 7] };
        for block in blocks {
            let Ok(may) = oracle.ask::<Access>(&format!("nfc access {block} {bits}")) else { continue };
            let mut case = Case::new(format!("{name} block {block}"));
            case.add("bits", &bits);
            case.add("a", may.a.join(" "));
            case.add("b", may.b.join(" "));
            if may.value {
                case.add("value", true);
            }
            cases.push(case);
        }
    }
    cases
}

fn versions(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for version in [
        "0004030101000B03",
        "0004030201000B03",
        "0004030101000E03",
        "0004040201000F03",
        "0004040201001103",
        "0004040201001303",
        "0004040502011303",
        "0004040502011503",
        "0004040502021303",
        "0004040502021503",
        "0004040502031303",
        "0004040101000B03",
        "0004030101000003",
        "0000000000000000",
        "000404020100FF03",
    ] {
        let Ok(card) = oracle.ask::<Version>(&format!("nfc version {version}")) else { continue };
        let mut case = Case::new(version);
        case.add("name", card.name);
        case.add("pages", card.pages);
        cases.push(case);
    }
    cases
}

fn signatures(oracle: &mut Oracle) -> Vec<Case> {
    let keys = ["00000000000000000000000000000000", "00112233445566778899AABBCCDDEEFF"];
    let challenge = "0F1E2D3C4B5A69788796A5B4C3D2E1F0";
    let block = "000102030405060708090A0B0C0D0E0F";
    let mut cases = Vec::new();
    for key in keys {
        for (counter, blocks) in [("000000", "00"), ("FFFF01", "05"), ("010000", "0082"), ("010000", "010284")] {
            let data = block.repeat(blocks.len() / 2);
            let question = format!("{key} {challenge} {counter} {blocks} {data}");
            let Ok(signed) = oracle.ask::<Signed>(&format!("nfc felica {question}")) else { continue };
            let mut case = Case::new(question);
            case.add("session_key", signed.session_key);
            case.add("read_mac", signed.read_mac);
            case.add("write_mac", signed.write_mac);
            cases.push(case);
        }
    }
    cases
}

fn terms(oracle: &mut Oracle) -> Vec<Case> {
    const ANSWERS: &[(&str, &[&str])] = &[
        (
            "ats",
            &[
                // Nothing at all, then only the longest frame, and then each other thing alone.
                "01",
                "0200",
                "0204",
                "0205",
                "0206",
                "0207",
                "0208",
                "020C",
                "020D",
                "020F",
                "031500",
                "031580",
                "031511",
                "031502",
                "031540",
                "0315F7",
                "031533",
                "03250F",
                "032500",
                "0325E0",
                "0325F0",
                "034501",
                "034502",
                "034503",
                "03150F",
                "067577810280",
            ],
        ),
        (
            "atqb",
            &[
                "000000", "008171", "808171", "118151", "028150", "408150", "F78152", "338153", "0F8152", "0001E1",
                "0051F0", "0061F1", "007142", "00C142", "00D142", "00F142",
            ],
        ),
    ];
    let mut cases = Vec::new();
    for (kind, answers) in ANSWERS {
        for answer in *answers {
            let Ok(terms) = oracle.ask::<Terms>(&format!("nfc terms {kind} {answer}")) else { continue };
            let mut case = Case::new(format!("{kind} {answer}"));
            case.add("longest", terms.longest);
            case.add("wait", terms.wait);
            case.add("rates", terms.rates.join(" "));
            case.add("address", terms.address);
            case.add("number", terms.number);
            cases.push(case);
        }
    }
    cases
}

fn slix(oracle: &mut Oracle) -> Vec<Case> {
    let models: BTreeMap<String, Vec<String>> = oracle.ask("nfc slix").unwrap_or_default();
    models
        .into_iter()
        .map(|(model, features)| {
            let mut case = Case::new(model);
            case.add("features", features.join(" "));
            case
        })
        .collect()
}
