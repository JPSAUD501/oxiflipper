// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language};
use oxiflipper_pong::Pong;
use oxiflipper_stage::{Slot, Stage};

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
