// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_videopoker::VideoPoker;

/// Nobody gets another hand, or the bet back, by closing the app before they draw.
#[test]
fn a_hand_that_was_closed_is_there_again() {
    let scene = VideoPoker::SCENES.iter().find(|scene| scene.name == "the bet").expect("the scene");
    let mut stage = Stage::<VideoPoker>::play(scene, Language::English, Turn::Landscape);
    for key in [Key::Ok, Key::Ok, Key::Right, Key::Right, Key::Ok] {
        stage.press(key);
    }
    // The cursor begins at the first card.
    stage.press(Key::Left);
    stage.press(Key::Left);
    let before = stage.draw();
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left());

    let mut again = Stage::<VideoPoker>::new(stage.slot().clone(), Language::English, Turn::Landscape);
    again.press(Key::Ok);
    assert!(again.draw() == before);
}

#[test]
fn a_game_with_less_money_than_its_bet_goes_on() {
    const LOSES: &str = "Filetype: Oxiflipper Video Poker\nVersion: 1\nBest: 1000\nGame: Jacks or Better\nMoney: 100\n\
                         Most: 1000\nBet: 900\nHand: 10H 7S 9C AD 2H\nHeld: 1 1 1 1 1\n";
    let mut slot = Slot::new(Card::In(&[("game.txt", LOSES)]));
    for keys in [[Key::Ok, Key::Down], [Key::Ok, Key::Left]] {
        let mut stage = Stage::<VideoPoker>::new(slot, Language::English, Turn::Landscape);
        keys.iter().for_each(|key| stage.press(*key));
        stage.press(Key::Back);
        stage.press(Key::Back);
        assert!(stage.has_left());
        slot = stage.slot().clone();
    }
    let text = slot.text("game.txt").expect("a game that goes on");
    assert!(text.contains("Money: 100\n") && text.contains("Bet: 90\n"), "{text}");
}
