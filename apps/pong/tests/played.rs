// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language, Rgb};
use oxiflipper_pong::Pong;
use oxiflipper_stage::{Slot, Stage};

#[test]
fn the_light_says_whose_ball_it_is_for_as_long_as_there_is_one() {
    let mut stage = Stage::<Pong>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    assert_eq!(stage.light(), None);
    stage.press(Key::Ok);
    let mut seen = Vec::new();
    for _ in 0..600 {
        stage.wait(20);
        seen.push(stage.light().expect("a ball"));
    }
    seen.dedup();
    assert!(seen.len() > 2 && seen.iter().all(|color| [Rgb::BLUE, Rgb::RED].contains(color)), "{seen:?}");
    stage.press(Key::Back);
    assert_eq!(stage.light(), None);
}

/// Nobody moves the paddle, so the Flipper wins at the points that the person chose, or never.
#[test]
fn a_game_ends_where_the_person_said_also_the_next_time() {
    // How often Right is pressed on the row, and whether there is an end after twenty points.
    for (presses, ends) in [(0, true), (1, true), (2, false)] {
        let mut stage = Stage::<Pong>::new(Slot::new(Card::Out), Language::English, Turn::Landscape);
        stage.press(Key::Down);
        (0..presses).for_each(|_| stage.press(Key::Right));
        // It was not saved, and there is a card before the person leaves.
        stage.change_slot(|slot| *slot = Slot::new(Card::In(&[])));
        stage.press(Key::Back);
        assert!(stage.has_left());

        let mut stage = Stage::<Pong>::new(stage.slot().clone(), Language::English, Turn::Landscape);
        stage.press(Key::Ok);
        stage.wait(600_000);
        assert_eq!(stage.app().is_playing(), !ends, "after {presses}");
        assert!(stage.felt() >= 9);
    }
}
