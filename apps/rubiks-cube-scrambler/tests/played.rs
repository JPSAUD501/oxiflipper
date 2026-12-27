// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_rubiks_cube_scrambler::Scrambler;
use oxiflipper_stage::{Slot, Stage};

#[test]
fn a_scramble_and_the_one_before_are_there_the_next_time() {
    let open = |slot| Stage::<Scrambler>::new(slot, Language::English, Turn::Landscape);
    let mut stage = open(Slot::new(Card::In(&[])));
    let first = stage.draw();
    stage.press(Key::Ok);
    let second = stage.draw();
    stage.press(Key::Back);
    assert!(stage.has_left());

    let mut next = open(stage.slot().clone());
    assert!(next.draw() == second);
    // "Previous" is the first thing under "More".
    [Key::Down, Key::Ok].into_iter().for_each(|key| next.press(key));
    assert!(next.draw() == first);
}
