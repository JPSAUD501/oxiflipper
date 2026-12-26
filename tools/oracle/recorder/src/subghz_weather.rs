// SPDX-License-Identifier: GPL-3.0-only

//! What the weather sensors of the firmware hear in the signals that `tools/codes/weather` made for those of the app.

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::subghz::{Heard, body};
use crate::{Book, bytes, words};

#[derive(Deserialize)]
struct Shown {
    status: i32,
    saved: String,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let mut cases = Vec::new();
    for signal in oxiflipper_golden::open("apps/weather").cases() {
        // The tire sensor.
        if signal.name().starts_with("Schrader") {
            continue;
        }
        let question = format!("subghz weather decode all {}", words(&signal.pulses("pulses")));
        let Ok(Heard { mut heard }) = oracle.ask(&question) else { continue };
        // A sensor repeats itself.
        heard.dedup_by(|later, earlier| later.file == earlier.file);
        let mut case = Case::new(signal.name());
        for message in heard {
            case.add("file", quote(&bytes(body(&message.file))));
            let question = format!("subghz weather show {}", quote(&bytes(&message.file)));
            let Ok(Shown { status, saved }) = oracle.ask(&question) else { continue };
            if status != 0 {
                case.add("status", status);
            } else if saved != message.file {
                oracle.note(format!("{} is not saved again as it was", signal.name()));
            }
        }
        cases.push(case);
    }
    book.write("subghz/weather", cases);
}
