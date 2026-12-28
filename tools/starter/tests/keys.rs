// SPDX-License-Identifier: GPL-3.0-only

//! The app in the real shell, with keys that are pressed as a person does it.

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_starter::Starter;

fn after(keys: &[Key]) -> Stage<Starter> {
    let mut stage = Stage::new(Slot::new(Card::Out), Language::English, Turn::Landscape);
    keys.iter().for_each(|key| stage.press(*key));
    stage
}

#[test]
fn down_takes_back_what_ok_counted() {
    assert!(after(&[Key::Ok, Key::Ok, Key::Down]).draw() != after(&[Key::Down]).draw());
    assert!(after(&[Key::Ok, Key::Down, Key::Down]).draw() == after(&[Key::Down]).draw());
}
