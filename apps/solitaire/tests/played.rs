// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language, Pitch, Scene};
use oxiflipper_solitaire::Solitaire;
use oxiflipper_stage::{Slot, Stage};

fn scene(name: &str) -> &'static Scene {
    Solitaire::SCENES.iter().find(|scene| scene.name == name).expect("the scene")
}

fn line(slot: &Slot, key: &str) -> Option<String> {
    slot.text("game.txt")?.lines().find_map(|line| line.strip_prefix(key)).map(str::to_owned)
}

/// Cards in the hand are part of the game too, and are where they were.
#[test]
fn a_game_that_was_closed_goes_on() {
    let mut stage = Stage::<Solitaire>::play(scene("with cards in the hand"), Language::English, Turn::Landscape);
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left());
    let slot = stage.slot().clone();
    assert_eq!(line(&slot, "Column 3: ").as_deref(), Some("6D 9D 9H 8S 7D 6C 5H 4C"));

    let mut again = Stage::<Solitaire>::new(slot, Language::English, Turn::Landscape);
    let mut first = Stage::<Solitaire>::play(scene("with a game to go on with"), Language::English, Turn::Landscape);
    again.press(Key::Ok);
    first.press(Key::Ok);
    assert!(again.draw() == first.draw());
}

/// The tune is over when the game begins, a wrong move sounds, and so does the end.
#[test]
fn a_game_is_heard() {
    let mut stage = Stage::<Solitaire>::play(scene("when it can finish by itself"), Language::English, Turn::Landscape);
    assert!(!stage.is_sounding());
    let before = stage.heard().len();
    stage.tap(Key::Up);
    stage.tap(Key::Down);
    stage.hold(Key::Ok, 1_000);
    stage.tap(Key::Ok);
    let heard = &stage.heard()[before..];
    assert!(heard.iter().rev().take(4).rev().map(|heard| heard.note.pitch).eq([60, 64, 67, 69].map(Pitch::key)));
}

/// Nobody gets a worse time because something covered the game, or a better one.
#[test]
fn the_clock_stops_while_the_game_does() {
    let mut stage = Stage::<Solitaire>::play(scene("with a game to go on with"), Language::English, Turn::Landscape);
    stage.wait(60_000);
    stage.tap(Key::Ok);
    stage.wait(5_000);
    // The key begins a turn in the list, so the arrow is one of the game.
    stage.tap(Key::Right);
    stage.wait(5_000);
    stage.tap(Key::Back);
    stage.wait(60_000);
    stage.press(Key::Back);
    assert_eq!(line(stage.slot(), "Time: ").as_deref(), Some("273"));
}

#[test]
fn a_best_time_that_was_not_saved_is_saved_once_there_is_a_card() {
    const BETTER: &str = "Filetype: Oxiflipper Solitaire\nVersion: 1\nBest: 42\n";
    for (card, best) in [(Card::In(&[]), "303"), (Card::In(&[("game.txt", BETTER)]), "42")] {
        let mut stage =
            Stage::<Solitaire>::play(scene("when it can finish by itself"), Language::English, Turn::Landscape);
        stage.change_slot(|slot| *slot = Slot::new(Card::Out));
        stage.hold(Key::Ok, 1_000);
        stage.press(Key::Ok);
        stage.press(Key::Ok);
        stage.change_slot(|slot| *slot = Slot::new(card));
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(line(stage.slot(), "Best: ").as_deref(), Some(best));
        assert_eq!(line(stage.slot(), "Time: "), None, "the game is over");
    }
}

/// Also while the last card is on its way home: a game that is not in the file was won, and its time is there.
#[test]
fn a_game_that_finishes_is_there_or_won_whenever_it_is_left() {
    for wait in (0..2_000).step_by(50) {
        let mut stage =
            Stage::<Solitaire>::play(scene("when it can finish by itself"), Language::English, Turn::Landscape);
        stage.hold(Key::Ok, 510);
        stage.wait(wait);
        stage.press(Key::Back);
        let (best, time) = (line(stage.slot(), "Best: "), line(stage.slot(), "Time: "));
        let is_won = best.as_deref() != Some("400");
        assert_eq!(time.is_none(), is_won, "after {wait} ms: {best:?}, {time:?}");
        // Only when there is no game to go on with are new cards dealt, here and the next time.
        let again = Stage::<Solitaire>::new(stage.slot().clone(), Language::English, Turn::Landscape);
        stage.press(Key::Ok);
        for app in [stage.app(), again.app()] {
            assert_eq!(app.wakes().is_some(), is_won, "after {wait} ms");
        }
    }
}
