// SPDX-License-Identifier: GPL-3.0-only

//! What an app hears of its questions, and the file that it takes over from an older place.

mod common;

use std::cell::Cell;

use oxiflipper_design::{Fit, Key, Line, Touch, Turn, View};
use oxiflipper_kit::{About, Answer, App, Ask, Card, Change, Language, OldFile, Rights, Scene, With};
use oxiflipper_stage::{Slot, Stage};

type Question = fn() -> Ask;

thread_local! {
    /// What OK asks.
    static ASK: Cell<Option<Question>> = const { Cell::new(None) };
}

struct Form {
    /// What was there when it opened.
    game: usize,
    heard: Vec<String>,
}

impl App for Form {
    const ABOUT: About = common::ABOUT;
    const OLD_FILE: Option<OldFile> = Some(OldFile { from: "apps/Games/game.save", to: "game.save" });
    const SCENES: &'static [Scene] = &[];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self { game: with.files.read("game.save", 0, &mut [0; 8]).unwrap_or(0), heard: Vec::new() }
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&common::screen("Form"));
    }

    fn touch(&mut self, _touch: Touch, is_ok: bool, _with: &mut With<'_>) -> Change {
        ASK.get().filter(|_| is_ok).map_or(Change::Stay, |ask| Change::Ask(ask()))
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        self.heard.push(match answer {
            Answer::Text(text) => format!("text {text}."),
            Answer::Secret(text) => format!("secret {text}."),
            Answer::Number(number) => number.to_string(),
            Answer::OneOf { file, left } => {
                let is_read = with.files.read(file.as_str(), 0, &mut [0; 4]).is_ok();
                format!("{} {left} {is_read}", file.as_str())
            }
            other => format!("{other:?}"),
        });
        Change::Returned
    }
}

fn asked(turn: Turn, slot: Slot, ask: Question) -> Stage<Form> {
    ASK.set(Some(ask));
    let mut stage = Stage::new(slot, Language::English, turn);
    stage.press(Key::Ok);
    stage
}

fn no_files() -> Slot {
    Slot::new(Card::In(&[]))
}

#[test]
fn only_a_name_loses_its_spaces() {
    let text: [(Question, &str); 3] = [
        (|| Ask::Text { title: "Text", longest: 40, text: Line::default() }, "text a b."),
        (|| Ask::Exact { title: "Text", longest: 40, text: Line::default() }, "text  a  b ."),
        (|| Ask::Secret { title: "Text", longest: 40 }, "secret  a  b ."),
    ];
    for (ask, heard) in text {
        for turn in [Turn::Landscape, Turn::Portrait] {
            let mut stage = asked(turn, no_files(), ask);
            stage.type_text(" a  b ");
            assert_eq!(stage.app().heard, [heard]);
        }
    }
}

#[test]
fn a_number_goes_from_one_end_of_an_i32_to_the_other() {
    let ask: Question = || Ask::Number { title: "Number", least: i32::MIN, most: i32::MAX, number: -5, unit: "" };
    let mut stage = asked(Turn::Landscape, no_files(), ask);
    stage.press(Key::Ok);
    for number in ["-2147483648", "2147483647", "0"] {
        stage.press(Key::Ok);
        stage.type_text(number);
    }
    // One more in the first place is more than there is, so OK does nothing until it is away again.
    [Key::Ok, Key::Up, Key::Up, Key::Up, Key::Ok, Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.app().heard, ["-5", "-2147483648", "2147483647", "0", "-2000000005"]);
}

#[test]
fn several_files_come_in_the_order_in_which_they_were_chosen() {
    let mut slot = no_files();
    for name in ["/ext/subghz/A.sub", "/ext/subghz/home/Garage.sub", "/ext/subghz/home/Gate.sub"] {
        slot.put(name, name.as_bytes());
    }
    let ask: Question = || {
        let (title, empty) = ("Signals", "Read one first");
        Ask::Several { title, ends: &[".sub"], empty, top: "/ext/subghz", most: 2 }
    };
    let mut stage = asked(Turn::Portrait, slot, ask);
    stage.allow(Rights::NONE);
    // The folder, and in it the second file. The third is one too many.
    [Key::Ok, Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
    [Key::Back, Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert!(stage.draw().fit() == Fit::Whole);
    [Key::Up, Key::Ok, Key::Ok].into_iter().for_each(|key| stage.press(key));
    // Back goes up and keeps what was chosen, and the first row hands it over.
    [Key::Back, Key::Up, Key::Ok].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.app().heard, ["/ext/subghz/home/Gate.sub 1 true", "/ext/subghz/A.sub 0 true"]);

    stage.press(Key::Ok);
    [Key::Down, Key::Ok, Key::Back].into_iter().for_each(|key| stage.press(key));
    assert_eq!(stage.app().heard.last().map(String::as_str), Some("Nothing"));
}

#[test]
fn a_file_from_an_older_place_is_moved_when_there_is_no_new_one() {
    const OLD: &str = "/ext/apps/Games/game.save";
    let open = |change: fn(&mut Slot)| {
        let mut slot = no_files();
        slot.put(OLD, b"old");
        change(&mut slot);
        Stage::<Form>::new(slot, Language::English, Turn::Landscape)
    };
    let moved = open(|_| {});
    assert_eq!((moved.app().game, moved.slot().text("game.save"), moved.slot().text(OLD)), (3, Some("old"), None));
    let both = open(|slot| slot.put("game.save", b"newer"));
    assert_eq!((both.app().game, both.slot().text(OLD)), (5, Some("old")));
    let no_card = open(|slot| slot.writes = Some(0));
    assert_eq!((no_card.app().game, no_card.slot().text(OLD)), (0, Some("old")));
}
