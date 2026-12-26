// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_blackjack::Blackjack;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Language, Trouble};
use oxiflipper_stage::{Slot, Stage};

fn open(slot: &Slot) -> Stage<Blackjack> {
    Stage::new(slot.clone(), Language::English, Turn::Landscape)
}

fn close(mut stage: Stage<Blackjack>) -> Slot {
    while !stage.has_left() {
        stage.press(Key::Back);
    }
    stage.slot().clone()
}

/// What the file says about the money, and what is on the table.
fn money(slot: &Slot) -> (Option<u32>, Option<u32>) {
    let number = |key| slot.text("game.txt")?.lines().find_map(|line| line.strip_prefix(key)?.parse().ok());
    (number("Money: "), number("Bet: "))
}

/// A round takes its price as it begins and gives back as it ends, so that nobody plays it again by closing the app.
#[test]
fn closing_the_app_undoes_no_round() {
    let mut slot = Slot::new(Card::In(&[]));
    let mut before = 200;
    for wait in (0..60).map(|step| step * 250) {
        let mut stage = open(&slot);
        stage.press(Key::Ok);
        stage.press(Key::Ok);
        stage.wait(wait);
        slot = close(stage);
        let (now, bet) = money(&slot);
        let now = now.expect("a game that goes on");
        let whole = now + bet.unwrap_or(0);
        assert!(whole.abs_diff(before) <= 40, "{before} became {now} and {bet:?} after {wait} ms");
        let same = open(&slot);
        assert_eq!(money(&close(same)), (Some(now), bet), "nothing was done");
        before = whole;
    }
}

#[test]
fn a_round_goes_on_as_it_was() {
    let scene = Blackjack::SCENES.iter().find(|scene| scene.name == "what to do").expect("the scene");
    let mut stage = Stage::<Blackjack>::play(scene, Language::English, Turn::Portrait);
    // One more card, which only this game knows.
    stage.press(Key::Ok);
    let before = stage.draw();
    let slot = close(stage);
    let mut again = Stage::<Blackjack>::new(slot, Language::English, Turn::Portrait);
    again.press(Key::Ok);
    assert!(again.draw() == before);
}

/// The card did not answer as the app opened, and it does now.
#[test]
fn settings_that_could_not_be_read_are_not_lost() {
    const THEIRS: &str = "Filetype: Blackjack config file\nVersion: 1\nAnimationDuration: 300\nMessageDuration: 400\n\
                          StartingMoney: 390\nRoundPrice: 30\nSoundEffects: false\n";
    let mut slot = Slot::new(Card::In(&[("blackjack.settings", THEIRS)]));
    slot.trouble = Some(Trouble::NoCard);
    let mut stage = open(&slot);
    stage.change_slot(|slot| slot.trouble = None);
    for key in [Key::Down, Key::Ok, Key::Down, Key::Right] {
        stage.press(key);
    }
    let slot = close(stage);
    assert_eq!(slot.text("blackjack.settings"), Some(THEIRS.replace("RoundPrice: 30", "RoundPrice: 40").as_str()));
}

/// Any key goes past a card on its way, and one that is a little late for that asks for no other card.
#[test]
fn a_key_for_a_card_that_just_came_draws_no_other() {
    const HAND: &str = "Filetype: Oxiflipper Blackjack\nVersion: 1\nMoney: 940\nBet: 50\nDealer: 10H 6S\n\
                        Player: 2D 2C\nStays: false\n";
    // A card takes 800 ms.
    for (wait, count) in [(400, 3), (790, 3), (800, 3), (1_090, 3), (1_110, 4)] {
        let mut stage = open(&Slot::new(Card::In(&[("game.txt", HAND)])));
        stage.press(Key::Ok);
        stage.down(Key::Ok);
        stage.wait(60);
        stage.up(Key::Ok);
        stage.wait(wait - 60);
        stage.tap(Key::Ok);
        let slot = close(stage);
        let player = slot.text("game.txt").and_then(|text| text.lines().find_map(|line| line.strip_prefix("Player: ")));
        assert_eq!(player.map(|cards| cards.split(' ').count()), Some(count), "after {wait} ms");
    }
}
