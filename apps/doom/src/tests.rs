// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Trouble};
use oxiflipper_stage::{Slot, Stage};

use super::{
    scenes::{EXIT, HALL, LAST, REACHED},
    *,
};

fn open(card: Card) -> Stage<Doom> {
    Stage::new(Slot::new(card), Language::English, Turn::Landscape)
}

/// The same card in the same app, opened again.
fn again(stage: &Stage<Doom>) -> Stage<Doom> {
    let mut slot = Slot::new(Card::In(&[]));
    for name in ["game.txt", "best.txt"] {
        if let Some(text) = stage.slot().text(name) {
            slot.put(name, text.as_bytes());
        }
    }
    Stage::new(slot, Language::English, Turn::Landscape)
}

#[test]
fn a_game_goes_on_where_it_was() {
    let mut stage = open(HALL);
    stage.press(Key::Ok);
    stage.hold(Key::Ok, 2_000);
    stage.hold(Key::Up, 400);
    stage.hold(Key::Left, 300);
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left());

    let next = again(&stage);
    let (before, after) = (&stage.app().world, &next.app().world);
    assert!(before.foes_down() > 0);
    assert_eq!((before.number, before.at, before.looks), (after.number, after.at, after.looks));
    assert_eq!((before.health, before.keys, before.steps), (after.health, after.keys, after.steps));
    assert_eq!((before.seen, stage.app().steps), (after.seen, next.app().steps));
    let foes = |world: &World| world.foes.iter().map(|foe| (foe.at, foe.health, foe.is_known)).collect::<Vec<_>>();
    assert_eq!(foes(before), foes(after));
    let taken = |world: &World| world.items.iter().map(|item| item.is_taken).collect::<Vec<_>>();
    assert_eq!(taken(before), taken(after));
    let open = |world: &World| world.doors.iter().map(|door| door.open).collect::<Vec<_>>();
    assert_eq!(open(before), open(after));
}

#[test]
fn a_level_that_is_done_is_followed_by_the_next_one() {
    let mut stage = open(EXIT);
    stage.press(Key::Ok);
    stage.press(Key::Up);
    assert!(matches!(stage.app().state, State::Done { .. }));
    // Better than the 95 seconds on the card, and the others stay.
    assert!(stage.app().best[0] < 95);
    assert_eq!(stage.app().best[1..], [140, 260]);

    // Whoever leaves here goes on with the next level, and with the health that they had.
    let next = again(&stage);
    assert_eq!((next.app().world.number, next.app().world.health), (1, 70));
    assert_eq!(next.app().best, stage.app().best);
}

#[test]
fn who_got_out_has_nothing_to_go_on_with() {
    let mut stage = open(LAST);
    stage.press(Key::Ok);
    stage.press(Key::Up);
    assert!(matches!(stage.app().state, State::Out { .. }));
    assert!(matches!(again(&stage).app().state, State::Title { is_saved: false }));
}

#[test]
fn who_died_begins_the_level_again() {
    let mut stage = open(REACHED);
    stage.press(Key::Ok);
    stage.wait(8_000);
    assert!(matches!(stage.app().state, State::Died { .. }));
    let next = again(&stage);
    assert_eq!((next.app().world.number, next.app().world.health), (2, HEALTHY));
}

#[test]
fn a_card_that_is_back_gets_what_it_missed() {
    let mut stage = open(HALL);
    stage.press(Key::Ok);
    stage.change_slot(|slot| *slot = Slot::new(Card::Out));
    stage.press(Key::Back);
    assert_eq!(stage.app().trouble, Some(NotSaved::Card(Trouble::NoCard)));
    stage.change_slot(|slot| *slot = Slot::new(Card::In(&[])));
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(again(&stage).app().world.number, 2);
}

#[test]
fn a_game_that_the_card_did_not_tell_of_stays_on_it() {
    let mut slot = Slot::new(LAST);
    slot.trouble = Some(Trouble::Damaged);
    let mut stage = Stage::<Doom>::new(slot, Language::English, Turn::Landscape);
    stage.change_slot(|slot| slot.trouble = None);
    let before = stage.slot().text("game.txt").map(str::to_owned);
    stage.press(Key::Ok);
    stage.press(Key::Back);
    assert_eq!(stage.app().trouble, Some(NotSaved::Another));
    assert_eq!(stage.slot().text("game.txt"), before.as_deref());
}

/// Somebody changes the file, or half of it is of another game.
#[test]
fn a_file_that_cannot_be_is_a_new_game() {
    const INSIDE_A_WALL: &str = game!("1", "100 100 0", "100", "0 0", "");
    const FAR_OUT: &str = game!("1", "2147483647 -2147483648 0", "100", "0 0", "");
    for text in [
        INSIDE_A_WALL,
        FAR_OUT,
        game!("9", "163840 163840 0", "100", "0 0", ""),
        game!("1", "163840 163840 0", "0", "0 0", ""),
    ] {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put("game.txt", text.as_bytes());
        let stage = Stage::<Doom>::new(slot, Language::English, Turn::Landscape);
        assert!(matches!(stage.app().state, State::Title { is_saved: false }));
    }
}

#[test]
fn the_song_goes_on_without_a_gap_until_the_game_begins() {
    let mut stage = open(Card::In(&[]));
    stage.wait(40_000);
    let heard = stage.heard();
    assert!(heard.len() > 200);
    assert!(heard.windows(2).all(|pair| pair[0].until == Some(pair[1].from)));
    stage.press(Key::Ok);
    assert!(!stage.is_sounding());
}
