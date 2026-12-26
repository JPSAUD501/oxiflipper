// SPDX-License-Identifier: GPL-3.0-only AND MIT

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_yapinvaders::App;

fn stage() -> Stage<App> {
    let mut stage = Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.tap(Key::Ok);
    stage
}

/// The left end of the ship, in its lowest row but one.
fn ship(stage: &Stage<App>) -> usize {
    let frame = stage.draw();
    (0..128).find(|x| frame.is_dark(*x, 61)).expect("a ship")
}

#[test]
fn an_arrow_that_stays_down_counts_again_when_the_other_one_comes_up() {
    for (first, second) in [(Key::Left, Key::Right), (Key::Right, Key::Left)] {
        let goes_right = |key| key == Key::Right;
        let mut stage = stage();
        for (key, is_down, way) in [(first, true, first), (second, true, second), (second, false, first)] {
            if is_down {
                stage.down(key)
            } else {
                stage.up(key)
            }
            let before = ship(&stage);
            stage.wait(400);
            assert!(ship(&stage).abs_diff(before) > 10, "it goes on, and is not only one step");
            assert_eq!(ship(&stage) > before, goes_right(way), "{first:?} is down, and then {key:?}: {is_down}");
        }
        stage.up(first);
        let before = ship(&stage);
        stage.wait(400);
        assert_eq!(ship(&stage), before);
    }
}

#[test]
fn the_time_of_a_pause_is_not_made_up_for_and_a_key_from_before_is_forgotten() {
    let mut stage = stage();
    stage.down(Key::Right);
    stage.wait(200);
    stage.tap(Key::Back);
    let steps = stage.app().game().steps;
    stage.wait(60_000);
    stage.tap(Key::Ok);
    // The tap is 120 ms, of which the game has 30 in each step.
    assert!(stage.app().game().steps - steps <= 4);
    let before = ship(&stage);
    stage.wait(400);
    assert_eq!(ship(&stage), before);
}
