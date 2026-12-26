// SPDX-License-Identifier: GPL-3.0-only

//! What the apps tell the dolphin. Momentum's games do it as they open. Ours do it as a game begins, so whoever only
//! looks gets nothing, and whoever goes on after a pause gets it once.

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{App, Card, Deed, Kind, Language};
use oxiflipper_stage::{Slot, Stage};

const EMPTY: Card = Card::In(&[]);

fn press<A: App>(stage: &mut Stage<A>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

/// In a hurry, because some games are soon over when nobody plays.
fn tap<A: App>(stage: &mut Stage<A>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.tap(*key));
}

/// The keys that begin a game, that go on with it after a pause, and that begin another one.
fn begins<A: App + 'static>(card: Card, first: &[Key], go_on: &[Key], again: &[Key]) {
    let id = A::ABOUT.id;
    let mut stage = Stage::<A>::new(Slot::new(card), Language::English, Turn::Landscape);
    stage.wait(100);
    assert_eq!(stage.deeds(), [], "{id}, as it opens");
    tap(&mut stage, first);
    assert_eq!(stage.deeds(), [Deed::Played], "{id}, as a game begins");
    tap(&mut stage, go_on);
    assert_eq!(stage.deeds(), [Deed::Played], "{id}, after a pause");
    press(&mut stage, again);
    assert_eq!(stage.deeds(), [Deed::Played; 2], "{id}, with another game");
}

#[test]
fn each_game_that_begins_is_told_once() {
    use Key::{Back, Down, Left, Ok, Right, Up};
    const LEVEL: Card = Card::In(&[("level.txt", "Filetype: Oxiflipper Bomberduck Level\nVersion: 1\nLevel: 3\n")]);
    // In the pause, "Go on" is the first row and "New game" the one under it.
    let (go_on, again) = (&[Back, Ok], &[Back, Down, Ok]);
    begins::<oxiflipper_arkanoid::App>(EMPTY, &[Ok], go_on, again);
    begins::<oxiflipper_flappy_bird::App>(EMPTY, &[Ok], go_on, again);
    begins::<oxiflipper_zombiez::Zombiez>(EMPTY, &[Ok], go_on, again);
    begins::<oxiflipper_heap_defence::HeapDefence>(EMPTY, &[Ok], go_on, again);
    begins::<oxiflipper_snake20::Snake20>(EMPTY, &[Ok], go_on, again);
    begins::<oxiflipper_blackjack::Blackjack>(EMPTY, &[Ok], go_on, again);
    begins::<oxiflipper_quadrastic::Quadrastic>(EMPTY, &[Ok], go_on, again);
    begins::<oxiflipper_color_guess::ColorGuess>(EMPTY, &[Ok, Ok], go_on, again);
    // These open with a game, which begins with the first thing that the person does in it.
    begins::<oxiflipper_tetris::Tetris>(EMPTY, &[Left], &[Back, Ok, Right], &[Back, Down, Ok, Left]);
    begins::<oxiflipper_game_2048::Game2048>(
        EMPTY,
        &[Left, Down],
        &[Back, Ok, Right, Up],
        &[Back, Down, Ok, Left, Down],
    );
    begins::<oxiflipper_tictactoe::TicTacToe>(EMPTY, &[Ok], &[Back, Ok, Up, Ok], &[Back, Down, Ok, Ok]);
    begins::<oxiflipper_bomberduck::Bomberduck>(LEVEL, &[Up], &[Back, Ok, Up], &[Back, Down, Ok, Up]);
    // The first key goes past the deal.
    begins::<oxiflipper_solitaire::Solitaire>(EMPTY, &[Ok, Left], &[Back, Ok, Left], &[Back, Down, Ok, Ok, Left]);
}

#[test]
fn a_saved_game_of_doom_goes_on_and_is_not_another_one() {
    let mut stage = Stage::<oxiflipper_doom::Doom>::new(Slot::new(EMPTY), Language::English, Turn::Landscape);
    assert_eq!(stage.deeds(), []);
    press(&mut stage, &[Key::Ok, Key::Back, Key::Back]);
    assert_eq!((stage.deeds(), stage.has_left()), (&[Deed::Played][..], true));
    let mut next = Stage::<oxiflipper_doom::Doom>::new(stage.slot().clone(), Language::English, Turn::Landscape);
    next.press(Key::Ok);
    assert_eq!(next.deeds(), []);
}

fn after<A: App + 'static>(scene: &str) -> Vec<Deed> {
    let scene = A::SCENES.iter().find(|other| other.name == scene).expect("a scene");
    Stage::<A>::play(scene, Language::English, Turn::Landscape).deeds().to_vec()
}

#[test]
fn what_was_won_or_saved_is_told() {
    assert_eq!(after::<oxiflipper_solitaire::Solitaire>("solved"), [Deed::Won]);
    assert_eq!(after::<oxiflipper_blackjack::Blackjack>("won"), [Deed::Won]);
    assert_eq!(after::<oxiflipper_blackjack::Blackjack>("over 21"), []);
    assert_eq!(after::<oxiflipper_color_guess::ColorGuess>("found"), [Deed::Played, Deed::Won]);
    let saved = after::<oxiflipper_ibutton_converter::IButtonConverter>("it is saved");
    assert_eq!(saved, [Deed::SavedTyped(Kind::ContactKey)]);
}
