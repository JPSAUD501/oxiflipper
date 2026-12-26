// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Turn;
use oxiflipper_stage::{Slot, Stage};

use super::*;

fn stage() -> Stage<ScorchedTanks> {
    Stage::new(Slot::new(NONE), Language::English, Turn::Landscape)
}

#[test]
fn a_held_key_goes_on_until_it_comes_up_or_another_one_goes_down() {
    let mut stage = stage();
    let aim = |stage: &Stage<ScorchedTanks>| *stage.app().game.tank(Side::Left);
    stage.tap(Key::Up);
    assert_eq!(aim(&stage).angle, 46);
    stage.hold(Key::Up, 1_300);
    let angle = aim(&stage).angle;
    assert!((66..=68).contains(&angle), "20 in each second, after a while: {angle}");
    stage.down(Key::Down);
    stage.down(Key::Left);
    stage.wait(5_000);
    assert_eq!((aim(&stage).angle, aim(&stage).power), (angle - 1, 0));
}

#[test]
fn a_shot_waits_while_the_game_is_paused_and_no_key_changes_it() {
    let high = Scene { name: "", card: NONE, steps: HIGH };
    let mut stage = Stage::<ScorchedTanks>::play(&high, Language::English, Turn::Landscape);
    stage.press(Key::Back);
    let shot = stage.app().game.shot();
    assert!(shot.is_some());
    stage.wait(60_000);
    assert_eq!(stage.app().game.shot(), shot);
    stage.press(Key::Ok);
    assert_ne!(stage.app().game.shot(), shot);
}

#[test]
fn who_was_hit_begins_the_next_round_and_the_score_stays() {
    let won = Scene { name: "", card: NONE, steps: WON };
    let mut stage = Stage::<ScorchedTanks>::play(&won, Language::English, Turn::Landscape);
    assert!(matches!(stage.app().state, State::Over { winner: Side::Left, .. }));
    stage.press(Key::Ok);
    assert_eq!((stage.app().game.turn, stage.app().wins), (Side::Right, [1, 0]));
}
