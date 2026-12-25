// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_counter::Counter;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

fn after(keys: &[Key]) -> Stage<Counter> {
    let mut stage = Stage::new(Slot::new(Card::Out), Language::English, Turn::Landscape);
    keys.iter().for_each(|key| stage.press(*key));
    stage
}

#[test]
fn ok_counts_as_up_does() {
    assert!(after(&[Key::Up, Key::Ok, Key::Ok]).draw() == after(&[Key::Up; 3]).draw());
}

#[test]
fn only_what_adds_is_felt() {
    assert_eq!(after(&[Key::Up]).felt(), 0);
    assert_eq!(after(&[Key::Right, Key::Up, Key::Ok, Key::Down]).felt(), 2);
}
