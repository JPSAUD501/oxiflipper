// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum says about the cards of transport companies and others. All of the cards are made up here, from what its
//! parsers look at, because Momentum has no captures of them.

use std::fmt::Write;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes, nfc_describe::describe, read};

#[derive(Deserialize)]
struct Found {
    is_known: bool,
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
struct Blank {
    saved: String,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let mut cards = Cards { oracle, cases: Vec::new(), base: String::new() };
    all_in_one(&mut cards);
    sonicare(&mut cards);
    trt(&mut cards);
    ventra(&mut cards);
    clipper(&mut cards);
    itso(&mut cards);
    myki(&mut cards);
    opal(&mut cards);
    mykey(&mut cards);
    arcade(&mut cards);
    let cases = cards.cases;
    book.write("nfc-cards/cards", cases);
    let cases = names(oracle);
    book.write("nfc-cards/names", cases);
}

/// The cards that were asked about. Each plugin has one that is recorded whole, and of those after it only the lines that
/// are different.
struct Cards<'a> {
    oracle: &'a mut Oracle,
    cases: Vec<Case>,
    base: String,
}

impl Cards<'_> {
    fn blank(&mut self, name: &str) -> String {
        let blank: Blank = self.oracle.ask(&format!("nfc blank {}", quote(name.as_bytes()))).expect("it is offered");
        blank.saved.split_inclusive('\n').filter(|line| !line.starts_with('#')).collect()
    }

    fn first(&mut self, plugin: &str, name: &str, file: String) {
        let mut case = Case::new(format!("{plugin}: {name}"));
        case.add("file", quote(file.as_bytes()));
        self.hear(plugin, case, &file);
        self.base = file;
    }

    fn ask(&mut self, plugin: &str, name: &str, lines: &[String]) {
        let mut file = self.base.clone();
        let mut case = Case::new(format!("{plugin}: {name}"));
        for line in lines {
            if put(&mut file, line) {
                case.add("with", line);
            }
        }
        self.hear(plugin, case, &file);
    }

    fn hear(&mut self, plugin: &str, mut case: Case, file: &str) {
        let described = describe(self.oracle, file);
        let text = described.iter().find(|description| description.plugin == plugin);
        case.add("text", text.map_or_else(|| "none".to_owned(), |found| quote(&bytes(&found.text))));
        self.cases.push(case);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

fn page(at: usize, bytes: [u8; 4]) -> String {
    format!("Page {at}: {}", hex(&bytes))
}

/// Writes over the line with the same key, and says whether that changed anything.
fn put(file: &mut String, line: &str) -> bool {
    let (key, _) = line.split_once(": ").expect("a line has a key");
    let start = file.find(&format!("\n{key}: ")).unwrap_or_else(|| panic!("there is no {key}")) + 1;
    let end = start + file[start..].find('\n').expect("a line ends");
    let is_other = file[start..end] != *line;
    file.replace_range(start..end, line);
    is_other
}

const ULTRALIGHT: &str = "Mifare Ultralight EV1 11";

fn all_in_one(cards: &mut Cards) {
    let mut file = cards.blank(ULTRALIGHT);
    for line in [page(4, [0x45, 0xD9, 0xB8, 0x17]), page(5, [0xA2, 0xA4, 0xBA, 0]), page(8, [12, 34, 56, 78])] {
        put(&mut file, &line);
    }
    put(&mut file, &page(9, [90, 7, 0, 0]));
    cards.first("all_in_one", "a type A", file);
    cards.ask("all_in_one", "a type D", &[page(5, [0xA2, 0xA4, 0xBD, 0])]);
    cards.ask("all_in_one", "a type 2, whose rides nobody knows", &[page(5, [0xA2, 0xA4, 0xB2, 0])]);
    cards.ask("all_in_one", "a type that nobody knows", &[page(5, [0xA2, 0xA4, 0xB7, 0])]);
    cards.ask("all_in_one", "the highest number", &[page(4, [0x45, 0xD9, 0xBF, 0xFF]), page(5, [0xFF, 0xFF, 0xFA, 0])]);
    cards.ask("all_in_one", "another ticket", &[page(4, [0x45, 0xD8, 0xB8, 0x17])]);
}

fn sonicare(cards: &mut Cards) {
    let mut file = cards.blank("NTAG213");
    let mut message = b"\x03\x25\xD1\x01\x21U\x02philips.com/nfcbrushheadtap\xFE".to_vec();
    message.resize(36, 0);
    for (at, piece) in message.chunks(4).enumerate() {
        put(&mut file, &page(4 + at, piece.try_into().expect("a page")));
    }
    put(&mut file, &page(34, [0x30, 0, 0, 0]));
    put(&mut file, &page(36, [0x39, 0x30, 0, 0]));
    cards.first("sonicare", "a white one", file);
    cards.ask("sonicare", "a new one of another color", &[page(34, [0x31, 0, 0, 0]), page(36, [0; 4])]);
    cards.ask("sonicare", "the longest time", &[page(36, [0xFF, 0xFF, 2, 0])]);
    cards.ask("sonicare", "a tag with another address", &[page(9, *b"rush")]);
}

fn trt(cards: &mut Cards) {
    let sold = |year: u32, month: u32, day: u32, hour: u32, minute: u32| {
        year << 20 | month << 16 | day << 11 | hour << 6 | minute
    };
    let whole = |sold: u32| page(9, (sold << 5).to_be_bytes());
    let copy = |at, sold: u32| page(at, ((sold & 0xF_FFFF) << 9).to_be_bytes());
    let first = sold(24, 5, 17, 8, 45);
    let mut file = cards.blank(ULTRALIGHT);
    for line in [page(8, [0, 0, 1, 0xF4]), whole(first), copy(11, first), page(12, [2, 0, 0, 0])] {
        put(&mut file, &line);
    }
    cards.first("trt", "sold once", file);
    let second = sold(31, 12, 31, 23, 59);
    cards.ask(
        "trt",
        "sold again",
        &[whole(second), page(12, [1, 0, 0, 0]), copy(13, second), page(14, [2, 0, 0, 0]), page(8, [9, 9, 0xFF, 0xFF])],
    );
    cards.ask("trt", "two times that are not the same", &[copy(11, second)]);
    cards.ask("trt", "never sold", &[page(12, [0; 4])]);
}

/// One of the two places of a Ventra that are written by turns.
#[derive(Clone, Copy)]
struct Entry {
    is_ride: bool,
    /// Days before the ticket expires, and minutes of that day.
    at: (u8, u16),
    sequence: u8,
    end: (u8, u16),
    active: u8,
    place: u16,
    line: u8,
}

impl Entry {
    fn pages(self, at: usize) -> [String; 3] {
        let [low, high] = (self.at.1 << 5 | if self.is_ride { 6 } else { 1 }).to_le_bytes();
        let [first, second, third, _] = (u32::from(self.sequence) | u32::from(self.end.1) << 7).to_le_bytes();
        let [place_low, place_high] = self.place.to_le_bytes();
        [
            page(at, [low, high, self.at.0, 0]),
            page(at + 1, [first, second, third, self.active]),
            page(at + 2, [self.end.0, place_low, place_high, self.line]),
        ]
    }
}

/// The clock of the oracle says 2023-11-14 22:13:20.
fn ventra(cards: &mut Cards) {
    const NEVER: Entry = Entry { is_ride: false, at: (0, 0), sequence: 0, end: (0, 0), active: 0, place: 0, line: 0 };
    let expires = |year: u16, month: u16, day: u16| ((year - 2000) << 9 | month << 5 | day).to_le_bytes();
    let product = |code: u8, [low, high]: [u8; 2]| [page(4, [0x0A, 4, 0, low]), page(5, [high, 0, code, 0])];
    let bought = Entry { at: (90, 600), sequence: 1, end: (0, 0), place: 0x0A1B, ..NEVER };
    let in_february = expires(2024, 2, 12);

    let mut file = cards.blank(ULTRALIGHT);
    let machine = page(7, [0x1B, 0x0A, 0, 0]);
    for line in product(2, in_february).into_iter().chain([machine]).chain(bought.pages(8)) {
        put(&mut file, &line);
    }
    cards.first("ventra", "a new ticket", file);

    let mut ask = |name: &str, code: u8, expires: [u8; 2], punched: u8, first: Entry, second: Entry| {
        let mut lines = product(code, expires).to_vec();
        lines.push(page(3, [punched, 0, 0, 0]));
        lines.extend(first.pages(8));
        lines.extend(second.pages(12));
        cards.ask("ventra", name, &lines);
    };
    let train = Entry { is_ride: true, at: (90, 1300), sequence: 2, active: 0, place: 0x4F2C, line: 1, ..NEVER };
    let bus = Entry { at: (90, 1330), sequence: 3, active: 30, place: 1234, line: 2, ..train };
    ask("one ride by train", 2, in_february, 0x02, bought, train);
    ask("a second ride by bus, over the sale", 2, in_february, 0x06, bus, train);
    ask("all rides used", 2, in_february, 0x0E, bus, Entry { sequence: 4, active: 35, ..train });
    ask("all rides used, and held up again", 0x1F, in_february, 0x7E, bus, Entry { sequence: 4, active: 35, ..train });
    ask("a ride that is over", 2, in_february, 0x02, bought, Entry { at: (90, 1100), ..train });
    ask("punched as nobody knows", 2, in_february, 0x05, bought, train);
    ask("a ticket that expired", 2, expires(2023, 11, 14), 0x00, bought, NEVER);
    ask("an end after midnight", 2, in_february, 0x02, bought, Entry { at: (90, 1439), ..train });
    ask("a line that nobody knows", 2, in_february, 0x02, bought, Entry { line: 9, ..train });
    ask("a new day pass", 3, in_february, 0x00, bought, NEVER);
    let day = Entry { end: (89, 1300), ..train };
    ask("a day pass in use", 0x3F, in_february, 0x02, bought, day);
    ask("a day pass that is over", 3, in_february, 0x02, bought, Entry { at: (91, 700), end: (90, 700), ..train });
    ask("a pass for three days", 4, in_february, 0x00, bought, Entry { end: (87, 1300), ..train });
    ask("a product that nobody knows", 0x15, in_february, 0x00, bought, day);
    cards.ask("ventra", "another ticket", &[page(6, [0, 1, 0, 0])]);
}

/// The file of a DESFire with one application. A file of a kind other than 0 is a backup file.
fn desfire(id: [u8; 3], files: &[(u8, u8, Vec<u8>)]) -> String {
    let application = id.map(|byte| format!("{byte:02x}")).concat();
    let mut text = format!(
        "Filetype: Flipper NFC device\nVersion: 4\nDevice type: Mifare DESFire\nUID: 04 11 22 33 44 55 80\nATQA: 03 44\n\
         SAK: 20\nT0: 75\nTA(1): 77\nTB(1): 81\nTC(1): 02\nT1...Tk: 80\nPICC Version: 04 01 01 01 00 18 05 04 01 01 02 \
         01 11 05 04 11 22 33 44 55 80 00 11 22 33 44 01 21\nPICC Free Memory: 7424\nPICC Change Key ID: 00\nPICC \
         Config Changeable: true\nPICC Free Create Delete: false\nPICC Free Directory List: true\nPICC Key Changeable: \
         true\nPICC Flags: 00\nPICC Max Keys: 01\nPICC Key 0 Version: 00\nApplication Count: 1\nApplication IDs: {}\n",
        hex(&id)
    );
    let ids: Vec<u8> = files.iter().map(|(id, ..)| *id).collect();
    for line in [
        "Change Key ID: 00",
        "Config Changeable: false",
        "Free Create Delete: false",
        "Free Directory List: true",
        "Key Changeable: false",
        "Flags: 00",
        "Max Keys: 01",
        "Key 0 Version: 00",
        &format!("File IDs: {}", hex(&ids)),
    ] {
        writeln!(text, "Application {application} {line}").expect("it is a string");
    }
    for (id, kind, bytes) in files {
        let size = bytes.len();
        for line in [
            &format!(" Type: {kind:02X}"),
            " Communication Settings: 00",
            " Access Rights: 00 E0",
            &format!(" Size: {size}"),
            &format!(": {}", hex(bytes)),
        ] {
            writeln!(text, "Application {application} File {id}{line}").expect("it is a string");
        }
    }
    text
}

fn clipper(cards: &mut Cards) {
    /// 1970, in seconds since 1900.
    const START: u32 = 2_208_988_800;
    const JULY: u32 = START + 1_751_371_200; // 2025-07-01 12:00:00
    const JANUARY: u32 = START + 1_736_899_200; // 2025-01-15 00:00:00

    #[derive(Clone, Copy)]
    struct Ride {
        agency: u16,
        fare: i16,
        vehicle: u16,
        on: u16,
        off: Option<u16>,
        at: u32,
    }
    let money = |balance: i16, at: u32| {
        let mut bytes = vec![0; 32];
        bytes[2..4].copy_from_slice(&321_u16.to_be_bytes());
        bytes[4..8].copy_from_slice(&at.to_be_bytes());
        bytes[8..10].copy_from_slice(&0x0ABC_u16.to_be_bytes());
        bytes[0x10..0x12].copy_from_slice(&654_u16.to_be_bytes());
        bytes[0x12..0x14].copy_from_slice(&balance.to_be_bytes());
        bytes
    };
    let journeys = |rides: &[Ride]| {
        let mut bytes = vec![0; 512];
        for (ride, bytes) in rides.iter().zip(bytes.chunks_mut(32)) {
            bytes[0] = 0x10;
            bytes[2..4].copy_from_slice(&ride.agency.to_be_bytes());
            bytes[6..8].copy_from_slice(&ride.fare.to_be_bytes());
            bytes[0x0A..0x0C].copy_from_slice(&ride.vehicle.to_be_bytes());
            bytes[0x0C..0x10].copy_from_slice(&ride.at.to_be_bytes());
            bytes[0x14..0x16].copy_from_slice(&ride.on.to_be_bytes());
            if let Some(off) = ride.off {
                bytes[0x10..0x14].copy_from_slice(&(ride.at + 1234).to_be_bytes());
                bytes[0x16..0x18].copy_from_slice(&off.to_be_bytes());
            }
        }
        bytes
    };
    let card = |id, order: Vec<u8>, money, rides: &[Ride]| {
        let identity = vec![0, 0x49, 0x96, 0x02, 0xD2, 0, 0, 0, 0];
        desfire(id, &[(2, 1, money), (6, 1, order), (8, 0, identity), (14, 0, journeys(rides))])
    };
    let line = |id: u8, bytes: &[u8]| format!("Application 9011f2 File {id}: {}", hex(bytes));
    let order = |count: u8| (0..16).map(|at| if at < count { at } else { 0xFF }).collect::<Vec<u8>>();

    let bart: Vec<Ride> = (0..25)
        .map(|at| Ride { agency: 4, fare: 215, vehicle: 0, on: 2 * at + 1, off: Some(2 * at + 2), at: JULY })
        .collect();
    let ac = Ride { agency: 1, fare: 0, vehicle: 6101, on: 0, off: None, at: JANUARY };
    let mut others: Vec<Ride> = (1..=6).map(|zone| Ride { agency: 6, fare: 375, on: zone, ..ac }).collect();
    others.push(Ride { agency: 6, on: 7, off: Some(1), ..ac });
    others.extend([8, 0x0B, 0x0F, 0x11, 0x19, 0x1B, 0x77].map(|agency| Ride { agency, on: 3, ..ac }));
    others.push(Ride { fare: -120, vehicle: 0, ..ac });
    let muni: Vec<Ride> = [0, 5, 6, 7, 8, 9, 10, 11, 12, 13, 0x19, 0x1A, 0x1B, 0x1C]
        .chunks(2)
        .map(|stops| Ride { agency: 0x12, fare: 250, on: stops[0], off: Some(stops[1]), ..ac })
        .collect();

    cards.first(
        "clipper",
        "the first stations of BART",
        card([0x90, 0x11, 0xF2], order(16), money(1234, JULY), &bart[..16]),
    );
    cards.ask("clipper", "the other stations of BART", &[line(14, &journeys(&bart[16..])), line(6, &order(9))]);
    cards.ask("clipper", "the stations of Muni", &[line(14, &journeys(&muni)), line(6, &order(7))]);
    cards.ask("clipper", "the other agencies", &[line(14, &journeys(&others)), line(6, &order(15))]);
    let mut turned = order(3);
    turned[..3].reverse();
    cards.ask(
        "clipper",
        "with the last journey first, and it owes",
        &[line(6, &turned), line(2, &money(-105, JANUARY))],
    );
    cards.ask("clipper", "never used", &[line(6, &order(0)), line(2, &money(0, 0))]);
    cards.ask("clipper", "a place where there is no journey", &[line(6, &[&[0, 16], &order(14)[..]].concat())]);
    cards.first("clipper", "a phone", card([0x91, 0x11, 0xF2], order(1), money(500, JANUARY), &others[..1]));
}

fn itso(cards: &mut Cards) {
    let bytes = |start: u8, number: [u8; 9], days: u16| {
        let [high, low] = days.to_be_bytes();
        let mut bytes = vec![start, 0x34];
        bytes.extend(number);
        bytes.extend([0x51, 0x62, 0x73, high, low]);
        bytes.resize(32, 0);
        bytes
    };
    let line = |bytes: Vec<u8>| format!("Application 1602a0 File 15: {}", hex(&bytes));
    let number = [0x63, 0x35, 0x97, 0x01, 0x23, 0x45, 0x67, 0x89, 0x01];
    cards.first("itso", "a card", desfire([0x16, 0x02, 0xA0], &[(15, 0, bytes(0x12, number, 10_500))]));
    let other = [0x63, 0x35, 0x97, 0x98, 0x76, 0x54, 0x32, 0x10, 0x98];
    cards.ask("itso", "another number and day", &[line(bytes(0xFF, other, 65_535))]);
    cards.ask("itso", "the first byte is below 16", &[line(bytes(0x02, number, 10_500))]);
    let zero = [0x63, 0x35, 0x97, 0x01, 0x23, 0x45, 0x07, 0x89, 0x01];
    cards.ask("itso", "the ninth byte is below 16", &[line(bytes(0x12, zero, 10_500))]);
    cards.ask("itso", "another maker", &[line(bytes(0x12, [0x63, 0x35, 0x98, 1, 2, 3, 0x44, 5, 6], 10_500))]);
}

fn myki(cards: &mut Cards) {
    let bytes = |issuer: u32, number: u32| [issuer.to_le_bytes(), number.to_le_bytes()].concat();
    let line = |bytes: Vec<u8>| format!("Application 0011f2 File 15: {}", hex(&bytes));
    cards.first("myki", "a card", desfire([0x00, 0x11, 0xF2], &[(15, 0, bytes(308_425, 12_345_678))]));
    for number in [10_000_000, 99_999_999, 20_000_007, 50_505_050] {
        cards.ask("myki", &format!("number {number}"), &[line(bytes(308_425, number))]);
    }
    cards.ask("myki", "a number that is too short", &[line(bytes(308_425, 9_999_999))]);
    cards.ask("myki", "another maker", &[line(bytes(308_426, 12_345_678))]);
}

fn opal(cards: &mut Cards) {
    #[derive(Clone, Copy)]
    struct Card {
        serial: u32,
        check: u8,
        is_blocked: bool,
        transaction: u16,
        balance: i32,
        days: u16,
        minutes: u16,
        mode: u8,
        usage: u8,
        tops_up: bool,
        journeys: u8,
    }
    let bytes = |card: Card| {
        let mut all = 0_u128;
        let mut at = 0;
        for (value, count) in [
            (card.serial, 32),
            (card.check.into(), 4),
            (card.is_blocked.into(), 1),
            (card.transaction.into(), 16),
            (card.balance.cast_unsigned() & 0x1F_FFFF, 21),
            (card.days.into(), 15),
            (card.minutes.into(), 11),
            (card.mode.into(), 3),
            (card.usage.into(), 4),
            (card.tops_up.into(), 1),
            (card.journeys.into(), 4),
            (0xBEEF, 16),
        ] {
            all |= u128::from(value) << at;
            at += count;
        }
        all.to_le_bytes().to_vec()
    };
    let line = |card: Card| format!("Application 314553 File 7: {}", hex(&bytes(card)));
    let card = Card {
        serial: 123_456_789,
        check: 7,
        is_blocked: false,
        transaction: 1042,
        balance: 2345,
        days: 16_500,
        minutes: 8 * 60 + 5,
        mode: 0,
        usage: 1,
        tops_up: false,
        journeys: 3,
    };
    cards.first("opal", "a card", desfire([0x31, 0x45, 0x53], &[(7, 0, bytes(card))]));
    for usage in (0..14).filter(|usage| *usage != 1) {
        cards.ask("opal", &format!("usage {usage}"), &[line(Card { usage, mode: usage % 3, ..card })]);
    }
    for mode in 3..8 {
        cards.ask("opal", &format!("mode {mode}"), &[line(Card { mode, ..card })]);
    }
    cards.ask("opal", "it owes less than a dollar", &[line(Card { balance: -99, tops_up: true, ..card })]);
    let last = Card { serial: 1002, check: 0, balance: -12_345, is_blocked: true, days: 0, minutes: 0, ..card };
    cards.ask("opal", "blocked, on the first day", &[line(last)]);
    let most =
        Card { serial: 999_999_999, transaction: 0xFFFF, balance: 1_048_575, minutes: 1439, journeys: 15, ..card };
    cards.ask("opal", "the most of everything", &[line(Card { days: 0x7FFF, ..most })]);
    cards.ask("opal", "the last day of a leap year", &[line(Card { days: 365, ..most })]);
    cards.ask("opal", "a digit that is not one", &[line(Card { check: 10, ..card })]);
}

fn mykey(cards: &mut Cards) {
    let block = |at: usize, bytes: [u8; 4]| format!("Block {at}: {}", hex(&bytes));
    // The start of the history is hidden with the serial number.
    let serial = [0x1A, 0x2B, 0x3C, 0x4D];
    let start = |start: u32| {
        let hidden = (start & 3) << 28 | (start & 4) << 18;
        (hidden ^ u32::from_le_bytes(serial)).to_le_bytes()
    };
    let entry =
        |day: u32, month: u32, year: u32, cents: u32| (day << 27 | month << 23 | year << 16 | cents).to_be_bytes();
    let mut text = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: ST25TB\nUID: D0 02 11 22 33 44 55 66\n\
                    ST25TB Type: X4K\n"
        .to_owned();
    for at in 0..128 {
        let bytes = match at {
            0..5 => [0xFF; 4],
            5 => [0, 0, 0, 0x7E],
            6 => [0x80, 1, 2, 3],
            7 => serial,
            8 => [0x25, 0x09, 0x19, 0],
            0x12 => [0x77, 0, 1, 0x2C],
            0x34..0x39 => entry(at as u32 - 0x30, 3, 24, 1000 - 50 * (at as u32 - 0x34)),
            0x39..0x3C => [0xFF; 4],
            // The one before the first is the last.
            0x3C => start(4),
            _ => [0; 4],
        };
        writeln!(text, "{}", block(at, bytes)).expect("it is a string");
    }
    text.push_str("System OTP Block: FF FF FF FE\n");
    cards.first("mykey", "five changes so far", text);
    let all: Vec<String> = (0..8).map(|at| block(0x34 + at, entry(28, 12, 25, 65_535 - 1000 * at as u32))).collect();
    cards.ask("mykey", "a whole history that starts in the middle", &[&all[..], &[block(0x3C, start(2))]].concat());
    cards.ask("mykey", "it may be locked, and has no history", &[block(5, [0, 0, 0, 0x7F]), block(0x3C, [0xFF; 4])]);
    cards.ask("mykey", "a blank one", &[block(0x18, [0x8F, 0xCD, 0x0F, 0x48]), block(0x19, [0xC0, 0x82, 0, 7])]);
    cards.ask("mykey", "a broken one", &[block(6, [0; 4])]);
    cards.ask("mykey", "of the other chip", &["ST25TB Type: 4K".into()]);
    cards.ask("mykey", "a day that is not a number", &[block(8, [0x2A, 0x09, 0x19, 0])]);
    cards.ask("mykey", "the beginning was written", &[block(3, [0; 4])]);
    cards.ask("mykey", "another last block", &["System OTP Block: FF FF FF FF".into()]);
}

/// The tables of the ciphers of `aic.c`, to hide a number as a card does.
struct Ciphers {
    boxes: Vec<u8>,
    pairs: Vec<u8>,
    digits: Vec<u8>,
}

impl Ciphers {
    fn new(source: &str) -> Self {
        let table = |name: &str, count: usize| -> Vec<u8> {
            let start = source.find(&format!(" {name}[")).unwrap_or_else(|| panic!("there is no {name}"));
            let text = source[start..].split_once('=').expect("it has a value").1.split_once("};").expect("it ends").0;
            let numbers = text.split(|letter: char| !letter.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
            let number = |word: &str| match word.strip_prefix("0x") {
                Some(hex) => u8::from_str_radix(hex, 16),
                None => word.parse(),
            };
            let table: Vec<u8> = numbers.map(|word| number(word).expect("a byte")).collect();
            assert_eq!(table.len(), count, "{name}");
            table
        };
        Self {
            boxes: table("s_box", 9 * 256),
            pairs: table("access_code_table_1", 5 * 10 * 100),
            digits: table("access_code_table_2", 10 * 10),
        }
    }

    fn find(table: &[u8], value: u8) -> u8 {
        table.iter().position(|item| *item == value).expect("every value is there once") as u8
    }

    /// The number on the card whose maker counts it as this one.
    fn access_code(&self, start: [u8; 3], serial: [u8; 12]) -> [u8; 20] {
        let check = checksum(start.iter().chain(&serial).copied());
        let c: [usize; 5] = [10_000, 1_000, 100, 10, 1].map(|unit| usize::from(check / unit % 10));
        let first = [(c[3] + c[2]) % 10, c[2], c[3], c[4], (c[4] + c[0]) % 10, c[1]];
        let second = [(c[1] + c[0]) % 10, c[1], c[2], c[3], c[4], (c[4] + c[1]) % 10];
        let table = usize::from(serial[0]);
        let pairs = |table: usize, by: usize| &self.pairs[(table * 10 + by) * 100..][..100];
        let mut code = [0; 20];
        code[..3].copy_from_slice(&start);
        for at in 0..6 {
            let pair = serial[2 * at] * 10 + serial[2 * at + 1];
            let pair = match at {
                0 => serial[0] * 10 + Self::find(&self.digits[second[0] * 10..][..10], serial[1]),
                _ => Self::find(pairs(table, second[at]), pair),
            };
            let pair = Self::find(pairs(4, first[at]), pair);
            [code[3 + 2 * at], code[4 + 2 * at]] = [pair / 10, pair % 10];
        }
        for (digit, check) in code[15..].iter_mut().zip(c) {
            *digit = check as u8;
        }
        code
    }

    /// The first block of a card with this in it.
    fn hide(&self, clear: [u8; 16]) -> [u8; 16] {
        let last = clear[15];
        let mut bytes: [u8; 15] = clear[..15].try_into().expect("it has 15");
        for round in 0..usize::from(last >> 4) + 7 {
            let table = (usize::from(last) + 5 * round) % 8;
            let turned = bytes.map(|byte| Self::find(&self.boxes[table * 256..][..256], byte));
            bytes = std::array::from_fn(|at| turned[at] << 5 | turned[(at + 1) % 15] >> 3);
        }
        let mut hidden = [last; 16];
        hidden[..15].copy_from_slice(&bytes);
        hidden.map(|byte| Self::find(&self.boxes[8 * 256..], byte))
    }
}

/// CRC-16 with the last digit first, as many cards have it.
fn checksum(digits: impl Iterator<Item = u8>) -> u16 {
    let message = digits.fold(0_u64, |message, digit| message << 4 | u64::from(digit));
    (0..60)
        .fold(0xFFFF, |sum: u16, bit| sum >> 1 ^ if (sum & 1) ^ (message >> bit & 1) as u16 != 0 { 0x8408 } else { 0 })
}

fn arcade(cards: &mut Cards) {
    let path = cards.oracle.momentum("applications/main/nfc/plugins/supported_cards/aic.c");
    let ciphers = Ciphers::new(&read(&path));
    let block = |at: usize, bytes: [u8; 16]| format!("Block {at}: 00 00 {}", hex(&bytes));
    let hidden = |start: [u8; 6], code: [u8; 20], last: u8| {
        let mut clear = [last; 16];
        clear[..6].copy_from_slice(&start);
        for (byte, digits) in clear[6..].iter_mut().zip(code.chunks(2)) {
            *byte = digits[0] << 4 | digits[1];
        }
        block(0, ciphers.hide(clear))
    };
    let id = |format: [u8; 2]| {
        let mut bytes = [0; 16];
        bytes[..8].copy_from_slice(&[1, 0x2E, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
        bytes[8..10].copy_from_slice(&format);
        block(17, bytes)
    };
    let usual = ciphers.access_code([5, 0, 1], [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1]);

    let mut text = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa\nUID: 01 2E 11 22 33 44 55 66\nData \
                    format version: 2\nManufacture id: 01 2E 11 22 33 44 55 66\nManufacture parameter: 00 F1 00 00 00 01 \
                    43 00\nIC Type: FeliCa Lite-S RC-S966\nBlocks total: 28\nBlocks read: 28\n"
        .to_owned();
    for at in 0..28 {
        let line = match at {
            0 => hidden([0; 6], usual, 0x10),
            17 => id([0x00, 0x78]),
            _ => block(at, [0; 16]),
        };
        writeln!(text, "{line}").expect("it is a string");
    }
    cards.first("aic", "of Sega", text);
    for (name, code) in [("Bandai Namco", 0x2A), ("Bandai Namco, long ago", 0x3A), ("Konami", 0x68), ("Taito", 0x79)] {
        cards.ask("aic", &format!("of {name}"), &[id([0x00, code])]);
    }
    cards.ask("aic", "of somebody else", &[id([0x00, 0x77])]);
    cards.ask("aic", "of another format", &[id([0x01, 0x78])]);
    // The last byte says which rounds there are, so each of these goes through other tables.
    for (at, last) in [0x03_u8, 0x25, 0x4E, 0x77, 0x9A, 0xBC, 0xD1, 0xF8].into_iter().enumerate() {
        let digit = |place: usize| ((at * 7 + place * 3) % 10) as u8;
        let mut serial: [u8; 12] = std::array::from_fn(digit);
        serial[0] = 0;
        let code = ciphers.access_code([5, digit(3), digit(5)], serial);
        cards.ask("aic", &format!("with a last byte of {last:02X}"), &[hidden([at as u8; 6], code, last)]);
    }
    let mut wrong = usual;
    wrong[14] = (wrong[14] + 1) % 10;
    cards.ask("aic", "with a digit that is wrong", &[hidden([0; 6], wrong, 0x10)]);
    let mut other = usual;
    other[0] = 3;
    cards.ask("aic", "with a number that starts with 3", &[hidden([0; 6], other, 0x10)]);
    other[9] = 0x0C;
    cards.ask("aic", "with something that is not a digit", &[hidden([0; 6], other, 0x10)]);
    cards.ask("aic", "on another chip", &["Manufacture parameter: 00 F2 00 00 00 01 43 00".into()]);
}

/// The names of a few codes in the lists that come with the app.
fn names(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for (kind, list, codes) in [
        (
            "application",
            "aid",
            &[
                "A0000000031010",
                "A0000000041010",
                "A000000003",
                "B012345678",
                "A0000000421010",
                "325041592E5359532E4444463031",
            ][..],
        ),
        ("country", "country_code", &["0076", "0840", "0826", "0000", "0998"]),
        ("currency", "currency_code", &["0986", "0978", "0840", "0392", "0001"]),
    ] {
        let path = oracle.momentum(&format!("applications/main/nfc/resources/nfc/assets/{list}.nfc"));
        for code in codes {
            let question = format!("nfc-cards name {kind} @{} {code}", path.display());
            let Ok(found) = oracle.ask::<Found>(&question) else { continue };
            let mut case = Case::new(format!("{kind} {code}"));
            case.add("name", if found.is_known { quote(&bytes(&found.text)) } else { "none".to_owned() });
            cases.push(case);
        }
    }
    cases
}
