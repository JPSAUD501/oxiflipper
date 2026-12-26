// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Fit, Frame, HOLD, Icon, Key, Message, Moment, Picture, Signal, Turn, View};
use oxiflipper_flipp_pomodoro::{Pomodoro, hints, stage::Kind};
use oxiflipper_kit::{Card, Language, Rgb};
use oxiflipper_stage::{Slot, Stage};

const SETTINGS: &str = "pomodoro_timer.conf";

fn stage(settings: &[u8]) -> Stage<Pomodoro> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(SETTINGS, settings);
    Stage::new(slot, Language::English, Turn::Landscape)
}

/// The settings that the app makes of a file, once one more minute of focus has them saved.
fn saved(settings: &[u8]) -> Vec<u8> {
    let mut stage = stage(settings);
    [Key::Left, Key::Right, Key::Back].into_iter().for_each(|key| stage.press(key));
    stage.slot().bytes(SETTINGS).expect("it is saved").to_vec()
}

#[test]
fn the_settings_are_in_the_file_of_momentum() {
    assert_eq!(saved(&[40, 10, 20, 6]), [41, 10, 20, 6]);
    // An older version had no way to be called, and what comes after the four bytes does not count.
    assert_eq!(saved(&[40, 10, 20]), [41, 10, 20, 1]);
    assert_eq!(saved(&[40, 10, 20, 2, 9, 9]), [41, 10, 20, 2]);
    // What is there and makes no sense is as it is at first, and the same goes for a file that is too short.
    assert_eq!(saved(&[0, 10, 20, 7]), [26, 10, 20, 1]);
    assert_eq!(saved(&[40, 10]), [26, 5, 30, 1]);
}

#[test]
fn a_block_that_ends_behind_the_lock_calls_and_counts() {
    // A minute each, and the soft beep, which nobody hears while something covers the app.
    let mut stage = stage(&[1, 1, 1, 5]);
    stage.press(Key::Ok);
    // In the menu, so it ends on another page too.
    stage.press(Key::Back);
    // The lock is the first row of the panel.
    stage.hold(Key::Back, HOLD + 10);
    stage.press(Key::Ok);
    stage.wait(50_000);
    assert!(!stage.said().contains(&Signal::Attention.pattern()));
    stage.wait(12_000);
    assert!(stage.said().contains(&Signal::Attention.pattern()));
    let session = stage.slot().text("session.txt").expect("it is saved as it ends");
    assert!(session.contains("\nFinished: 1\nStage: 1\n"), "{session}");
}

#[test]
fn the_call_of_the_light_blinks_until_there_is_a_key() {
    let mut stage = stage(&[1, 1, 1, 3]);
    stage.press(Key::Ok);
    stage.wait(60_000);
    let mut seen = Vec::new();
    for _ in 0..12 {
        stage.wait(500);
        seen.push(stage.backlight());
    }
    seen.dedup();
    assert!(seen.len() >= 6, "{seen:?}");
    while stage.backlight().is_none() {
        stage.wait(10);
    }
    // Red for the break that comes next.
    assert_eq!(stage.light(), Some(Rgb::RED));
    stage.press(Key::Up);
    assert_eq!(stage.backlight(), None);
    stage.wait(5_000);
    assert_eq!(stage.backlight(), None);
}

#[test]
fn with_the_first_way_to_be_called_the_stages_go_on_by_themselves() {
    let mut stage = stage(&[1, 1, 1, 0]);
    stage.press(Key::Ok);
    // Focus, break, focus, and a part of the next break.
    stage.wait(3 * 60_000 + 20_000);
    [Key::Back, Key::Back, Key::Back].into_iter().for_each(|key| stage.press(key));
    let session = stage.slot().text("session.txt").expect("it is saved");
    assert!(session.contains("\nFinished: 2\nStage: 3\n"), "{session}");
}

#[test]
fn it_opens_where_it_was_on_the_same_day() {
    let session = |day| {
        format!(
            "Filetype: Oxiflipper Pomodoro\nVersion: 1\nDay: {day}\nFinished: 3\nStage: 6\nMinutes: 25\nGone: 600\n"
        )
    };
    for (day, kept) in [(20_812, "Finished: 3\nStage: 6\n"), (20_811, "Finished: 0\nStage: 0\n")] {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put("session.txt", session(day).as_bytes());
        let mut stage = Stage::<Pomodoro>::new(slot, Language::English, Turn::Landscape);
        [Key::Back, Key::Back].into_iter().for_each(|key| stage.press(key));
        assert!(stage.has_left());
        let session = stage.slot().text("session.txt").expect("it is saved");
        assert!(session.contains(kept), "{session}");
    }
}

#[test]
fn every_hint_is_whole_in_both_languages_and_both_ways_to_hold_it() {
    for (language, title, another) in [(Language::English, "Hint", "Another"), (Language::Portuguese, "Dica", "Outra")]
    {
        for turn in [Turn::Landscape, Turn::Portrait] {
            for (kind, at) in
                [Kind::Focus, Kind::ShortBreak].into_iter().flat_map(|kind| (0..hints::COUNT).map(move |at| (kind, at)))
            {
                let body = hints::hint(kind, at, language);
                let message = Message { picture: Picture::Icon(Icon::Light), heading: "", body, progress: None };
                let view = View { action: Some(Action::press(another)), ..View::new(title, Content::Message(message)) };
                let mut frame = Frame::new();
                view.draw(&mut oxiflipper_design::Canvas::new(&mut frame, turn, Moment::default()));
                assert!(frame.fit() == Fit::Whole, "{body}");
            }
        }
    }
}
