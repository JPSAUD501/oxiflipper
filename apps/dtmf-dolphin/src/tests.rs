// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_tones::RATE;

use super::{DtmfDolphin, pads::PADS};

#[test]
fn every_key_is_that_of_momentum() {
    let golden = oxiflipper_golden::open("apps/dtmf_dolphin");
    assert_eq!(PADS.len(), golden.cases().len());
    for (pad, case) in PADS.iter().zip(golden.cases()) {
        let keys = pad.keys.iter().map(|key| {
            let [first, second] = key.tones;
            let [count, time, gap] = key.pulses.map_or([0; 3], |pulses| [pulses.count, pulses.time, pulses.gap]);
            format!("{first} {second} {count} {time} {gap} {}", key.name)
        });
        assert_eq!(keys.collect::<Vec<_>>(), case.all("key").collect::<Vec<_>>(), "{}", case.name());
    }
}

/// How much of a tone is in these samples, as a telephone listens for it. Alone and at its loudest it is 1.
fn strength(samples: &[i16], hertz: u32) -> f64 {
    let step = std::f64::consts::TAU * f64::from(hertz) / f64::from(RATE);
    let sum = |of: fn(f64) -> f64| -> f64 {
        samples.iter().enumerate().map(|(at, sample)| f64::from(*sample) * of(step * at as f64)).sum()
    };
    sum(f64::sin).hypot(sum(f64::cos)) * 2.0 / samples.len() as f64 / 32_767.0
}

fn stage() -> Stage<DtmfDolphin> {
    Stage::new(Slot::new(Card::Out), Language::English, Turn::Landscape)
}

#[test]
fn a_key_is_heard_for_as_long_as_it_is_down() {
    let mut stage = stage();
    [Key::Ok, Key::Right, Key::Down].into_iter().for_each(|key| stage.press(key));
    stage.down(Key::Ok);
    stage.wait(100);
    assert!(stage.is_sounding());
    stage.up(Key::Ok);
    assert!(!stage.is_sounding());

    // It is a 5, and none of the other tones that a telephone listens for.
    let samples = &stage.samples()[..RATE as usize / 10];
    for hertz in [697, 770, 852, 941, 1209, 1336, 1477, 1633] {
        let expected = if [770, 1336].contains(&hertz) { 0.5 } else { 0.0 };
        assert!((strength(samples, hertz) - expected).abs() < 0.05, "{hertz} Hz");
    }
}

#[test]
fn a_coin_falls_to_its_end() {
    let mut stage = stage();
    [Key::Down, Key::Down, Key::Ok, Key::Down, Key::Down].into_iter().for_each(|key| stage.press(key));
    stage.tap(Key::Ok);
    stage.wait(500);
    assert!(!stage.is_sounding());
    // A quarter is five pulses of 33 ms, with four gaps as long.
    let samples = stage.samples();
    let part = RATE as usize * 33 / 1000;
    assert!(samples.len().abs_diff(9 * part) < 10);
    for (at, piece) in samples.chunks(part).take(9).enumerate() {
        let is_loud = piece[20..part - 20].iter().any(|sample| sample.unsigned_abs() > 10_000);
        assert_eq!(is_loud, at % 2 == 0, "part {at}");
    }
}
