// SPDX-License-Identifier: GPL-3.0-only

//! What becomes of a song and its files, by the keys that a person presses.

use oxiflipper_design::{Fit, Frame, Moment, Turn};
use oxiflipper_kit::Card;
use oxiflipper_stage::{Slot, Stage};

use super::*;

type On = Stage<FlizzerTracker>;

fn stage(slot: Slot) -> On {
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn press(stage: &mut On, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

fn bytes(of: &On) -> Vec<u8> {
    file::bytes_of(&of.app().song)
}

const EXAMPLE: &[Key] = &[Key::Up, Key::Up, Key::Up, Key::Ok];
const OPEN: &[Key] = &[Key::Down, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok, Key::Ok];
const SAVE: &[Key] = &[Key::Down, Key::Down, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok];

#[test]
fn a_song_that_was_saved_opens_as_it_was() {
    let mut one = stage(Slot::new(Card::In(&[])));
    press(&mut one, EXAMPLE);
    press(&mut one, SAVE);
    one.type_text("Joy");
    let saved = one.slot().bytes("Joy.fzt").expect("it is on the card").to_vec();
    assert_eq!(saved, bytes(&one));

    let mut other = stage(one.slot().clone());
    press(&mut other, OPEN);
    assert_eq!(bytes(&other), saved);
    // It is saved in its own file from then on, and asks for no name.
    press(&mut other, &[Key::Down, Key::Ok, Key::Ok, Key::Up, Key::Back, Key::Back]);
    press(&mut other, &[Key::Down, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok, Key::Ok]);
    assert_ne!(bytes(&other), saved);
    assert_eq!(other.slot().bytes("Joy.fzt"), Some(bytes(&other).as_slice()));
    assert_eq!(other.slot().names().collect::<Vec<_>>(), ["Joy.fzt"]);
}

#[test]
fn what_was_not_saved_is_there_the_next_time() {
    let mut one = stage(Slot::new(Card::In(&[])));
    press(&mut one, EXAMPLE);
    press(&mut one, SAVE);
    one.type_text("Joy");
    let mut one = stage(one.slot().clone());
    press(&mut one, OPEN);
    // A note more, and then the app is closed without a word about it.
    press(&mut one, &[Key::Down, Key::Ok, Key::Ok, Key::Up, Key::Back, Key::Back, Key::Back]);
    assert!(one.has_left());
    let changed = bytes(&one);

    let mut other = stage(one.slot().clone());
    assert_eq!(bytes(&other), changed);
    assert_eq!(other.app().file.as_ref().map(Line::as_str), Some("Joy.fzt"));
    press(&mut other, &[Key::Ok]);
    press(&mut other, SAVE);
    assert_eq!(other.slot().bytes("Joy.fzt"), Some(changed.as_slice()));
    assert_eq!(other.slot().names().collect::<Vec<_>>(), ["Joy.fzt"], "what was kept is not needed any more");
}

#[test]
fn a_file_that_does_not_open_leaves_the_song_alone() {
    let mut whole = stage(Slot::new(Card::In(&[])));
    press(&mut whole, EXAMPLE);
    let example = bytes(&whole);
    for bad in [&example[..example.len() - 1], b"FZT!SONG\x02", b"RIFF"] {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put("Bad.fzt", bad);
        let mut stage = stage(slot);
        press(&mut stage, EXAMPLE);
        press(&mut stage, OPEN);
        assert!(matches!(stage.app().over, Some(Cover::Told(Notice::File(_)))));
        assert_eq!(bytes(&stage), example);
    }
}

#[test]
fn an_instrument_goes_from_one_song_to_another() {
    let mut one = stage(Slot::new(Card::In(&[])));
    press(&mut one, EXAMPLE);
    // The bass, and the last row of it.
    press(&mut one, &[Key::Down, Key::Down, Key::Down, Key::Ok, Key::Down, Key::Ok, Key::Up, Key::Ok]);
    one.type_text("Bass");
    assert_eq!(one.slot().names().collect::<Vec<_>>(), ["instruments/Bass.fzi"]);
    let bass = one.app().song.instrument(1).cloned();

    let file = "/ext/apps_data/flizzer_tracker/instruments/Bass.fzi";
    let other = On::with_file(one.slot().clone(), file, Language::English, Turn::Landscape);
    assert_eq!(other.app().song.instrument(0).cloned(), bass);
}

#[test]
fn a_pattern_is_cut_and_pasted_and_nothing_else_moves() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    press(&mut stage, EXAMPLE);
    let before = stage.app().song.clone();
    press(&mut stage, &[Key::Down, Key::Ok, Key::Ok]);
    let menu = |stage: &mut On, downs: usize| {
        stage.hold(Key::Ok, 600);
        stage.wait(700);
        (0..downs).for_each(|_| stage.press(Key::Down));
        stage.press(Key::Ok);
    };
    // The lead is in pattern 1 and the bass in pattern 4, and with the cursor on the note there are three rows more.
    menu(&mut stage, 5);
    stage.hold(Key::Right, 400);
    stage.wait(700);
    assert_eq!(stage.app().cursor.channel(), 1);
    let down = if stage.app().cursor.field().is_note() { 6 } else { 4 };
    menu(&mut stage, down);
    press(&mut stage, &[Key::Down, Key::Ok]);

    let after = &stage.app().song;
    assert!(after.is_empty(1));
    assert_eq!(after.pattern(4), before.pattern(1));
    let others = (0..after.patterns()).filter(|pattern| ![1, 4].contains(pattern));
    assert!(others.into_iter().all(|pattern| after.pattern(pattern) == before.pattern(pattern)));
}

#[test]
fn the_song_is_heard_until_somebody_stops_it() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    press(&mut stage, EXAMPLE);
    press(&mut stage, &[Key::Ok]);
    // Four positions of 64 rows take 31 seconds, and then it begins again.
    stage.wait(32_000);
    assert!(stage.is_sounding() && stage.app().player.position == 0);
    assert!(stage.samples().iter().any(|sample| sample.unsigned_abs() > 2_000));
    press(&mut stage, &[Key::Back]);
    assert!(!stage.is_sounding() && stage.app().place == Place::Grid);
}

/// Nobody gets to all of them in the pictures.
#[test]
fn every_effect_and_every_message_fits() {
    let stage = stage(Slot::new(Card::In(&[])));
    for language in [Language::English, Language::Portuguese] {
        let words = WORDS.of(language);
        for turn in [Turn::Landscape, Turn::Portrait] {
            let fits = |view: &View<'_>| {
                let mut frame = Frame::new();
                view.draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
                frame.fit() == Fit::Whole
            };
            for (at, effect) in effects::all(true).iter().enumerate() {
                let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                    stage.app().show_row(list::Item::Effect(at), language, show);
                };
                let list = List { count: 1, selected: 0, row: &row, empty: None };
                assert!(fits(&View::new(words.effect, Content::List(list))), "{}", effect.name.of(language));
            }
            for notice in [Notice::NoRoom, Notice::OrderFull, Notice::InstrumentsFull] {
                let show = &mut |view: &View<'_>| assert!(fits(view));
                stage.app().show_over(&Cover::Told(notice), language, show);
            }
        }
    }
}
