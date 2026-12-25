// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_asteroids::Asteroids;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language};
use oxiflipper_stage::{Slot, Stage};

const FILE: &str = "game_asteroids.save";

/// The file of Momentum's app, with this as its best score.
fn saved(best: u8) -> String {
    let mut bytes = [0; 2272];
    bytes[32] = best;
    String::from_utf8(bytes.to_vec()).expect("small numbers are text")
}

#[test]
fn a_better_score_goes_where_momentum_looks_for_it_and_a_worse_one_does_not() {
    // The last one is another card, put in while the game went on.
    let cards = [(None, None, true), (Some(0), None, true), (Some(100), None, false), (None, Some(100), false)];
    for (before, later, is_better) in cards {
        let mut slot = Slot::new(Card::In(&[]));
        if let Some(best) = before {
            slot.put(FILE, saved(best).as_bytes());
        }
        let mut stage = Stage::<Asteroids>::new(slot, Language::English, Turn::Landscape);
        // It turns and shoots until something is hit, and leaves in the middle of the game.
        stage.down(Key::Ok);
        stage.down(Key::Left);
        stage.wait(20_000);
        if let Some(best) = later {
            stage.change_slot(|slot| slot.put(FILE, saved(best).as_bytes()));
        }
        stage.up(Key::Left);
        stage.up(Key::Ok);
        stage.press(Key::Back);
        stage.press(Key::Back);
        assert!(stage.has_left());
        let file = stage.slot().text(FILE).expect("a file");
        let best = file.as_bytes()[32];
        assert_eq!(best > 0 && best < 100, is_better, "{best}");
        assert_eq!(file, saved(best));
    }
}

#[test]
fn a_tap_between_two_ticks_still_turns_the_ship() {
    let stage = || Stage::<Asteroids>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    let (mut tapped, mut left_alone) = (stage(), stage());
    // The ship goes on ten times a second, and this is over long before.
    while left_alone.app().wakes() == stage().app().wakes() {
        tapped.wait(10);
        left_alone.wait(10);
    }
    tapped.hold(Key::Left, 20);
    left_alone.wait(80);
    tapped.wait(100);
    left_alone.wait(100);
    assert!(tapped.draw() != left_alone.draw());
}
