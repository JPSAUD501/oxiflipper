// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_game_2048::Game2048;
use oxiflipper_kit::{App, Card, Files, Language, Trouble};
use oxiflipper_stage::{Slot, Stage};

const FILE: &str = "game_2048.save";
const MOVES: usize = 28;
const BEST: usize = 36;

fn stage() -> Stage<Game2048> {
    Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape)
}

fn saved(stage: &Stage<Game2048>) -> Option<Vec<u8>> {
    let mut file = vec![0; 100];
    let size = stage.slot().clone().read(FILE, 0, &mut file).ok()?;
    file.truncate(size);
    Some(file)
}

/// One of the two always moves something in a new game.
fn move_once(stage: &mut Stage<Game2048>) {
    let before = stage.draw();
    for key in [Key::Left, Key::Right] {
        if stage.draw() == before {
            stage.tap(key);
        }
    }
    assert!(stage.draw() != before);
}

#[test]
fn a_game_is_saved_when_the_person_stops() {
    let mut stage = stage();
    move_once(&mut stage);
    assert!(saved(&stage).is_none());
    stage.wait(3_000);
    assert_eq!(saved(&stage).expect("a game")[MOVES], 1);
}

#[test]
fn what_the_card_did_not_take_is_saved_as_the_app_closes() {
    let mut stage = stage();
    move_once(&mut stage);
    stage.change_slot(|slot| slot.trouble = Some(Trouble::Full));
    stage.press(Key::Back);
    stage.change_slot(|slot| slot.trouble = None);
    assert!(saved(&stage).is_none());
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(saved(&stage).expect("a game")[MOVES], 1);
}

#[test]
fn a_new_game_does_not_lose_the_best_one() {
    let scene = Game2048::SCENES.iter().find(|scene| scene.name == "paused").expect("a paused game");
    let mut stage = Stage::<Game2048>::play(scene, Language::English, Turn::Landscape);
    let before = saved(&stage).expect("a game");
    // What cannot be taken back waits for the clock of the stage to go round.
    stage.wait(3_000);
    stage.press(Key::Down);
    stage.press(Key::Ok);
    let after = saved(&stage).expect("a game");
    assert_eq!(after[MOVES..MOVES + 4], [0; 4]);
    assert_eq!(after[BEST..], before[BEST..]);
}
