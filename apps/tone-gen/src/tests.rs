// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_tones::RATE;

use super::ToneGen;

#[test]
fn a_sine_has_the_pitch_that_the_screen_says() {
    let mut stage = Stage::<ToneGen>::new(Slot::new(Card::Out), Language::English, Turn::Landscape);
    stage.press(Key::Down);
    stage.press(Key::Ok);
    stage.type_text("1234");
    stage.press(Key::Up);
    stage.press(Key::Ok);
    stage.wait(3_000);
    stage.press(Key::Back);
    assert!(!stage.is_sounding() && !stage.has_left());

    let samples = &stage.samples()[..2 * RATE as usize];
    let waves = samples.windows(2).filter(|two| two[0] < 0 && two[1] >= 0).count();
    assert!(waves.abs_diff(2 * 1234) <= 1, "{waves} waves in two seconds");
    // It is nothing but that tone: no sample is far from the sine.
    let step = std::f64::consts::TAU * 1234.0 / f64::from(RATE);
    let farthest =
        samples.iter().enumerate().map(|(at, sample)| (f64::from(*sample) - 32_767.0 * (step * at as f64).sin()).abs());
    assert!(farthest.fold(0.0, f64::max) < 30.0);
}
