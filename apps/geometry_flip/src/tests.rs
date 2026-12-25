// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Turn;
use oxiflipper_stage::{Slot, Stage};

use super::*;

/// A level that was chosen elsewhere, and that has just started.
fn playing(level: &str) -> Stage<GeometryFlip> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose("/ext/levels/One.gflvl", level.as_bytes());
    let mut stage = Stage::with_file(slot, "/ext/levels/One.gflvl", Language::English, Turn::Landscape);
    stage.tap(Key::Ok);
    stage
}

const ON_THE_GROUND: i32 = run::GROUND - run::CELL;
const ON_A_BLOCK: i32 = ON_THE_GROUND - run::CELL;

fn top(stage: &Stage<GeometryFlip>) -> i32 {
    stage.app().run.top()
}

#[test]
fn a_press_in_the_air_jumps_again_on_the_ground_if_it_is_still_on() {
    for (still_on, ends) in [(true, false), (false, true)] {
        let mut stage = playing("1,90,0\n");
        stage.tap(Key::Ok);
        stage.wait(500);
        stage.down(Key::Ok);
        if !still_on {
            stage.up(Key::Ok);
        }
        // The first jump takes a little less than a second.
        stage.wait(700);
        assert_eq!(top(&stage) == ON_THE_GROUND, ends);
        // And one press is one jump.
        stage.wait(5_000);
        assert_eq!(top(&stage), ON_THE_GROUND);
    }
}

#[test]
fn a_platform_holds_for_all_of_its_length() {
    // It begins 80 dots from the left, and is 800 long.
    let mut stage = playing("b,4,0,100\n");
    stage.wait(300);
    stage.tap(Key::Ok);
    stage.wait(1_000);
    while stage.app().run.scrolled() < 80 + 800 - run::PLAYER - 5 {
        assert_eq!(top(&stage), ON_A_BLOCK, "after {}", stage.app().run.scrolled());
        stage.wait(PACE);
    }
    stage.wait(1_000);
    assert_eq!(top(&stage), ON_THE_GROUND);
}

#[test]
fn nothing_moves_in_a_pause_nor_after_it_until_ok_goes_down() {
    let mut stage = playing("1,90,0\n");
    stage.wait(1_000);
    stage.press(Key::Back);
    let before = stage.app().run.scrolled();
    stage.wait(60_000);
    stage.press(Key::Ok);
    // Not until the light goes off, because the first key would only turn it on.
    stage.wait(20_000);
    assert_eq!(stage.app().run.scrolled(), before);
    stage.down(Key::Ok);
    stage.wait(100);
    assert!((before + 3..before + 9).contains(&stage.app().run.scrolled()));
    assert!(top(&stage) < ON_THE_GROUND, "it is a press like any other");
}

#[test]
fn a_level_with_too_much_is_there_up_to_where_momentum_reads_it() {
    let text: String = (0..=MOST).map(|x| format!("1,{},9\n", x * 3)).collect();
    let mut level = Level::empty();
    level.load_text(&text);
    assert_eq!((level.things().len(), level.is_cut, level.end), (MOST, true, (MOST as i32 - 1) * 3 + 10));
}
