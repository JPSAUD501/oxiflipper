// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::Place;
use oxiflipper_golden::Case;
use oxiflipper_sub_analyzer::count::Counting;
use oxiflipper_sub_analyzer::numbers::{Chance, Encoding, Pace, Pattern, loss, wavelength};

/// What Momentum says, when it says it, and what we would say.
fn same(case: &Case, key: &str, ours: Option<String>) {
    assert_eq!(ours.as_deref(), case.find(key), "{}: {key}", case.name());
}

fn tenths(number: i32) -> String {
    format!("{}.{}", number / 10, number % 10)
}

#[test]
fn a_recording_is_counted_as_in_momentum_and_all_its_lines_are() {
    for case in oxiflipper_golden::open("apps/sub-analyzer").cases() {
        let Some(pulses) = case.find("pulses") else { continue };
        let count = |text: &str| {
            let mut counting = Counting::new(Place::START);
            // Wherever the card ends a piece.
            text.as_bytes().chunks(7).for_each(|piece| counting.feed(piece));
            counting.feed(&[]);
            assert!(counting.is_over && counting.counts.error.is_none());
            counting.counts
        };
        let counts = count(&format!("RAW_Data: {pulses}"));
        same(case, "Total pulses", Some((counts.high + counts.low).to_string()));
        same(case, "High pulses", Some(counts.high.to_string()));
        same(case, "Low pulses", Some(counts.low.to_string()));
        same(case, "Duration", Some(format!("{}.{:03} ms", counts.time / 1000, counts.time % 1000)));
        same(case, "Est. symbol rate", counts.shortest.map(|shortest| format!("{} Hz", 1_000_000 / shortest)));

        let twice = count(&format!("RAW_Data: {pulses}\nRAW_Data: {pulses}\n"));
        assert_eq!((twice.high, twice.low, twice.time), (2 * counts.high, 2 * counts.low, 2 * counts.time));
    }
}

#[test]
fn a_code_gives_the_numbers_of_momentum() {
    for case in oxiflipper_golden::open("apps/sub-analyzer").cases() {
        let Some(frequency) = case.find("frequency") else { continue };
        let frequency = frequency.parse().expect("a number");
        let wave = wavelength(frequency);
        let theirs = format!("{}.{:03} m ({} cm)", wave / 1000, wave % 1000, tenths(wave as i32));
        same(case, "Wavelength", Some(theirs));
        for (key, more) in [("FSPL @ 1m", 0), ("FSPL @ 10m", 200), ("FSPL @ 100m", 400)] {
            same(case, key, Some(format!("{} dB", tenths(loss(frequency) + more))));
        }

        let number = |key| Some(case.get(key).parse::<u32>().expect("a number")).filter(|number| *number > 0);
        let [bits, pulse, baud] = ["bits", "pulse", "baud"].map(number);
        let pace = Pace { pulse, baud, bits, repeats: number("repeats"), delay: number("delay") };
        same(case, "Symbols per bit", pace.pulses_in_bit().map(|pulses| tenths(pulses as i32)));
        let encoding = baud.map(|_| match pace.encoding() {
            Some(Encoding::Nrz) => "NRZ",
            Some(Encoding::Manchester) => "Manchester",
            // Momentum's app has 3.9 pulses for three of them, and not for four as it means to.
            Some(Encoding::ThreePwm | Encoding::FourPwm) => "3-PWM",
            None => "Unknown",
        });
        same(case, "Encoding", encoding.map(str::to_owned));

        let sending = pace.sending();
        let once = sending.map(|sending| sending.once);
        same(case, "Single TX", once.map(|time| format!("{}.{:02} ms", time / 1000, time % 1000 / 10)));
        let all = sending.and_then(|sending| sending.all);
        same(case, "Total TX", all.map(|all| format!("{} ms", all.time / 1000)));
        let rest = all.and_then(|all| all.rest);
        same(case, "Duty cycle", rest.map(|rest| format!("{}%", rest.duty)));
        same(case, "Avg current", rest.map(|rest| format!("{} mA", tenths(rest.current as i32 / 100))));

        if case.find("key").is_none() {
            continue;
        }
        let key = case.hex("key");
        let chance = Chance::of(&key).expect("it has bytes");
        same(case, "Unique bytes", Some(format!("{}/{}", chance.different, key.len())));
        same(case, "Pattern", chance.pattern.map(|_| "All bytes same".to_owned()));
        let theirs = case.get("Entropy").trim_end_matches(" bits/byte").replace('.', "");
        // Neither of the two is exact to the last digit.
        assert!(chance.entropy.abs_diff(theirs.parse().expect("a number")) <= 1, "{}: {}", case.name(), chance.entropy);
    }
}

/// In Momentum's app they are "All bytes same".
#[test]
fn zeros_and_ff_have_a_name_of_their_own() {
    let pattern = |bytes: &[u8]| Chance::of(bytes).and_then(|chance| chance.pattern);
    assert_eq!(pattern(&[0; 3]), Some(Pattern::Zeros));
    assert_eq!(pattern(&[0xFF; 3]), Some(Pattern::Ones));
    assert_eq!(pattern(&[0x0F; 3]), Some(Pattern::Same));
    assert_eq!(pattern(&[0x0F]), None);
}
