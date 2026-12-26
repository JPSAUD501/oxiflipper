// SPDX-License-Identifier: GPL-3.0-only

//! The tire sensor and the pages of pagers, whose decoders Momentum compiles and leaves out of its table.

use oxiflipper_golden::{Case, Golden, pack_pulses, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::subghz::{Heard, body};
use crate::{Book, bytes, merge, words};

#[derive(Deserialize)]
struct Opened {
    status: i32,
    #[serde(default)]
    text: String,
    saved: String,
}

/// What a tire sensor says.
#[derive(Clone, Copy)]
struct Tire {
    flags: u8,
    id: u32,
    pascals: u32,
    celsius: i32,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = tires(oracle);
    book.write("subghz/tires", cases);
    let cases = pages(oracle);
    book.write("subghz/pages", cases);
}

impl Tire {
    fn message(self) -> u64 {
        let first = 3 << 60 | u64::from(self.flags) << 52 | u64::from(self.id) << 24;
        let values = first | u64::from(self.pascals / 2500) << 16 | ((self.celsius + 50) as u64) << 8;
        // The sum takes the four bits at the start for zeros.
        let sum = (8..60).rev().fold(0, |sum: u8, bit| {
            let is_one = (sum >> 7 == 1) != (values >> bit & 1 == 1);
            sum << 1 ^ if is_one { 0x07 } else { 0 }
        });
        values | u64::from(sum)
    }

    /// As it should be in a file: with the number and the pressure that rtl_433 reads.
    fn file(self) -> String {
        let data = self.message().to_be_bytes().map(|byte| format!("{byte:02X}")).join(" ");
        format!(
            "Filetype: Flipper Tire Pressure Monitoring System Key File\nVersion: 1\nFrequency: 433920000\n\
             Preset: FuriHalSubGhzPresetOok650Async\nProtocol: Schrader GG4\nId: {}\nBit: 64\nData: {data}\nBatt: 255\n\
             Pressure: {:.6}\nTs: 1700000000\nTemp: {:.6}\n",
            self.id,
            f64::from(self.pascals) / 100_000.0,
            f64::from(self.celsius),
        )
    }
}

/// A long pulse, three zeros and the message. The first half of a 1 is high.
fn signal(message: u64) -> Vec<i32> {
    let mut pulses = vec![480];
    for bit in (0..67).rev() {
        pulses.extend(if u128::from(message) >> bit & 1 == 1 { [120, -120] } else { [-120, 120] });
    }
    pulses.push(-10_000);
    merge(pulses)
}

fn tires(oracle: &mut Oracle) -> Vec<Case> {
    let number = |case: &Case, key| case.get(key).parse().expect("it is a number");
    let hex = |case: &Case, key| u32::from_str_radix(case.get(key), 16).expect("it is a number");
    let from_the_air = Golden::parse(include_str!("schrader.golden")).into_cases().into_iter().map(|case| {
        let tire = Tire {
            flags: hex(&case, "flags") as u8,
            id: hex(&case, "id"),
            pascals: number(&case, "pascals"),
            celsius: number(&case, "celsius") as i32,
        };
        (case.name().to_owned(), case.pulses("pulses"), Some(tire))
    });
    let frost = Tire { flags: 0, id: 0x0A3_8B24, pascals: 220_000, celsius: -12 };
    let made_up = [
        ("frost", signal(frost.message()), Some(frost)),
        ("a wrong bit", signal(frost.message() ^ 1 << 30), None),
        ("zeros", signal(0), None),
    ];
    let mut cases = Vec::new();
    for (name, pulses, tire) in from_the_air.chain(made_up.map(|(name, pulses, tire)| (name.to_owned(), pulses, tire)))
    {
        let mut case = Case::new(name);
        case.add("pulses", pack_pulses(&pulses));
        if let Some(Tire { flags, id, pascals, celsius }) = tire {
            case.add("sent", format!("{flags:02X} {id:07X} {pascals} {celsius}"));
        }
        add_heard(oracle, &mut case, "Schrader GG4", &pulses);
        if let Some(file) = tire.map(Tire::file) {
            case.add("ours", quote(file.as_bytes()));
            add_opened(oracle, &mut case, &file);
        }
        cases.push(case);
    }
    cases
}

/// The signals and the files of `apps/pocsag`, which are those of the app for pagers.
fn pages(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for app in oxiflipper_golden::open("apps/pocsag").cases() {
        if app.find("pulses").is_none() {
            continue;
        }
        let mut case = Case::new(app.name());
        add_heard(oracle, &mut case, "POCSAG", &app.pulses("pulses"));
        if app.find("differs").is_none() {
            let file = String::from_utf8(app.quoted("file")).expect("it is text");
            add_opened(oracle, &mut case, &file);
        }
        cases.push(case);
    }
    cases
}

fn add_heard(oracle: &mut Oracle, case: &mut Case, protocol: &str, pulses: &[i32]) {
    let Ok(heard) = oracle.ask::<Heard>(&format!("subghz decode \"{protocol}\" {}", words(pulses))) else { return };
    for message in heard.heard {
        case.add("text", quote(&bytes(&message.text)));
        case.add("file", quote(&bytes(body(&message.file))));
    }
}

/// What Momentum reads in this file, and what it saves then.
fn add_opened(oracle: &mut Oracle, case: &mut Case, file: &str) {
    let Ok(opened) = oracle.ask::<Opened>(&format!("subghz show {}", quote(file.as_bytes()))) else { return };
    if opened.status != 0 {
        oracle.note(format!("{} is not opened: {}", case.name(), opened.status));
        return;
    }
    case.add("opened", quote(&bytes(&opened.text)));
    case.add("saved", quote(&bytes(body(&opened.saved))));
}
