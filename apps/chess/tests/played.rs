// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_chess::Chess;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Trouble};
use oxiflipper_stage::{Slot, Stage};

const GAME: &str = "board_fen.txt";
const COPY: &str = "board_fen.bak";
const SETTINGS: &str = "settings.txt";
const MATE_IN_ONE: &str = "6k1/5ppp/8/8/8/8/4R3/6K1 w - - 0 40\n";
const PROMOTES: &str = "6k1/4P1pp/8/8/8/7P/5PP1/6K1 w - - 0 40\n";
/// Longer than the first level thinks.
const ANSWERED: u32 = 10_000;

fn stage(files: &[(&str, &str)]) -> Stage<Chess> {
    let mut slot = Slot::new(Card::In(&[]));
    for (name, text) in files {
        slot.put(name, text.as_bytes());
    }
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn settings(white: &str, black: &str, has_signals: bool) -> String {
    format!(
        "Filetype: Oxiflipper Chess Settings\nVersion: 1\nWhite: {white}\nBlack: {black}\nSound: {has_signals}\n\
         Vibration: {has_signals}\n"
    )
}

fn press(stage: &mut Stage<Chess>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

fn saved(stage: &Stage<Chess>) -> &str {
    stage.slot().text(GAME).expect("a game on the card")
}

/// Whose turn it is on the card.
fn turn(stage: &Stage<Chess>) -> &str {
    saved(stage).split(' ').nth(1).expect("a turn")
}

#[test]
fn the_flipper_answers_and_the_game_is_there_the_next_time() {
    let mut first = stage(&[]);
    press(&mut first, &[Key::Ok, Key::Up, Key::Up]);
    first.tap(Key::Ok);
    assert_eq!(saved(&first), "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1\n");
    assert_eq!(first.slot().text(COPY), Some(saved(&first)));
    // It was left while the Flipper thought.
    let mut again = stage(&[(GAME, saved(&first))]);
    again.wait(ANSWERED);
    assert_eq!(turn(&again), "w");
    assert!(saved(&again).ends_with(" 2\n"));
}

#[test]
fn nothing_moves_while_the_list_is_open() {
    let mut stage = stage(&[]);
    press(&mut stage, &[Key::Ok, Key::Up, Key::Up]);
    stage.tap(Key::Ok);
    stage.press(Key::Back);
    stage.wait(ANSWERED);
    assert_eq!(turn(&stage), "b");
    stage.press(Key::Ok);
    stage.wait(ANSWERED);
    assert_eq!(turn(&stage), "w");
}

#[test]
fn a_pawn_becomes_what_the_person_says_and_not_before() {
    let two = settings("Person", "Person", true);
    let mut stage = stage(&[(GAME, PROMOTES), (SETTINGS, &two)]);
    press(&mut stage, &[Key::Up, Key::Up, Key::Up, Key::Up, Key::Up, Key::Ok, Key::Up, Key::Ok]);
    stage.press(Key::Back);
    assert_eq!(saved(&stage), PROMOTES);
    // The pawn is still picked.
    press(&mut stage, &[Key::Ok, Key::Up, Key::Ok]);
    assert_eq!(saved(&stage), "4N1k1/6pp/8/8/8/7P/5PP1/6K1 b - - 0 40\n");
}

#[test]
fn the_board_turns_for_a_person_with_black() {
    let mut stage = stage(&[(SETTINGS, &settings("Level 1", "Person", true))]);
    stage.wait(ANSWERED);
    assert_eq!(turn(&stage), "b");
    press(&mut stage, &[Key::Ok, Key::Up, Key::Up]);
    stage.tap(Key::Ok);
    let rows: Vec<_> = saved(&stage).split('/').collect();
    assert_eq!((rows[1], rows[3]), ("pppp1ppp", "4p3"));
}

#[test]
fn the_flipper_against_itself_begins_with_a_key_and_plays_on() {
    let mut stage = stage(&[(SETTINGS, &settings("Level 1", "Level 1", true))]);
    stage.wait(ANSWERED);
    assert_eq!(stage.slot().text(GAME), None);
    stage.press(Key::Ok);
    stage.wait(ANSWERED);
    let number = saved(&stage).trim_end().rsplit(' ').next().and_then(|number| number.parse::<u32>().ok());
    assert!(number > Some(3), "{}", saved(&stage));
}

#[test]
fn the_end_is_felt_and_stays_until_it_was_seen() {
    for (has_signals, felt) in [(true, 1 + 4), (false, 0)] {
        let mut stage = stage(&[(GAME, MATE_IN_ONE), (SETTINGS, &settings("Person", "Level 1", has_signals))]);
        press(&mut stage, &[Key::Ok, Key::Up, Key::Up, Key::Up, Key::Up, Key::Up, Key::Up]);
        stage.tap(Key::Ok);
        let end = saved(&stage).to_owned();
        assert_eq!(end, "4R1k1/5ppp/8/8/8/8/8/6K1 b - - 1 40\n");
        stage.tap(Key::Ok);
        assert_eq!(saved(&stage), end);
        stage.wait(2_000);
        assert_eq!(stage.shaken().len(), felt);
        assert_eq!(!stage.samples().is_empty(), has_signals);
        stage.press(Key::Ok);
        assert!(saved(&stage).ends_with(" w KQkq - 0 1\n"));
    }
}

#[test]
fn what_was_chosen_is_there_the_next_time() {
    let mut stage = stage(&[]);
    // Black is the second level, and there is no vibration.
    press(&mut stage, &[Key::Back, Key::Down, Key::Down, Key::Down, Key::Right, Key::Down, Key::Down, Key::Ok]);
    let kept = stage.slot().text(SETTINGS).expect("settings");
    assert_eq!(kept, settings("Person", "Level 2", true).replace("Vibration: true", "Vibration: false"));
}

#[test]
fn a_game_that_the_card_did_not_take_is_saved_as_the_app_closes() {
    let mut stage = stage(&[]);
    stage.change_slot(|slot| slot.trouble = Some(Trouble::Full));
    press(&mut stage, &[Key::Ok, Key::Up, Key::Up]);
    stage.tap(Key::Ok);
    assert_eq!(stage.slot().text(GAME), None);
    stage.change_slot(|slot| slot.trouble = None);
    stage.tap(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(turn(&stage), "b");
}

#[test]
fn a_file_that_is_no_game_stays_until_a_move_and_the_copy_goes_on() {
    let mut stage = stage(&[(GAME, "not a game\n"), (COPY, MATE_IN_ONE)]);
    assert_eq!(saved(&stage), "not a game\n");
    press(&mut stage, &[Key::Ok, Key::Up]);
    stage.tap(Key::Ok);
    assert_eq!(saved(&stage), "6k1/5ppp/8/8/8/4R3/8/6K1 b - - 1 40\n");
}
