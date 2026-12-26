// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_color_guess::ColorGuess;
use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Rgb};
use oxiflipper_stage::{Slot, Stage};

const FILE: &str = "color_guess.conf";

fn after(card: Card, keys: &[Key]) -> Stage<ColorGuess> {
    let mut stage = Stage::new(Slot::new(card), Language::English, Turn::Landscape);
    keys.iter().for_each(|key| stage.press(*key));
    stage
}

/// Momentum's app writes the same bytes.
#[test]
fn the_settings_are_in_the_file_of_momentum() {
    let stage = after(Card::In(&[]), &[Key::Ok, Key::Down, Key::Down, Key::Down, Key::Ok]);
    let kept = "Filetype: Color Guess Config File\nVersion: 1\nHaptic: 0\nLed: 1\nSaveSettings: 1\n";
    assert_eq!(stage.slot().text(FILE), Some(kept));
}

#[test]
fn a_file_that_says_so_is_left_alone() {
    const LEFT: &str = "Filetype: Color Guess Config File\nVersion: 1\nHaptic: 1\nLed: 1\nSaveSettings: 0\n";
    let stage = after(Card::In(&[(FILE, LEFT)]), &[Key::Ok, Key::Down, Key::Down, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().text(FILE), Some(LEFT));
}

/// The other setting of a card that comes later is not the one that the app opened with.
#[test]
fn only_the_setting_that_was_changed_is_written() {
    const DARK: &str = "Filetype: Color Guess Config File\nVersion: 1\nHaptic: 1\nLed: 0\nSaveSettings: 1\n";
    let mut stage = after(Card::Out, &[Key::Ok, Key::Down, Key::Down, Key::Down]);
    stage.change_slot(|slot| *slot = Slot::new(Card::In(&[(FILE, DARK)])));
    stage.press(Key::Ok);
    assert_eq!(stage.slot().text(FILE), Some(DARK.replace("Haptic: 1", "Haptic: 0").as_str()));
}

#[test]
fn a_round_and_a_color_of_their_own_are_there_the_next_time() {
    let keys = [Key::Ok, Key::Down, Key::Ok, Key::Up, Key::Back, Key::Up, Key::Ok, Key::Down, Key::Back];
    let mut stage = after(Card::In(&[]), &keys);
    let options = stage.draw();
    [Key::Back, Key::Back].into_iter().for_each(|key| stage.press(key));
    assert!(stage.has_left());
    let mut next = Stage::<ColorGuess>::new(stage.slot().clone(), Language::English, Turn::Landscape);
    // The round is the first thing on the list now, and the color comes after "Guess a color".
    [Key::Ok, Key::Ok, Key::Back].into_iter().for_each(|key| next.press(key));
    assert!(next.draw() == options);
    let round = |stage: &Stage<ColorGuess>| {
        let text = stage.slot().text("game.txt").expect("a game").to_owned();
        text.lines().filter(|line| !line.starts_with("Time")).map(str::to_owned).collect::<Vec<_>>()
    };
    assert!(round(&stage).contains(&"Made: 10 00 00".to_owned()) && round(&stage).len() == 6);
    assert_eq!(round(&next), round(&stage));
}

/// The first color is 00E090, so more green is closer to it and more red is farther.
#[test]
fn a_farther_guess_is_felt_for_longer() {
    let mut stage = after(Card::In(&[]), &[Key::Ok, Key::Ok, Key::Right, Key::Right, Key::Up]);
    assert_eq!((stage.felt(), stage.shaken().len()), (1, 0));
    [Key::Left, Key::Up].into_iter().for_each(|key| stage.press(key));
    let felt: Vec<_> = stage.shaken().iter().map(|shaken| shaken.until - shaken.from).collect();
    assert_eq!((stage.felt(), felt), (1, vec![100]));
}

#[test]
fn the_time_stands_still_in_a_pause() {
    let mut stage = after(Card::In(&[]), &[Key::Ok, Key::Ok]);
    stage.tap(Key::Back);
    stage.wait(60_000);
    let mut other = after(Card::In(&[]), &[Key::Ok, Key::Ok]);
    other.tap(Key::Back);
    for stage in [&mut stage, &mut other] {
        // Out to the first list and back into the round.
        [Key::Back, Key::Ok].into_iter().for_each(|key| stage.press(key));
    }
    assert!(stage.draw() == other.draw());
}

#[test]
fn the_light_has_the_color_for_as_long_as_a_round_is_there() {
    // The color of the first round, as "The answer" tells it.
    let mut stage = after(Card::In(&[]), &[Key::Ok]);
    assert_eq!((stage.light(), stage.holds_charge()), (None, false));
    stage.press(Key::Ok);
    assert_eq!((stage.light(), stage.holds_charge()), (Some(Rgb::new(0x00, 0xE0, 0x90)), true));
    [Key::Back, Key::Back].into_iter().for_each(|key| stage.press(key));
    assert_eq!((stage.light(), stage.holds_charge()), (None, false));
}
