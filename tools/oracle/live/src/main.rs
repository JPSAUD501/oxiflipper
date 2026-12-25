// SPDX-License-Identifier: GPL-3.0-only

//! Asks the oracle and our own code the same made-up questions. Every difference needs a reason that the program knows and
//! checks. It fails when one has none.
//!
//! ```sh
//! cargo run --release --package oxiflipper-live -- nfc-base 600 1
//! ```
//!
//! The first number says how much is asked and the second where chance starts, so the same two ask the same.

#![forbid(unsafe_code)]

mod chance;
mod nfc_base;
mod nfc_desfire;
mod nfc_felica;
mod nfc_ultralight;
mod oracle;
mod tally;

use std::process::ExitCode;

use chance::Chance;
use oracle::Oracle;
use tally::Tally;

type Compare = fn(&mut Oracle, &mut Chance, usize) -> Vec<Tally>;

const AREAS: &[(&str, Compare)] = &[
    ("nfc-base", nfc_base::compare),
    ("nfc-ultralight", nfc_ultralight::compare),
    ("nfc-desfire", nfc_desfire::compare),
    ("nfc-felica", nfc_felica::compare),
];

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let Some((compare, scale, seed)) = understand(&words) else {
        let areas: Vec<&str> = AREAS.iter().map(|(name, _)| *name).collect();
        eprintln!(
            "It needs an area ({}), how much to ask, and a number above 0 to start chance from",
            areas.join(", ")
        );
        return ExitCode::from(2);
    };

    let mut oracle = Oracle::start();
    let mut unexplained = 0;
    for tally in compare(&mut oracle, &mut Chance::new(seed), scale) {
        print!("{tally}");
        unexplained += tally.unexplained();
    }
    println!("\n{} questions, {unexplained} differences without a reason", oracle.finish());
    if unexplained == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn understand(words: &[String]) -> Option<(Compare, usize, u64)> {
    let [area, scale, seed] = words else { return None };
    let (_, compare) = AREAS.iter().find(|(name, _)| name == area)?;
    Some((*compare, scale.parse().ok()?, seed.parse().ok().filter(|seed| *seed > 0)?))
}
