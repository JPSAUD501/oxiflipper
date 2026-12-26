// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stage::{Slot, Stage};

use super::*;

fn stage(card: Card, turn: Turn) -> Stage<AirLabyrinth> {
    Stage::new(Slot::new(card), Language::English, turn)
}

#[test]
fn who_is_out_goes_on_with_the_next_maze_also_another_day() {
    let scene = Scene { name: "", card: Card::In(&[]), steps: OUT };
    let stage = Stage::<AirLabyrinth>::play(&scene, Language::English, Turn::Landscape);
    assert!(matches!(stage.app().state, State::Out { .. }));
    let text = stage.slot().text("best.txt").expect("a file").to_owned();
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("best.txt", text.as_bytes());
    let stage = Stage::<AirLabyrinth>::new(slot, Language::English, Turn::Landscape);
    assert_eq!(stage.app().game.number, 2);
}

#[test]
fn the_arrows_go_as_the_person_sees_the_maze() {
    // The way of the ball in the maze, which lies on its side in portrait.
    for (turn, key) in [(Turn::Landscape, Key::Left), (Turn::LeftHanded, Key::Left), (Turn::Portrait, Key::Up)] {
        let mut stage = stage(Card::In(&[]), turn);
        stage.press(Key::Ok);
        let before = (stage.app().game.x, stage.app().game.y);
        stage.hold(key, 1_000);
        assert!(stage.app().game.x < before.0 && stage.app().game.y == before.1);
    }
}
