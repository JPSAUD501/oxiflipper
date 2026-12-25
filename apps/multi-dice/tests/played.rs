// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_multi_dice::MultiDice;
use oxiflipper_stage::{Slot, Stage};

#[test]
fn a_held_ok_rolls_until_it_is_up() {
    let mut stage = Stage::<MultiDice>::new(Slot::new(Card::Out), Language::English, Turn::Landscape);
    // Six dice of a hundred, which do not fall the same twice.
    stage.press(Key::Down);
    stage.press(Key::Right);
    stage.down(Key::Ok);
    stage.wait(1_000);
    for _ in 0..5 {
        let before = stage.draw();
        stage.wait(200);
        assert!(stage.draw() != before);
    }
    stage.up(Key::Ok);
    let last = stage.draw();
    stage.wait(2_000);
    assert!(stage.draw() == last);
}
