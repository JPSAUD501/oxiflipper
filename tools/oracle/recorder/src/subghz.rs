// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use oxiflipper_golden::{Case, pack_pulses, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes, files_in, read, words};

pub const CAPTURES: &str = "applications/debug/unit_tests/resources/unit_tests/subghz";

/// A long capture of many remotes, and how many messages Momentum's own test expects in it.
const MANY_REMOTES: (&str, usize) = ("test_random_raw", 328);

/// How many other ways to count a file can ask for with `CounterMode` (`subghz_scene_signal_settings.c`).
const COUNTER_MODES: [(&str, u32); 4] = [("Nice FloR-S", 2), ("CAME Atomo", 3), ("Alutech AT-4N", 2), ("KeeLoq", 6)];

/// What "Counter Incr." in the radio settings offers (`subghz_scene_radio_settings.c`), the first three to everyone and
/// the others in debug mode.
const COUNTER_STEPS: [i32; 17] = [1, 2, 3, 4, 5, 10, 50, 65535, -2147483647, 0, -1, -2, -3, -4, -5, -10, -50];

/// Enough for each `CounterMode` to start again.
const PRESSES: usize = 7;

#[derive(Deserialize)]
struct Protocols {
    protocols: Vec<Protocol>,
}

#[derive(Deserialize)]
struct Protocol {
    protocol: String,
    r#type: String,
    flags: Vec<String>,
    filters: Vec<String>,
    can_be_sent: bool,
}

#[derive(Deserialize)]
struct Keys {
    keys: Vec<Key>,
}

#[derive(Deserialize)]
struct Key {
    name: String,
    learning: u32,
    key: String,
}

#[derive(Deserialize)]
struct KeeLoq {
    encrypted: String,
    decrypted: String,
    normal: String,
    secure: String,
    magic_xor_1: String,
    faac: String,
    magic_serial_1: String,
    magic_serial_2: String,
    magic_serial_3: String,
}

#[derive(Deserialize)]
pub struct Heard {
    pub heard: Vec<Message>,
}

#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct Message {
    protocol: String,
    pulse: usize,
    brief: Option<String>,
    pub text: String,
    pub file: String,
}

#[derive(Deserialize)]
struct Shown {
    status: i32,
    #[serde(default)]
    text: String,
    saved: String,
}

#[derive(Deserialize)]
struct Opened {
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
pub struct Encoded {
    opened: Opened,
    #[serde(default)]
    pub status: i32,
    #[serde(default)]
    pub pulses: Vec<i32>,
    #[serde(default)]
    after: String,
    #[serde(default = "yes")]
    has_buttons: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
pub struct Created {
    made: bool,
    pub file: String,
}

#[derive(Deserialize)]
struct ByHand {
    made: Vec<Created>,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let protocols: Protocols = oracle.ask("subghz protocols").expect("the table has no troubles");
    book.write("subghz/protocols", protocols.protocols.iter().map(describe).collect());

    let keys: Keys = oracle.ask("subghz keys").expect("the keys have no troubles");
    let mut cases = Vec::new();
    for key in &keys.keys {
        let mut case = Case::new(&key.name);
        case.add("learning", key.learning);
        case.add("key", &key.key);
        cases.push(case);
    }
    book.write("subghz/keys", cases);
    book.write("subghz/keeloq", keeloq(oracle));

    let mut captures = captures(oracle);
    replay(oracle, &protocols.protocols, &mut captures);
    let mut remotes = remotes(oracle, &keys.keys);
    // What only a capture shows, and is sent too.
    for (name, message) in &captures.messages {
        let sendable = protocols.protocols.iter().any(|protocol| {
            protocol.protocol == message.protocol && protocol.can_be_sent && protocol.r#type != "bin_raw"
        });
        if sendable && !remotes.iter().any(|(_, file)| protocol_of(file) == message.protocol) {
            remotes.push((name.clone(), message.file.clone()));
        }
    }
    for protocol in &protocols.protocols {
        let is_recorded = if protocol.can_be_sent {
            remotes.iter().any(|(_, file)| protocol_of(file) == protocol.protocol)
        } else {
            captures.messages.iter().any(|(_, message)| message.protocol == protocol.protocol)
        };
        // These two have files of their own: see subghz_raw.rs.
        let is_raw = matches!(protocol.protocol.as_str(), "RAW" | "BinRAW");
        if !is_recorded && !is_raw {
            oracle.note(format!("nothing is recorded of {}", protocol.protocol));
        }
    }
    book.write("subghz/captures", captures.cases);
    book.write("subghz/encode", encode(oracle, &remotes));
    book.write("subghz/presses", presses(oracle, &protocols.protocols, &remotes));
    book.write("subghz/files", files(oracle));
}

fn describe(protocol: &Protocol) -> Case {
    let mut case = Case::new(&protocol.protocol);
    case.add("type", &protocol.r#type);
    case.add("flags", protocol.flags.join(" "));
    if !protocol.filters.is_empty() {
        case.add("filters", protocol.filters.join(" "));
    }
    case
}

fn keeloq(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for (data, key, seed) in [
        ("00000000", "0000000000000000", "00000000"),
        ("FFFFFFFF", "FFFFFFFFFFFFFFFF", "FFFFFFFF"),
        ("00000001", "0000000000000000", "00000000"),
        ("00000000", "0000000000000001", "80000000"),
        // Published with the cipher: it encrypts to E44F4CDF.
        ("F741E2DB", "5CEC6701B79FD949", "00000000"),
        ("21234567", "1A2B3C4D5E6F7081", "89ABCDEF"),
        ("F7654321", "8192A3B4C5D6E7F8", "01020304"),
        ("0F1E2D3C", "0123456789ABCDEF", "DEADBEEF"),
        ("A5A5A5A5", "FEDCBA9876543210", "5A5A5A5A"),
    ] {
        let Ok(answer) = oracle.ask::<KeeLoq>(&format!("subghz keeloq {data} {key} {seed}")) else { continue };
        let mut case = Case::new(format!("{data} {key} {seed}"));
        case.add("encrypted", answer.encrypted);
        case.add("decrypted", answer.decrypted);
        case.add("normal", answer.normal);
        case.add("secure", answer.secure);
        case.add("magic_xor_1", answer.magic_xor_1);
        case.add("faac", answer.faac);
        case.add("magic_serial_1", answer.magic_serial_1);
        case.add("magic_serial_2", answer.magic_serial_2);
        case.add("magic_serial_3", answer.magic_serial_3);
        cases.push(case);
    }
    cases
}

fn hear(oracle: &mut Oracle, pulses: &[i32]) -> Option<Vec<Message>> {
    oracle.ask(&format!("subghz decode all {}", words(pulses))).ok().map(|heard: Heard| heard.heard)
}

/// The pulses of a raw `.sub` file, as Momentum plays it: one that is longer than a second becomes 100 microseconds.
pub fn raw_pulses(file: &str) -> Vec<i32> {
    file.lines()
        .filter_map(|line| line.strip_prefix("RAW_Data:"))
        .flat_map(|line| line.split([' ', ',']))
        .filter_map(|number| number.parse::<i32>().ok())
        .map(|pulse| if pulse.abs() > 1_000_000 { 100 * pulse.signum() } else { pulse })
        .collect()
}

/// Momentum has no capture of X10 and cannot send it, so these are made from the description in its `x10.c`.
fn x10(messages: &[u32]) -> Vec<i32> {
    let mut pulses = Vec::new();
    for message in messages {
        pulses.extend([9600, -4800]);
        for bit in (0..32).rev() {
            pulses.extend([600, if message >> bit & 1 == 1 { -1800 } else { -600 }]);
        }
        pulses.extend([600, -43200]);
    }
    pulses
}

struct Captures {
    cases: Vec<Case>,
    messages: Vec<(String, Message)>,
}

/// The shortest piece that still says the same is kept of each message, and at most two messages of each capture.
fn captures(oracle: &mut Oracle) -> Captures {
    let mut captures = Captures { cases: Vec::new(), messages: Vec::new() };
    let mut seen = BTreeSet::new();
    let mut signals: Vec<(String, Vec<i32>)> = files_in(&oracle.momentum(CAPTURES))
        .iter()
        .map(|path| {
            let name = path.file_stem().and_then(|name| name.to_str()).expect("the names are plain");
            (name.to_owned(), raw_pulses(&read(path)))
        })
        .collect();
    // The first and the last button, and those of a dimmer.
    signals.push(("made-up X10".to_owned(), x10(&[0x609F_00FF, 0x24DB_7887])));
    signals.push(("made-up X10 dimmer".to_owned(), x10(&[0x609F_9867, 0x609F_8877])));
    for (name, pulses) in signals {
        if pulses.is_empty() {
            continue;
        }
        let Some(heard) = hear(oracle, &pulses) else { continue };
        if name == MANY_REMOTES.0 {
            if heard.len() != MANY_REMOTES.1 {
                oracle.note(format!(
                    "{name} has {} messages, and Momentum's test says {}",
                    heard.len(),
                    MANY_REMOTES.1
                ));
            }
            continue;
        }

        let mut kept = 0;
        for message in heard {
            if kept == 2 || !seen.insert(what_it_says(&message.file)) {
                continue;
            }
            let Some(piece) = shortest(oracle, &pulses[..=message.pulse], &message) else {
                oracle.note(format!("{name}: a message is only heard after another one"));
                continue;
            };
            kept += 1;
            let mut case = Case::new(format!("{name} {kept}"));
            case.add("pulses", pack_pulses(piece));
            add_message(&mut case, &message);
            captures.cases.push(case);
            captures.messages.push((format!("{name} {kept}"), message));
        }
    }
    captures
}

/// A remote that always says the same has to be heard as itself when Momentum sends what it saved of it.
fn replay(oracle: &mut Oracle, protocols: &[Protocol], captures: &mut Captures) {
    for (case, (name, message)) in captures.cases.iter_mut().zip(&captures.messages) {
        let is_sent = protocols.iter().any(|protocol| {
            protocol.protocol == message.protocol && protocol.r#type == "static" && protocol.can_be_sent
        });
        if !is_sent {
            continue;
        }
        let Ok(encoded) = oracle.ask::<Encoded>(&format!("subghz encode {}", quote(&bytes(&message.file)))) else {
            continue;
        };
        let heard = hear(oracle, &encoded.pulses).unwrap_or_default();
        if !heard.iter().any(|heard| what_it_says(&heard.file) == what_it_says(&message.file)) {
            oracle.note(format!("{name} is not sent as it was heard"));
            let replayed = heard.first().map_or("nothing".to_owned(), |heard| quote(&bytes(body(&heard.file))));
            case.add("replayed", replayed);
        }
    }
}

/// The message ends with these pulses. Gives the least of them that is enough for it.
fn shortest<'a>(oracle: &mut Oracle, pulses: &'a [i32], message: &Message) -> Option<&'a [i32]> {
    let mut size = 32;
    loop {
        let piece = &pulses[pulses.len().saturating_sub(size)..];
        let heard = hear(oracle, piece)?;
        if let [only] = heard.as_slice()
            && only.file == message.file
            && only.text == message.text
        {
            return Some(piece);
        }
        if piece.len() == pulses.len() {
            return None;
        }
        size += size / 8;
    }
}

fn add_message(case: &mut Case, message: &Message) {
    if let Some(brief) = &message.brief {
        case.add("brief", quote(&bytes(brief)));
    }
    case.add("text", quote(&bytes(&message.text)));
    case.add("file", quote(&bytes(body(&message.file))));
}

/// What comes before is the same in all the files that the recorder asks for.
pub fn body(file: &str) -> &str {
    &file[file.find("Protocol: ").expect("every file has a protocol")..]
}

/// The file without the length of a pulse, which is measured and never twice the same.
fn what_it_says(file: &str) -> String {
    body(file).lines().filter(|line| !line.starts_with("TE: ") && !line.starts_with("Guard_time: ")).collect()
}

fn protocol_of(file: &str) -> &str {
    body(file).lines().next().and_then(|line| line.strip_prefix("Protocol: ")).unwrap_or_default()
}

const HEADER: &str = "Filetype: Flipper SubGhz Key File\nVersion: 1\nFrequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\n";

/// The files of Momentum, and those of remotes that we make up.
fn remotes(oracle: &mut Oracle, keys: &[Key]) -> Vec<(String, String)> {
    let known: BTreeSet<String> = oracle
        .ask("subghz protocols")
        .map(|table: Protocols| table.protocols.into_iter().map(|protocol| protocol.protocol).collect())
        .unwrap_or_default();
    let mut remotes = Vec::new();
    for path in files_in(&oracle.momentum(CAPTURES)) {
        let file = read(&path);
        if file.contains("Flipper SubGhz Key File") && known.contains(protocol_of(&file)) {
            let name = path.file_stem().and_then(|name| name.to_str()).expect("the names are plain");
            remotes.push((name.to_owned(), file));
        }
    }

    const SERIAL: &str = "0x1A34567 0x2";
    let mut wanted = Vec::new();
    for key in keys {
        match key.learning {
            // Momentum finds out how these work when it hears one, so it cannot make one up.
            0 => {}
            5 => wanted.push(format!("\"Faac SLH\" 0x1A345678 0x6 0x41 0x89ABCDEF {}", key.name)),
            _ if key.name == "BFT" => wanted.push(format!("KeeLoq {SERIAL} 0x41 0x1A34567 {}", key.name)),
            _ => wanted.push(format!("KeeLoq {SERIAL} 0x41 0 {}", key.name)),
        }
    }
    for counter in ["0xFFFE", "0xFFFF"] {
        wanted.push(format!("KeeLoq {SERIAL} {counter} 0 Test_Simple"));
    }
    wanted.push(format!("KeeLoq {SERIAL} 0x41 0 AN-Motors"));
    wanted.push(format!("KeeLoq {SERIAL} 0x41 0 HCS101"));
    // The button is one that the remotes of that protocol have, or the keys of the Flipper would not lead to another.
    for (protocol, serial_and_button, makers) in [
        ("Star Line", "0x1A3456 0x2", ["Test_Simple", "Test_Normal"].as_slice()),
        ("Nice FloR-S", "0x1A34567 0x2", &["flor", "one"]),
        ("Alutech AT-4N", "0x1A345678 0x44", &[""]),
        ("CAME Atomo", "0x1A345678 0x2", &[""]),
        ("Somfy Telis", "0x1A3456 0x2", &[""]),
        ("Security+ 2.0", "0x1A345678 0x68", &[""]),
        ("Phoenix_V2", "0x1A345678 0x2", &[""]),
    ] {
        for maker in makers {
            for counter in ["0x41", "0xFFFF"] {
                wanted.push(format!("\"{protocol}\" {serial_and_button} {counter} 0 \"{maker}\""));
            }
        }
    }
    for question in wanted {
        let Ok(created) = oracle.ask::<Created>(&format!("subghz create {question}")) else { continue };
        if created.made {
            remotes.push((format!("new {}", question.replace('"', "")), created.file));
        } else {
            oracle.note(format!("no new remote: {question}"));
        }
    }

    // One protocol can have more than one line there, and some only differ in the frequency.
    let by_hand: ByHand = oracle.ask("subghz by-hand 1514968753").expect("it has no troubles");
    let mut bodies = BTreeSet::new();
    let mut counts = BTreeMap::new();
    for Created { made, file } in by_hand.made {
        if !made {
            oracle.note(format!("not made by hand: {file}"));
        } else if bodies.insert(body(&file).to_owned()) {
            let count = counts.entry(protocol_of(&file).to_owned()).or_insert(0);
            *count += 1;
            remotes.push((format!("by hand {} {count}", protocol_of(&file)), file));
        }
    }

    // Momentum hears these, and has no way to make one. So they are made from its own functions.
    type KeyOfOne = fn(&str, KeeLoq) -> String;
    let itself: KeyOfOne = |key, _| key.to_owned();
    let backwards: KeyOfOne = |key, _| format!("{:016X}", hex(key).swap_bytes());
    let normal: KeyOfOne = |_, answer| answer.normal;
    for (name, protocol, maker, key_of_one) in [
        ("KeeLoq of Test_Serial_2", "KeeLoq", "Test_Serial_2", (|_, answer| answer.magic_serial_2) as KeyOfOne),
        ("KeeLoq of Test_Serial_3", "KeeLoq", "Test_Serial_3", |_, answer| answer.magic_serial_3),
        ("KeeLoq of Test_Any that learns as 1", "KeeLoq", "Test_Any", itself),
        ("KeeLoq of Test_Any that learns as 1, with the key backwards", "KeeLoq", "Test_Any", backwards),
        ("KeeLoq of Test_Any that learns as 2", "KeeLoq", "Test_Any", normal),
        ("KeeLoq of Test_Any that learns as 3", "KeeLoq", "Test_Any", |_, answer| answer.secure),
        ("KeeLoq of Test_Any that learns as 4", "KeeLoq", "Test_Any", |_, answer| answer.magic_xor_1),
        ("Star Line of Test_Any that learns as 1", "Star Line", "Test_Any", itself),
        ("Star Line of Test_Any that learns as 2", "Star Line", "Test_Any", normal),
    ] {
        let key = keys.iter().find(|key| key.name == maker).expect("it is in the list");
        let (fixed, plain): (u32, u32) =
            if protocol == "KeeLoq" { (0x21A3_4567, 0x2167_0041) } else { (0x021A_3456, 0x0256_0041) };
        let mut ask = |data: u32, key: &str| {
            oracle.ask::<KeeLoq>(&format!("subghz keeloq {data:08X} {key} 00000000")).expect("it has no troubles")
        };
        let own = key_of_one(&key.key, ask(fixed, &key.key));
        let hop = hex(&ask(plain, &own).encrypted);
        let code = (u64::from(fixed) << 32 | hop).reverse_bits();
        remotes.push((name.to_owned(), key_file(protocol, 64, code) + &format!("Manufacture: {maker}\n")));
    }
    let key = keys.iter().find(|key| key.name == "Kingates_Stylo4k").expect("it is in the list");
    let fixed: u64 = 0x001C_9037_F0C8_0000;
    let from_the_end = fixed.reverse_bits() >> (64 - 53);
    let serial = (from_the_end >> 5 & 0xFFFF_0000 | from_the_end & 0xFFFF) as u32;
    let plain = ((from_the_end >> 17 & 0xF) as u32) << 28 | 0xC << 24 | (serial & 0xFF) << 16 | 0x41;
    let hop: KeeLoq =
        oracle.ask(&format!("subghz keeloq {plain:08X} {} 00000000", key.key)).expect("it has no troubles");
    let hop = u64::from((hex(&hop.encrypted) as u32).reverse_bits()) << 4;
    remotes.push((
        "KingGates Stylo4k".to_owned(),
        key_file("KingGates Stylo4k", 89, fixed) + &format!("Data: {}\n", spaced(hop)),
    ));

    // Momentum has no capture of these, or none with this field.
    for (name, protocol, bits, key, rest) in [
        ("made-up Cham_Code of 7 bits", "Cham_Code", 7, 0x35, ""),
        ("made-up Cham_Code of 8 bits", "Cham_Code", 8, 0xA9, ""),
        ("made-up Cham_Code of 9 bits", "Cham_Code", 9, 0x135, ""),
        ("made-up CAME of 12 bits", "CAME", 12, 0xA35, ""),
        ("made-up CAME of 18 bits", "CAME", 18, 0x2_C1A5, ""),
        ("made-up CAME of 25 bits", "CAME", 25, 0x15A_C3E1, ""),
        ("made-up CAME of 42 bits", "CAME", 42, 0x2A5_1C3E_9D17, ""),
        ("made-up Dooya with channels", "Dooya", 40, 0xA1_B2C3_1533, ""),
        ("made-up Elplast", "Elplast", 18, 0x1_A346, ""),
        ("made-up Holtek_HT12X with a button", "Holtek_HT12X", 12, 0xA5E, "TE: 210\n"),
        ("made-up Holtek_HT12X that is a CAME at first", "Holtek_HT12X", 12, 0xA5E, "TE: 320\n"),
        ("made-up Honeywell with a low battery", "Honeywell", 48, 0x5A3C_1012_001A, ""),
        // The last 16 bits are a checksum. Channel 2 has a polynomial of its own.
        ("made-up Honeywell Sec on channel 8", "Honeywell Sec", 64, 0xFFFE_8123_4580_8B86, ""),
        ("made-up Honeywell Sec on channel 2", "Honeywell Sec", 64, 0xFFFE_2A12_3404_A970, ""),
        ("made-up Intertechno_V3 with a brightness", "Intertechno_V3", 36, 0x5_A3C9_6D5B, ""),
        ("made-up Magellan that saw something move", "Magellan", 32, 0x4430_84D7, ""),
        ("made-up Marantec with a wrong check", "Marantec", 49, 0x1_3005_A3C4_6B00, ""),
        ("made-up Nero Radio of 56 bits", "Nero Radio", 56, 0x5A_3C96_0B1D_2E4F, ""),
        ("made-up Nero Radio of 57 bits", "Nero Radio", 57, 0x15A_3C96_0B1D_2E4F, ""),
        ("made-up Nice FLO of 12 bits", "Nice FLO", 12, 0x5A3, ""),
        ("made-up Princeton with its Guard_time", "Princeton", 24, 0x95_D5D4, "TE: 400\nGuard_time: 20\n"),
        ("made-up Princeton with a button of 8 bits", "Princeton", 24, 0x5A_3C0C, "TE: 357\n"),
        ("made-up Roger that ends with 20", "Roger", 28, 0x5A3_C120, ""),
        ("made-up Roger that ends with 23", "Roger", 28, 0x5A3_C223, ""),
        ("made-up SMC5326 with two buttons", "SMC5326", 25, 0x59_C798, "TE: 300\n"),
        // The seed 89ABCDEF and the counter 43 are in the code, and its file does not have to know them.
        ("made-up Faac SLH of a master remote", "Faac SLH", 64, 0x520F_5744_7566_4300, "Seed: 00 00 00 00\n"),
        ("made-up Faac SLH without its seed", "Faac SLH", 64, 0xA345_6786_DBEA_9D64, "Seed: 00 00 00 00\n"),
    ] {
        remotes.push((name.to_owned(), key_file(protocol, bits, key) + rest));
    }

    for (protocol, modes) in COUNTER_MODES {
        let file = one_of(&remotes, protocol).expect("we made one").to_owned();
        for mode in 1..=modes {
            remotes.push((format!("{protocol} with CounterMode {mode}"), with_mode(&file, mode)));
        }
    }
    remotes
}

/// The file of a remote of this protocol, and if we can one that we made, because its counter is low and its keys are ours.
fn one_of<'a>(remotes: &'a [(String, String)], protocol: &str) -> Option<&'a str> {
    remotes
        .iter()
        .filter(|(_, file)| protocol_of(file) == protocol)
        .min_by_key(|(name, _)| !name.starts_with("new "))
        .map(|(_, file)| file.as_str())
}

fn with_mode(file: &str, mode: u32) -> String {
    format!("{file}CounterMode: {mode}\n")
}

fn hex(text: &str) -> u64 {
    u64::from_str_radix(text, 16).expect("the oracle writes hex")
}

fn spaced(code: u64) -> String {
    code.to_be_bytes().map(|byte| format!("{byte:02X}")).join(" ")
}

fn key_file(protocol: &str, bits: u32, key: u64) -> String {
    format!("{HEADER}Protocol: {protocol}\nBit: {bits}\nKey: {}\n", spaced(key))
}

fn encode(oracle: &mut Oracle, remotes: &[(String, String)]) -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, file) in remotes {
        let question = format!("subghz encode {}", quote(&bytes(file)));
        let Ok(encoded) = oracle.ask::<Encoded>(&question) else { continue };
        let mut case = Case::new(name);
        case.add("file", quote(&bytes(body(file))));
        if encoded.status != 0 {
            case.add("status", status(encoded.status));
            cases.push(case);
            continue;
        }

        let signal = Signal::of(&encoded.pulses);
        if !signal.before.is_empty() {
            case.add("before", pack_pulses(signal.before));
        }
        case.add("round", pack_pulses(signal.round));
        case.add("rounds", signal.rounds);
        if !signal.end.is_empty() {
            case.add("end", pack_pulses(signal.end));
        }
        case.add("text", quote(&bytes(&encoded.opened.text)));
        if encoded.after != *file {
            case.add("after", quote(&bytes(body(&encoded.after))));
        }

        match hear(oracle, &encoded.pulses).as_deref() {
            Some([message, others @ ..]) => {
                add_heard(&mut case, message, &encoded.after);
                let mut protocols = BTreeSet::from([protocol_of(&message.file)]);
                for other in others {
                    if protocols.insert(protocol_of(&other.file)) {
                        case.add("heard_later", quote(&bytes(body(&other.file))));
                    }
                }
                case.add("heard_at_percent", ranges(&percents(oracle, &encoded.pulses, message)));
            }
            Some([]) => case.add("heard", "nothing"),
            None => {}
        }

        // Another key of the Flipper is another button of the remote.
        for (number, key) in [(1, "up"), (2, "down"), (3, "left"), (4, "right")] {
            if let Ok(pressed) = oracle.ask::<Encoded>(&format!("{question} {number}"))
                && pressed.has_buttons
                && pressed.status == 0
                && pressed.after != encoded.after
            {
                case.add(key, quote(&bytes(body(&pressed.after))));
            }
        }
        cases.push(case);
    }
    cases
}

/// How one remote of each protocol goes on from press to press, for all that a person can choose.
fn presses(oracle: &mut Oracle, protocols: &[Protocol], remotes: &[(String, String)]) -> Vec<Case> {
    let mut cases = Vec::new();
    for protocol in protocols {
        let Some(file) = one_of(remotes, &protocol.protocol) else { continue };
        let mut case = Case::new(&protocol.protocol);
        case.add("file", quote(&bytes(body(file))));

        let counter = read_out(oracle, file, "Cnt:");
        let moves = press(oracle, file, 0, 1).is_some_and(|after| read_out(oracle, &after, "Cnt:") != counter);
        if let Some(counter) = counter.filter(|_| moves) {
            case.add("counter", counter);
            for step in COUNTER_STEPS {
                case.add(&format!("step {step}"), counters(oracle, file, 0, step));
            }
            let modes =
                COUNTER_MODES.iter().find(|(name, _)| *name == protocol.protocol).map_or(0, |(_, modes)| *modes);
            for mode in 1..=modes {
                case.add(&format!("mode {mode}"), counters(oracle, &with_mode(file, mode), 0, 1));
            }
        }
        let is_teaching = press(oracle, file, 1, 1).is_some_and(|after| {
            read_out(oracle, &after, "Btn:").is_none() && read_out(oracle, &after, "Cnt:").is_some()
        });
        if is_teaching {
            for step in COUNTER_STEPS {
                case.add(&format!("up {step}"), counters(oracle, file, 1, step));
            }
        }
        let has_buttons = add_buttons(oracle, &mut case, file);
        if moves || has_buttons {
            cases.push(case);
        }
    }
    cases
}

fn counters(oracle: &mut Oracle, file: &str, key: u32, step: i32) -> String {
    let mut file = file.to_owned();
    let mut counters = Vec::new();
    for _ in 0..PRESSES {
        file = press(oracle, &file, key, step).expect("it was sent before");
        counters.push(read_out(oracle, &file, "Cnt:").expect("it was shown before"));
    }
    counters.join(" ")
}

/// Which button Up, Down, Left and Right make of the one that the remote has, and of each that comes out of that.
fn add_buttons(oracle: &mut Oracle, case: &mut Case, file: &str) -> bool {
    let mut found: Vec<(String, String)> =
        read_out(oracle, file, "Btn:").map(|button| (button, file.to_owned())).into_iter().collect();
    let mut next = 0;
    while let Some((button, file)) = found.get(next).cloned() {
        next += 1;
        let mut buttons = Vec::new();
        for key in 1..=4 {
            let after = press(oracle, &file, key, 1);
            let other = after.and_then(|after| read_out(oracle, &after, "Btn:").map(|other| (other, after)));
            buttons.push(other.as_ref().map_or("-".to_owned(), |(other, _)| other.clone()));
            found.extend(other.filter(|(other, _)| found.iter().all(|(known, _)| known != other)));
        }
        if buttons.iter().all(|other| other == "-") {
            return false;
        }
        case.add(&format!("button {button}"), buttons.join(" "));
    }
    !found.is_empty()
}

/// The file after a key was pressed, or none when only OK sends this remote.
fn press(oracle: &mut Oracle, file: &str, key: u32, step: i32) -> Option<String> {
    let question = format!("subghz encode {} {key} {step}", quote(&bytes(file)));
    let encoded: Encoded = oracle.ask(&question).ok()?;
    (encoded.has_buttons && encoded.status == 0).then_some(encoded.after)
}

/// The word after a label, in what a person reads of this file.
fn read_out(oracle: &mut Oracle, file: &str, label: &str) -> Option<String> {
    let shown: Shown = oracle.ask(&format!("subghz show {}", quote(&bytes(file)))).ok()?;
    let (_, rest) = shown.text.split_once(label)?;
    rest.split_whitespace().next().map(str::to_owned)
}

fn add_heard(case: &mut Case, message: &Message, sent: &str) {
    case.add("heard_text", quote(&bytes(&message.text)));
    // A file can have more than what is heard, such as the name of who made the remote.
    let heard = body(&message.file);
    if !heard.lines().all(|line| sent.lines().any(|other| other == line)) {
        case.add("heard", quote(&bytes(heard)));
    }
}

/// How much faster or slower a remote can be, and still be heard as the same.
fn percents(oracle: &mut Oracle, pulses: &[i32], message: &Message) -> Vec<i32> {
    (60..=140)
        .step_by(4)
        .filter(|percent| {
            let stretched: Vec<i32> =
                pulses.iter().map(|pulse| (pulse * percent / 100).clamp(-999_999, 999_999)).collect();
            hear(oracle, &stretched).is_some_and(|heard| {
                heard.first().is_some_and(|first| what_it_says(&first.file) == what_it_says(&message.file))
            })
        })
        .collect()
}

/// `84-108 116` for 84, 88 ... 108 and 116.
fn ranges(percents: &[i32]) -> String {
    let mut ranges: Vec<(i32, i32)> = Vec::new();
    for percent in percents {
        match ranges.last_mut() {
            Some((_, last)) if *last + 4 == *percent => *last = *percent,
            _ => ranges.push((*percent, *percent)),
        }
    }
    let texts: Vec<String> = ranges
        .iter()
        .map(|(first, last)| if first == last { first.to_string() } else { format!("{first}-{last}") })
        .collect();
    texts.join(" ")
}

/// A remote says the same again and again. What it sends is `before`, `rounds` times `round`, and `end`.
pub struct Signal<'a> {
    before: &'a [i32],
    pub round: &'a [i32],
    pub rounds: usize,
    end: &'a [i32],
}

impl<'a> Signal<'a> {
    pub fn of(pulses: &'a [i32]) -> Self {
        let count = pulses.len();
        for size in (2..=count / 2).step_by(2) {
            // The last pulse can be shorter, because nothing comes after it.
            let same = (size..count - 1).rev().take_while(|i| pulses[*i] == pulses[*i - size]).count();
            let covered = same + size + 1;
            if same >= size && covered > count / 2 {
                let start = count - covered;
                let rounds = covered / size;
                let whole = start + rounds * size;
                // When only the last pulse is not as before, it does not belong to a whole round.
                let last = whole == count && pulses[count - 1] != pulses[count - 1 - size];
                let rounds = if last { rounds - 1 } else { rounds };
                let whole = start + rounds * size;
                return Self {
                    before: &pulses[..start],
                    round: &pulses[start..start + size],
                    rounds,
                    end: &pulses[whole..],
                };
            }
        }
        Self { before: &[], round: pulses, rounds: 1, end: &[] }
    }
}

pub fn status(number: i32) -> String {
    let name = match number {
        0 => "ok",
        -1 => "error",
        -7 => "no Bit",
        -8 => "no Key",
        -9 => "no TE",
        -10 => "something else is missing",
        -11 => "wrong Bit",
        -12 => "nothing to send",
        other => return other.to_string(),
    };
    name.to_owned()
}

fn files(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, rest) in [
        ("as it should be", "Protocol: Princeton\nBit: 24\nKey: 00 00 00 00 00 95 D5 D4\nTE: 400\n"),
        (
            "with the silence after it",
            "Protocol: Princeton\nBit: 24\nKey: 00 00 00 00 00 95 D5 D4\nTE: 400\nGuard_time: 20\n",
        ),
        ("without the length of a pulse", "Protocol: Princeton\nBit: 24\nKey: 00 00 00 00 00 95 D5 D4\n"),
        ("without how many bits", "Protocol: Princeton\nKey: 00 00 00 00 00 95 D5 D4\nTE: 400\n"),
        ("another number of bits", "Protocol: Princeton\nBit: 23\nKey: 00 00 00 00 00 95 D5 D4\nTE: 400\n"),
        ("more bits in the key than it says", "Protocol: Princeton\nBit: 24\nKey: 00 00 00 00 FF 95 D5 D4\nTE: 400\n"),
        ("too little key", "Protocol: Princeton\nBit: 24\nKey: 95 D5 D4\nTE: 400\n"),
        ("a key in lower case", "Protocol: Princeton\nBit: 24\nKey: 00 00 00 00 00 95 d5 d4\nTE: 400\n"),
        ("the lines in another order", "Protocol: Princeton\nTE: 400\nKey: 00 00 00 00 00 95 D5 D4\nBit: 24\n"),
        ("12 bits", "Protocol: CAME\nBit: 12\nKey: 00 00 00 00 00 00 0B 7F\n"),
        ("24 bits of the same protocol", "Protocol: CAME\nBit: 24\nKey: 00 00 00 00 00 AB CB 7F\n"),
        ("a number of bits that CAME does not have", "Protocol: CAME\nBit: 13\nKey: 00 00 00 00 00 00 0B 7F\n"),
        ("a maker that nobody knows", "Protocol: KeeLoq\nBit: 64\nKey: C2 9E 5D 1B 0C 47 A8 F3\nManufacture: Nobody\n"),
        ("half of the message", "Protocol: Security+ 2.0\nBit: 62\nKey: 00 00 3D 29 0F B9 BE EE\n"),
    ] {
        let file = format!("{HEADER}{rest}");
        let Ok(shown) = oracle.ask::<Shown>(&format!("subghz show {}", quote(file.as_bytes()))) else { continue };
        let mut case = Case::new(name);
        case.add("file", quote(rest.as_bytes()));
        case.add("status", status(shown.status));
        if shown.status == 0 {
            case.add("text", quote(&bytes(&shown.text)));
            if body(&shown.saved) != rest {
                case.add("saved", quote(&bytes(body(&shown.saved))));
            }
        }
        cases.push(case);
    }
    cases
}
