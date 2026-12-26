// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_cntdown_tim::Countdown;
use oxiflipper_design::{HOLD, Key, Signal, Turn};
use oxiflipper_kit::{Card, Language, Pitch};
use oxiflipper_stage::{Slot, Stage};

fn stage() -> Stage<Countdown> {
    Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape)
}

fn rounds(stage: &Stage<Countdown>) -> usize {
    stage.heard().iter().filter(|heard| heard.note.pitch == Pitch::key(108)).count() / 4
}

#[test]
fn it_calls_when_a_minute_is_over_and_again_until_a_key() {
    let mut stage = stage();
    stage.press(Key::Ok);
    stage.wait(58_000);
    assert_eq!(rounds(&stage), 0);
    stage.wait(12_000);
    let before = rounds(&stage);
    assert!(before >= 5, "{before}");
    assert!(stage.said().contains(&Signal::Attention.pattern()));
    stage.press(Key::Up);
    let after = rounds(&stage);
    stage.wait(10_000);
    assert_eq!(rounds(&stage), after);
    // The time that was set is there again, and OK starts it.
    stage.press(Key::Ok);
    stage.wait(70_000);
    assert!(rounds(&stage) > after);
}

#[test]
fn it_calls_while_the_lock_covers_it() {
    let mut stage = stage();
    stage.press(Key::Ok);
    // The lock is the first row of the panel.
    stage.hold(Key::Back, HOLD + 10);
    stage.press(Key::Ok);
    stage.wait(50_000);
    assert!(stage.said().is_empty());
    stage.wait(12_000);
    assert!(stage.said().contains(&Signal::Attention.pattern()));
}

#[test]
fn the_last_time_is_there_when_it_opens_again() {
    let mut first = stage();
    [Key::Up, Key::Up, Key::Ok].into_iter().for_each(|key| first.press(key));
    let saved = first.slot().clone();
    assert_eq!(saved.text("last.txt"), Some("Filetype: Oxiflipper Countdown\nVersion: 1\nSeconds: 62\n"));
    let again = Stage::<Countdown>::new(saved, Language::English, Turn::Landscape);
    let mut set = stage();
    [Key::Up, Key::Up].into_iter().for_each(|key| set.press(key));
    assert!(again.draw() == set.draw());
}
