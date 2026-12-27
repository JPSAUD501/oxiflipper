// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Pitch};
use oxiflipper_stage::{Slot, Stage};

use super::Metronome;

fn stage(slot: Slot) -> Stage<Metronome> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

/// When each beat was heard, and whether it was a strong one.
fn beats(stage: &Stage<Metronome>) -> Vec<(u32, bool)> {
    let clicks = stage.heard().iter().filter(|heard| heard.note.volume > 0);
    clicks.map(|heard| (heard.from, heard.note.pitch == Pitch::hertz(440))).collect()
}

#[test]
fn the_beat_is_right_after_minutes_too() {
    let mut stage = stage(Slot::new(Card::Out));
    // 130 has no whole number of milliseconds in a beat.
    stage.hold(Key::Right, 310);
    stage.press(Key::Ok);
    stage.wait(180_000);
    let all = beats(&stage);
    let first = all[0].0;
    for (at, (when, is_strong)) in all.iter().enumerate() {
        let expected = first + at as u32 * 60_000 / 130;
        assert!(when.abs_diff(expected) <= 1, "beat {at} is at {when} and not at {expected}");
        assert_eq!(*is_strong, at % 4 == 0, "beat {at}");
    }
    assert!(all.len() > 390);
}

#[test]
fn another_tempo_does_not_move_the_beat_that_is_due() {
    let mut stage = stage(Slot::new(Card::Out));
    stage.press(Key::Ok);
    let first = beats(&stage)[0].0;
    while stage.app().beats.as_ref().and_then(|beats| beats.now) != Some(2) {
        stage.wait(10);
    }
    // A finger that goes on and on, up to 300.
    stage.hold(Key::Right, 2_500);
    stage.wait(1_000);
    let all: Vec<u32> = beats(&stage).iter().map(|(when, _)| when - first).collect();
    assert_eq!(all[..4], [0, 500, 1000, 1500]);
    assert!(all.windows(2).all(|two| (200..=500).contains(&(two[1] - two[0]))), "{all:?}");
}

#[test]
fn what_was_chosen_is_there_the_next_time() {
    let mut before = stage(Slot::new(Card::In(&[])));
    [Key::Right, Key::Down, Key::Right, Key::Down, Key::Right, Key::Down, Key::Right, Key::Back, Key::Back]
        .into_iter()
        .for_each(|key| before.press(key));
    assert!(before.has_left());
    let after = stage(before.slot().clone());
    assert_eq!(after.app().settings, before.app().settings);
    assert_eq!((after.app().settings.tempo, after.app().settings.beats), (241, 5));
}
