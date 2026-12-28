// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Signal, Turn};
use oxiflipper_kit::{App, Card, Language, Note, Pitch, Rgb, Trouble};
use oxiflipper_snake20::Snake20;
use oxiflipper_stage::{Slot, Stage};

const SAVE: &str = "snake2.save";

fn stage(slot: Slot, turn: Turn) -> Stage<Snake20> {
    Stage::new(slot, Language::English, turn)
}

fn empty() -> Slot {
    Slot::new(Card::In(&[]))
}

#[test]
fn a_game_goes_on_where_it_was_when_the_app_opens_again() {
    for turn in [Turn::Landscape, Turn::Portrait] {
        let mut before = stage(empty(), turn);
        before.press(Key::Ok);
        before.press(Key::Down);
        let picture = before.draw();
        before.tap(Key::Back);
        // As when the power goes away in the pause: nothing closes the app.
        let mut after = stage(before.slot().clone(), turn);
        assert!(!after.app().is_playing());
        after.tap(Key::Ok);
        assert!(after.draw() == picture);
    }
}

/// The first fruit is in the way of the snake, and then there is a wall, which is the end but for the endless mode.
#[test]
fn a_fruit_a_wall_and_the_end_are_told_apart() {
    let (fruit, bump) = (Note::new(Pitch::hertz(2093), 50), Note::new(Pitch::key(63), 10));
    for is_endless in [false, true] {
        let mut stage = stage(empty(), Turn::Landscape);
        if is_endless {
            [Key::Down, Key::Ok, Key::Up].into_iter().for_each(|key| stage.press(key));
        }
        stage.press(Key::Ok);
        while stage.felt() == 0 {
            stage.wait(10);
        }
        assert_eq!(stage.light(), Some(Rgb::RED));
        let notes = |stage: &Stage<Snake20>| {
            stage.heard().iter().filter(|heard| heard.note.volume > 0).map(|heard| heard.note).collect::<Vec<_>>()
        };
        while notes(&stage).len() < 2 && stage.said().is_empty() {
            stage.wait(10);
        }
        if is_endless {
            assert_eq!((stage.said().len(), notes(&stage)[1]), (0, bump));
            continue;
        }
        assert_eq!((stage.said(), notes(&stage)), (&[Signal::Failed.pattern()][..], vec![fruit]));
        // The person sees where it ended before the list comes.
        assert!(stage.app().is_playing());
        stage.wait(2_000);
        assert!(!stage.app().is_playing());
    }
}

#[test]
fn a_file_with_no_game_in_it_gives_a_new_one_and_stays_as_it_is() {
    let mut played = stage(empty(), Turn::Landscape);
    played.press(Key::Ok);
    let fresh = played.draw();
    played.wait(500);
    played.tap(Key::Back);
    let good = played.slot().text(SAVE).expect("a game").as_bytes().to_vec();
    let with = |at: usize, byte: u8| {
        let mut bytes = good.clone();
        bytes[at] = byte;
        bytes
    };
    // Short, a cell outside of the field, a length past the last cell and before the first one, no way, no fruit, no
    // state, and a game that was lost.
    let files =
        [good[..951].to_vec(), with(4, 31), with(5, 15), with(935, 2), with(934, 6), with(936, 4), with(938, 99)];
    for bytes in files.into_iter().chain([with(940, 4), with(940, 3), Vec::new()]) {
        let mut slot = empty();
        slot.put(SAVE, &bytes);
        let mut opened = stage(slot.clone(), Turn::Landscape);
        opened.press(Key::Back);
        assert!(opened.has_left());
        assert_eq!(opened.slot().text(SAVE).map(str::as_bytes), Some(&bytes[..]));

        let mut opened = stage(slot, Turn::Landscape);
        opened.press(Key::Ok);
        assert!(opened.draw() == fresh);
    }
}

#[test]
fn what_was_not_saved_is_saved_once_there_is_a_card() {
    const BETTER: &str = "Filetype: Oxiflipper Snake 2.0 Best\nVersion: 1\nBest: 42\n";
    const ONE: &str = "Filetype: Oxiflipper Snake 2.0 Best\nVersion: 1\nBest: 1\n";
    for (card, kept) in [(Card::In(&[]), ONE), (Card::In(&[("best.txt", BETTER)]), BETTER)] {
        // The last scene has no card, and one fruit is eaten in it.
        let scene = Snake20::SCENES.last().expect("a scene");
        let mut stage = Stage::<Snake20>::play(scene, Language::English, Turn::Landscape);
        stage.change_slot(|slot| *slot = Slot::new(card));
        // From the list to the end, and then out.
        stage.press(Key::Back);
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(stage.slot().text("best.txt"), Some(kept));
        assert!(stage.slot().text(SAVE).is_some());
    }
}

/// How long it takes the snake to the first fruit, which is ten cells on.
#[test]
fn an_arrow_that_is_held_changes_the_pace() {
    let time = |held: Option<Key>| {
        let mut stage = stage(empty(), Turn::Landscape);
        stage.tap(Key::Ok);
        if let Some(key) = held {
            stage.down(key);
        }
        (0..1_000)
            .take_while(|_| {
                stage.wait(10);
                stage.felt() == 0
            })
            .count()
    };
    assert!(time(Some(Key::Right)) * 3 < time(None) * 2);
    assert!(time(Some(Key::Left)) * 2 > time(None) * 3);
}

/// The card did not answer as the app opened, or it is another one by now, so nobody saw the game that is on it.
#[test]
fn a_saved_game_that_nobody_saw_only_goes_when_the_person_says_so() {
    let mut there = stage(empty(), Turn::Landscape);
    there.press(Key::Ok);
    there.wait(3_000);
    there.press(Key::Back);
    let there = there.slot().clone();
    for (first, wait) in [(Some(Trouble::NoCard), 1_000), (Some(Trouble::Damaged), 10_000), (None, 1_000)] {
        let mut slot = first.map_or_else(empty, |_| there.clone());
        slot.trouble = first;
        let mut stage = stage(slot, Turn::Landscape);
        stage.press(Key::Ok);
        stage.wait(wait);
        stage.change_slot(|slot| *slot = there.clone());
        stage.press(Key::Back);
        let mut leaves = Stage::<Snake20>::new(stage.slot().clone(), Language::English, Turn::Landscape);
        leaves.press(Key::Back);
        assert_eq!(leaves.slot().text(SAVE), there.text(SAVE));
        if stage.has_left() {
            continue;
        }
        // The row under New game.
        stage.press(Key::Down);
        stage.press(Key::Down);
        stage.press(Key::Ok);
        assert_ne!(stage.slot().text(SAVE), there.text(SAVE));
    }
}
