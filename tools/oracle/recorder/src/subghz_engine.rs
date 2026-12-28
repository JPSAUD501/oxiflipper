// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::{Case, pack_pulses, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::subghz::{CAPTURES, raw_pulses};
use crate::{Book, bytes, files_in, read, words};

const EXAMPLE: &str = "applications/main/subghz/resources/subghz/assets/setting_user.example";

/// The one that comes with Oxiflipper.
const OUR_SAMPLE: &str = include_str!("../../../../protocols/subghz/samples/setting_user.example");

const AM_1: &str = "02 0D 03 07 08 32 0B 06 14 00 13 00 12 30 11 32 10 17 18 18 19 18 1D 91 1C 00 1B 07 20 FB 22 11 21 \
    B6 00 00 00 C0 00 00 00 00 00 00";

#[derive(Deserialize)]
struct Settings {
    frequencies: Vec<u32>,
    default: u32,
    hopping: Vec<u32>,
    presets: Vec<Preset>,
}

#[derive(Deserialize)]
struct Preset {
    name: String,
    registers: String,
}

#[derive(Deserialize)]
struct Saved {
    saved: String,
}

#[derive(Deserialize)]
struct Written {
    file: String,
}

#[derive(Deserialize)]
struct Found {
    found: Vec<Written>,
}

#[derive(Deserialize)]
struct Sent {
    pulses: Vec<i32>,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    book.write("subghz-engine/settings", settings(oracle));
    book.write("subghz-engine/last_settings", last_settings(oracle));
    book.write("subghz-engine/starts", starts(oracle));
    book.write("subghz-engine/recordings", recordings(oracle));
    book.write("subghz-engine/bin_raw", bin_raw(oracle));
}

fn list(numbers: &[u32]) -> String {
    numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
}

fn settings(oracle: &mut Oracle) -> Vec<Case> {
    const START: &str = "Filetype: Flipper SubGhz Setting File\nVersion: 1\n";
    let example = read(&oracle.momentum(EXAMPLE));
    let turn_on = |file: &str| -> String {
        let line = |line: &str| line.strip_prefix('#').filter(|rest| !rest.starts_with(' ')).unwrap_or(line).to_owned();
        file.lines().map(|text| line(text) + "\n").collect()
    };
    let mut cases = Vec::new();
    for (name, file) in [
        ("the example of Momentum", example.clone()),
        ("the example with all that it has turned on", turn_on(&example)),
        ("our sample", OUR_SAMPLE.to_owned()),
        ("our sample with all that it has turned on", turn_on(OUR_SAMPLE)),
        (
            "only what the person wants",
            format!(
                "{START}Add_standard_frequencies: false\nFrequency: 433100000\nFrequency: 868000000\n\
                 Default_frequency: 868000000\nHopper_frequency: 433100000\n"
            ),
        ),
        ("nothing at all", format!("{START}Add_standard_frequencies: false\n")),
        ("a frequency that the radio cannot have", format!("{START}Frequency: 100000000\nFrequency: 433100000\n")),
        ("a preset between the others", format!("{START}Custom_preset_name: Mine\nCustom_preset_data: {AM_1}\n")),
        ("another version", "Filetype: Flipper SubGhz Setting File\nVersion: 2\nFrequency: 433100000\n".to_owned()),
    ] {
        let Ok(settings) = oracle.ask::<Settings>(&format!("subghz-engine settings {}", quote(&bytes(&file)))) else {
            continue;
        };
        let mut case = Case::new(name);
        case.add("file", quote(&bytes(&file)));
        case.add("frequencies", list(&settings.frequencies));
        case.add("default", settings.default);
        case.add("hopping", list(&settings.hopping));
        for preset in settings.presets {
            case.add("preset", format!("{} {}", preset.registers, preset.name));
        }
        cases.push(case);
    }
    cases
}

fn last_settings(oracle: &mut Oracle) -> Vec<Case> {
    const START: &str = "Filetype: Flipper SubGhz Last Setting File\nVersion: 3\n";
    let mut cases = Vec::new();
    for (name, file) in [
        ("a new Flipper", String::new()),
        (
            "everything in another way",
            format!(
                "{START}Frequency: 868350000\nPreset: 3\nFeedbackLevel: 0\nFATrigger: -72.000000\nProtocolNames: true\n\
                 Hopping: true\nIgnoreFilter: 21\nFilter: 1026\nRSSI: -65.000000\nDelOldSignals: true\n\
                 GpsBaudrate: 9600\nRemoveDuplicates: true\nRepeater: 2\nSound: true\nAutosave: true\n\
                 HoppingThreshold: -70.000000\n"
            ),
        ),
        ("only some of it, in another order", format!("{START}Sound: true\nPreset: 2\nHopping: true\n")),
        ("a frequency and a preset that are not there", format!("{START}Frequency: 5\nPreset: 90\n")),
        ("an older version", "Filetype: Flipper SubGhz Last Setting File\nVersion: 2\nPreset: 2\n".to_owned()),
    ] {
        let Ok(answer) = oracle.ask::<Saved>(&format!("subghz-engine last-settings {} 7", quote(&bytes(&file)))) else {
            continue;
        };
        let mut case = Case::new(name);
        case.add("file", quote(&bytes(&file)));
        case.add("saved", quote(&bytes(&answer.saved)));
        cases.push(case);
    }
    cases
}

fn starts(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let registers = AM_1.replace(' ', "");
    for (name, frequency, position, preset) in [
        ("AM270", 433_920_000, "nan nan", "AM270".to_owned()),
        ("AM650 in Sao Paulo", 315_000_000, "-23.550520 -46.633308", "AM650".to_owned()),
        ("FM238 at zero", 868_350_000, "0 0", "FM238".to_owned()),
        ("FM476", 433_420_000, "51.5 -0.1", "FM476".to_owned()),
        ("a preset of the person", 433_920_000, "nan nan", format!("Mine {registers}")),
    ] {
        let Ok(answer) = oracle.ask::<Written>(&format!("subghz-engine start {frequency} {position} {preset}")) else {
            continue;
        };
        let mut case = Case::new(name);
        case.add("file", quote(&bytes(&answer.file)));
        cases.push(case);
    }
    cases
}

/// Signals without what we do in another way: noise, and what is longer than a second.
fn recordings(oracle: &mut Oracle) -> Vec<Case> {
    let long: Vec<i32> = (0..1200).map(|at| (51 + at * 7) * if at % 2 == 0 { 1 } else { -1 }).collect();
    let mut cases = Vec::new();
    for (name, pulses) in [
        ("one pulse", vec![400]),
        ("it starts with the first high pulse", vec![-4000, 400, -800, 400, -999_999, 800]),
        ("more than two lines", long),
    ] {
        let Ok(answer) = oracle.ask::<Written>(&format!("subghz-engine record {}", words(&pulses))) else { continue };
        let mut case = Case::new(name);
        case.add("pulses", pack_pulses(&pulses));
        case.add("file", quote(&bytes(&answer.file)));
        cases.push(case);
    }
    cases
}

/// Signals of remotes that the protocols know too, because Momentum has no others. Each is quiet, loud while it lasts, and
/// quiet again.
fn bin_raw(oracle: &mut Oracle) -> Vec<Case> {
    const ENOUGH: usize = 600;
    let mut cases = Vec::new();
    for path in files_in(&oracle.momentum(CAPTURES)) {
        let mut pulses = raw_pulses(&read(&path));
        if pulses.len() < ENOUGH {
            continue;
        }
        pulses.truncate(ENOUGH);
        let question = format!("subghz-engine bin-raw r-95 r-95 r-60 {} r-60 r-95", words(&pulses));
        let Ok(answer) = oracle.ask::<Found>(&question) else { continue };
        let name = path.file_stem().and_then(|name| name.to_str()).expect("the names are plain");
        let mut case = Case::new(name);
        case.add("pulses", pack_pulses(&pulses));
        for found in answer.found {
            case.add("file", quote(&bytes(&found.file)));
            let Ok(sent) = oracle.ask::<Sent>(&format!("subghz encode {}", quote(&bytes(&found.file)))) else {
                continue;
            };
            case.add("sent", pack_pulses(&sent.pulses[..sent.pulses.len() / 200]));
        }
        cases.push(case);
    }
    cases
}
