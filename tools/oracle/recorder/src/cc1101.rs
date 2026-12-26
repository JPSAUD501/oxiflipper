// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::Case;
use serde::Deserialize;

use crate::Book;
use oxiflipper_oracle::Oracle;

#[derive(Deserialize)]
struct Told {
    events: Vec<String>,
}

#[derive(Deserialize)]
struct Checked {
    answers: Vec<String>,
}

#[derive(Deserialize)]
struct Real {
    events: Vec<String>,
    hertz: Vec<u32>,
}

#[derive(Deserialize)]
struct Strengths {
    dbm: Vec<f32>,
}

/// The chip inside, a module without anything, one with an amplifier, and one that the other pin selects.
const PLACES: [&str; 4] = ["inside", "module", "amplifier", "other-select"];

/// Presets from a file: the three that Momentum adds to the settings, the one of its Hormann test files, and the example of
/// its documentation.
const CUSTOM: [(&str, &str); 5] = [
    (
        "FM95",
        "02 0D 0B 06 08 32 07 04 14 00 13 02 12 04 11 83 10 67 15 24 18 18 19 16 1D 91 1C 00 \
         1B 07 20 FB 22 10 21 56 00 00 C0 00 00 00 00 00 00 00",
    ),
    (
        "FM15k",
        "02 0D 03 47 08 32 0B 06 15 32 14 00 13 00 12 00 11 32 10 A7 18 18 19 1D 1D 92 1C 00 \
         1B 04 20 FB 22 17 21 B6 00 00 00 12 0E 34 60 C5 C1 C0",
    ),
    (
        "Pagers",
        "02 0D 07 04 08 32 0B 06 10 64 11 93 12 0C 13 02 14 00 15 15 18 18 19 16 1B 07 1C 00 \
         1D 91 20 FB 21 56 22 10 00 00 C0 00 00 00 00 00 00 00",
    ),
    (
        "Hormann",
        "02 0D 0B 06 08 32 07 04 14 00 13 02 12 04 11 83 10 67 15 40 18 18 19 16 1D 91 1C 00 \
         1B 07 20 FB 22 10 21 56 00 00 C0 00 00 00 00 00 00 00",
    ),
    (
        "documentation",
        "02 0D 03 07 08 32 0B 06 14 00 13 00 12 30 11 32 10 17 18 18 19 18 1D 91 1C 00 1B 07 \
         20 FB 22 11 21 B6 00 00 00 C0 00 00 00 00 00 00",
    ),
];

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    book.write("cc1101/transfers", transfers(oracle));
    book.write("cc1101/rules", rules(oracle));
    book.write("cc1101/numbers", numbers(oracle));
}

/// The app gets the chip ready like this, and then either listens or sends.
fn ready(preset: &str, frequency: u32) -> String {
    format!("reset idle {preset} idle frequency {frequency}")
}

fn transfers(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut ask = |name: String, place: &str, steps: &str| {
        let told: Told = oracle.ask(&format!("cc1101 run {place} {steps}")).expect("the driver does not crash");
        let mut case = Case::new(name);
        case.add("place", place);
        case.add("steps", steps);
        for event in told.events {
            case.add("event", event);
        }
        cases.push(case);
    };

    for place in PLACES {
        ask(format!("{place}, start"), place, "");
        for (preset, frequency) in [
            ("AM270", 315_000_000),
            ("AM650", 433_920_000),
            ("FM238", 868_350_000),
            ("FM476", 915_000_000),
            ("GFSK", 433_920_000),
            ("MSK", 433_920_000),
        ] {
            let ready = ready(&format!("preset {preset}"), frequency);
            for (doing, steps) in [
                ("receive", "flush-rx rx"),
                ("send", "tx"),
                ("receive, idle", "flush-rx rx idle"),
                ("send, idle", "tx idle"),
                ("send, sleep", "tx idle sleep"),
            ] {
                ask(format!("{place}, {preset}, {doing}"), place, &format!("{ready} {steps}"));
            }
        }
        ask(
            format!("{place}, a packet"),
            place,
            &format!("{} send 4F78692101FF tx", ready("preset GFSK", 433_920_000)),
        );
        // Its length goes before it, and its strength and its quality after.
        for (length, heard) in [("a", "064F78692101FF"), ("the longest", &format!("3D{}", "5A".repeat(0x3D)))] {
            ask(
                format!("{place}, {length} packet comes"),
                place,
                &format!("{} flush-rx rx hear {heard}D8AA flush-rx rx", ready("preset GFSK", 433_920_000)),
            );
        }
    }

    // From one end of each range to the other.
    for hertz in
        [281_000_000, 361_000_000, 378_000_000, 390_000_000, 481_000_000, 749_000_000, 868_350_000, 962_000_000]
    {
        let steps = format!("{} flush-rx rx", ready("preset AM650", hertz));
        ask(format!("inside, {hertz} Hz"), "inside", &steps);
    }
    for (name, bytes) in CUSTOM {
        let bytes = bytes.replace(' ', "");
        let steps = format!("{} flush-rx rx", ready(&format!("custom {bytes}"), 433_920_000));
        ask(format!("inside, {name}"), "inside", &steps);
    }
    for width in ["wide", "narrow"] {
        ask(format!("inside, analyzer, {width}"), "inside", &format!("analyzer 433920000 {width}"));
    }
    cases
}

/// Every number where an answer changes, with the ones next to it, and some from the middle.
fn edges() -> Vec<u32> {
    let ends = [
        281_000_000,
        299_999_755,
        304_100_000,
        312_000_000,
        315_250_000,
        321_950_000,
        350_000_335,
        361_000_000,
        378_000_000,
        386_999_938,
        433_050_000,
        434_790_000,
        467_750_000,
        481_000_000,
        749_000_000,
        778_999_847,
        868_150_000,
        868_550_000,
        915_000_000,
        920_500_000,
        923_500_000,
        928_000_000,
        962_000_000,
    ];
    let middles = [0, 1, 300_000_000, 315_000_000, 390_000_000, 418_000_000, 433_920_000, 868_350_000, u32::MAX];
    ends.into_iter().flat_map(|end| [end - 1, end, end + 1]).chain(middles).collect()
}

fn rules(oracle: &mut Oracle) -> Vec<Case> {
    let hertz = edges().iter().map(u32::to_string).collect::<Vec<_>>().join(" ");
    let mut cases = Vec::new();
    for place in ["inside", "module"] {
        for region in [0, 1, 2, 3, 4, 5, 255] {
            for (extended, bypass) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let question = format!("cc1101 check {place} {region} {extended} {bypass} {hertz}");
                let checked: Checked = oracle.ask(&question).expect("the driver does not crash");
                let mut case = Case::new(format!("{place}, region {region}, extended {extended}, bypass {bypass}"));
                case.add("region", region);
                case.add("extended", extended);
                case.add("bypass", bypass);
                case.add("hertz", &hertz);
                case.add("answers", checked.answers.join(" "));
                cases.push(case);
            }
        }
    }
    cases
}

fn numbers(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let ranges = [(281_000_000, 361_000_000), (378_000_000, 481_000_000), (749_000_000, 962_000_000)];
    // A step that has nothing to do with the one of the chip.
    let asked: Vec<u32> = ranges.into_iter().flat_map(|(from, to)| (from..=to).step_by(1_999_993)).collect();
    for asked in asked.chunks(50) {
        let words = asked.iter().map(u32::to_string).collect::<Vec<_>>().join(" ");
        let real: Real = oracle.ask(&format!("cc1101 real {words}")).expect("the driver does not crash");
        let mut case = Case::new(format!("from {} Hz", asked[0]));
        case.add("hertz", words);
        case.add("real", real.hertz.iter().map(u32::to_string).collect::<Vec<_>>().join(" "));
        case.add("event", real.events.join(" "));
        cases.push(case);
    }
    let strengths: Strengths = oracle.ask("cc1101 strength").expect("the driver does not crash");
    let mut case = Case::new("strength");
    case.add("dbm", strengths.dbm.iter().map(f32::to_string).collect::<Vec<_>>().join(" "));
    cases.push(case);
    cases
}
