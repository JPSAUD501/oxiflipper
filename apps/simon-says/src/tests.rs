// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Turn;
use oxiflipper_stage::{Slot, Stage};

use super::*;

const fn key(way: Way) -> Key {
    match way {
        Way::Up => Key::Up,
        Way::Down => Key::Down,
        Way::Left => Key::Left,
        Way::Right => Key::Right,
    }
}

fn stage(slot: Slot) -> Stage<SimonSays> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn is_listening(stage: &Stage<SimonSays>) -> bool {
    matches!(stage.app().state, State::Playing(Phase::Listens))
}

/// Waits for Simon, and plays the round without a mistake.
fn play_a_round(stage: &mut Stage<SimonSays>) {
    while !is_listening(stage) {
        stage.wait(10);
    }
    for at in 0..stage.app().game.round {
        let way = stage.app().game.way(at);
        stage.tap(key(way));
    }
}

#[test]
fn a_side_sounds_for_as_long_as_its_key_is_down() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    stage.tap(Key::Ok);
    play_a_round(&mut stage);
    while !is_listening(&stage) {
        stage.wait(10);
    }
    let way = stage.app().game.way(0);
    let before = stage.heard().len();
    stage.hold(key(way), 1_300);
    let [heard] = stage.heard()[before..] else { panic!("one tone") };
    assert_eq!(heard.note.pitch, pitch(way));
    assert!(heard.until.is_some_and(|until| (1_290..=1_310).contains(&(until - heard.from))));
}

#[test]
fn after_a_pause_simon_plays_the_round_from_its_beginning() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    stage.tap(Key::Ok);
    play_a_round(&mut stage);
    play_a_round(&mut stage);
    while !is_listening(&stage) {
        stage.wait(10);
    }
    let next = key(stage.app().game.way(0));
    stage.tap(next);
    stage.tap(Key::Back);
    stage.wait(60_000);
    let before = stage.heard().len();
    stage.tap(Key::Ok);
    play_a_round(&mut stage);
    // Simon's three, and the same three again.
    let heard: Vec<Pitch> = stage.heard()[before..].iter().map(|heard| heard.note.pitch).collect();
    let round: Vec<Pitch> = (0..3).map(|at| pitch(stage.app().game.way(at))).collect();
    assert_eq!(heard, [&round[..], &round[..]].concat());
    assert_eq!(stage.app().game.done(), 3);
}

#[test]
fn the_best_of_momentum_counts_until_there_is_a_better_one() {
    let mut memory = [0; 1_052];
    memory[20] = 2;
    memory[28..30].copy_from_slice(&500_u16.to_le_bytes());
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("game_simon_says.save", &memory);
    let mut stage = stage(slot);
    assert_eq!(stage.app().best, 2);
    stage.tap(Key::Ok);
    for _ in 0..3 {
        play_a_round(&mut stage);
    }
    stage.press(Key::Back);
    let expected = "Filetype: Oxiflipper Simon Says Best\nVersion: 1\nRounds: 3\n";
    assert_eq!(stage.slot().text("best.txt"), Some(expected));
}
