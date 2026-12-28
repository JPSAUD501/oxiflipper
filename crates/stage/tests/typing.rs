// SPDX-License-Identifier: GPL-3.0-only

//! What gets to a computer, and what ends it.

use crate::common;

use oxiflipper_design::{Action, Fit, HOLD, Key, Name, Touch, Turn, View};
use oxiflipper_kit::{
    About, Answer, App, Ask, Card, Change, End, Language, Right, Rights, Scene, Stroke, Through, Typed, With,
};
use oxiflipper_stage::{Slot, Stage};

/// More than two pieces, and one letter that no American keyboard has.
const TEXT: &str =
    "The quick brown fox jumps over the lazy dog. A coração. The quick brown fox jumps over the lazy dog.";

/// OK types the text, and its picture says so. Up does it too, and nothing says that. It never takes no for an answer.
struct Typist {
    heard: Vec<Typed>,
    through: Through,
}

impl Typist {
    fn ask(&self) -> Change {
        let count = TEXT.chars().count() as u32;
        Change::Ask(Ask::Type { title: "Password", through: self.through, count })
    }
}

impl App for Typist {
    const ABOUT: About = common::ABOUT;
    const RIGHTS: Rights = Rights::NONE.with(Right::Keyboard);
    const SCENES: &'static [Scene] = &[];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { heard: Vec::new(), through: Through::Cable }
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let action = Some(Action::press("Type").sends());
        show(&View { title: Name("Mail").into(), action, ..common::screen("Password") });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _with: &mut With<'_>) -> Change {
        match touch {
            _ if is_ok => self.ask(),
            Touch::Press(Key::Up) => self.ask(),
            Touch::Press(Key::Down) => {
                self.through = Through::Bluetooth;
                Change::Moved
            }
            _ => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }

    fn strokes(&mut self, from: u32, into: &mut [Stroke], _with: &mut With<'_>) -> usize {
        let letters = into.iter_mut().zip(TEXT.chars().skip(from as usize));
        letters.map(|(stroke, letter)| *stroke = Stroke::Letter(letter)).count()
    }

    fn answered(&mut self, answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        let Answer::Typed(typed) = answer else { return Change::Returned };
        self.heard.push(typed);
        if typed.end == End::NotAllowed { self.ask() } else { Change::Returned }
    }
}

fn stage(is_there: bool) -> Stage<Typist> {
    let mut stage = Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.connect(Through::Cable, is_there);
    stage
}

fn typed(stage: &Stage<Typist>) -> String {
    let letter = |stroke: &Stroke| if let Stroke::Letter(letter) = stroke { Some(*letter) } else { None };
    stage.typed().iter().filter_map(letter).collect()
}

#[test]
fn a_text_gets_to_the_computer_whole_as_soon_as_there_is_one() {
    let mut stage = stage(false);
    stage.press(Key::Ok);
    stage.wait(5_000);
    assert!(stage.typed().is_empty() && stage.app().heard.is_empty());
    stage.connect(Through::Cable, true);
    stage.wait(5_000);
    assert_eq!(typed(&stage), TEXT.replace(['ç', 'ã'], ""));
    let count = TEXT.chars().count() as u32;
    assert_eq!(stage.app().heard, [Typed { end: End::Whole, count, left_out: 2 }]);
}

#[test]
fn typing_stops_and_does_not_go_on_by_itself() {
    type Way = fn(&mut Stage<Typist>);
    let ways: [(End, Way); 3] = [
        (End::Stopped, |stage| stage.press(Key::Back)),
        (End::Stopped, |stage| stage.hold(Key::Back, HOLD + 10)),
        (End::Lost, |stage| stage.connect(Through::Cable, false)),
    ];
    for (end, way) in ways {
        let mut stage = stage(true);
        stage.tap(Key::Ok);
        let count = stage.typed().len();
        assert!(count > 0);
        way(&mut stage);
        stage.wait(TAP);
        assert_eq!(stage.typed().len(), count, "nothing is typed from the moment on that Back is down");
        assert_eq!(stage.app().heard, [Typed { end, count: count as u32, left_out: 0 }]);
        stage.connect(Through::Cable, true);
        stage.wait(5_000);
        assert_eq!(stage.typed().len(), count);
        assert!(!stage.has_left());
    }
}

const TAP: u32 = 60;

#[test]
fn nobody_types_for_who_forgot_that_they_asked() {
    let mut stage = stage(false);
    stage.press(Key::Ok);
    stage.wait(121_000);
    stage.connect(Through::Cable, true);
    stage.wait(5_000);
    assert_eq!(stage.app().heard, [Typed { end: End::Lost, count: 0, left_out: 0 }]);
    assert!(stage.typed().is_empty());
}

#[test]
fn an_app_types_only_with_the_right_to_it_and_a_key_that_says_so() {
    let refused = |stage: &Stage<Typist>| {
        let heard = &stage.app().heard;
        !heard.is_empty() && heard.iter().all(|typed| typed.end == End::NotAllowed) && stage.typed().is_empty()
    };
    let mut other_key = stage(true);
    other_key.press(Key::Up);
    assert!(refused(&other_key));
    let mut no_right = stage(true);
    no_right.allow(Rights::NONE);
    no_right.press(Key::Ok);
    assert!(refused(&no_right));
}

#[test]
fn its_pictures_can_be_read() {
    for language in [Language::English, Language::Portuguese] {
        for (turn, through) in [Turn::Landscape, Turn::Portrait]
            .into_iter()
            .flat_map(|turn| [Through::Cable, Through::Bluetooth].map(|through| (turn, through)))
        {
            let mut stage = Stage::<Typist>::new(Slot::new(Card::In(&[])), language, turn);
            if through == Through::Bluetooth {
                stage.press(Key::Down);
            }
            stage.press(Key::Ok);
            assert!(stage.draw().fit() == Fit::Whole, "it waits: {language:?}, {turn:?}, {through:?}");
            stage.connect(through, true);
            stage.wait(TAP);
            assert!(!stage.typed().is_empty());
            assert!(stage.draw().fit() == Fit::Whole, "it types: {language:?}, {turn:?}");
        }
    }
}
