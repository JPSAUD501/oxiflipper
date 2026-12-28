// SPDX-License-Identifier: GPL-3.0-only

//! What an app does with the light, the motor and the light of the display, and what goes back when something else is on
//! the screen or the app closes.

use crate::common;

use oxiflipper_design::{Content, Fit, HOLD, Key, Touch, Turn, View};
use oxiflipper_kit::{About, App, Ask, BEATS, Battery, Card, Change, Deed, Glow, Language, NoRandom, Rgb, Scene, With};
use oxiflipper_stage::{Body, Slot, Stage};

/// It opens with a red light that holds the charge back, and a darker display. OK blinks and vibrates, Down does it once
/// in half a second, and Right asks for a number.
struct Lamp {
    key: Result<[u8; 4], NoRandom>,
    battery: Battery,
    took: usize,
    beats: Option<u32>,
}

impl App for Lamp {
    const ABOUT: About = common::ABOUT;
    const SCENES: &'static [Scene] = &[];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        with.device.light(Some(Glow::new(Rgb::RED).holding_charge()));
        with.device.backlight(Some(40));
        let mut key = [0; 4];
        let key = with.device.random_bytes(&mut key).map(|()| key);
        Self { key, battery: with.battery, took: 0, beats: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        match self.key {
            Ok(_) => show(&common::screen("Lamp")),
            Err(none) => show(&View::new("Test", Content::Message(none.message(language)))),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match touch {
            _ if is_ok => {
                with.device.blink(Rgb::GREEN, 10_000);
                self.took = with.device.vibrate(&[100, 50, 5_000]);
                with.device.did(Deed::Played);
            }
            Touch::Press(Key::Down) => self.beats = Some(with.now),
            Touch::Press(Key::Right) => {
                return Change::Ask(Ask::Number { title: "Test", least: 1, most: 9, number: 5, unit: "" });
            }
            _ => return Change::Stay,
        }
        Change::Moved
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }

    fn wakes(&self) -> Option<u32> {
        self.beats
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.beats = self.beats.map(|then| then.wrapping_add(500));
        self.took = with.device.vibrate(&[10; BEATS + 1]);
        with.device.light(Some(Glow::new(Rgb::BLUE)));
        Change::Stay
    }
}

fn stage() -> Stage<Lamp> {
    Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape)
}

/// What the app has of the device right now.
fn has(stage: &Stage<Lamp>) -> (Option<Rgb>, bool, Option<u8>) {
    (stage.light(), stage.holds_charge(), stage.backlight())
}

const NOTHING: (Option<Rgb>, bool, Option<u8>) = (None, false, None);

#[test]
fn what_an_app_sets_comes_back_and_what_it_does_once_does_not() {
    let mut stage = stage();
    let own = (Some(Rgb::RED), true, Some(40));
    assert_eq!(has(&stage), own);
    for cover in [(Key::Back, HOLD + 10), (Key::Right, 60)] {
        stage.tap(Key::Ok);
        stage.wait(200);
        assert_eq!((stage.light(), stage.app().took), (Some(Rgb::GREEN), 3));
        stage.hold(cover.0, cover.1);
        assert_eq!(has(&stage), NOTHING);
        let [.., first, last] = stage.shaken() else { panic!("it vibrated twice") };
        assert_eq!((first.until - first.from, last.from - first.until), (100, 50));
        assert!(last.until - last.from < 1_000, "it stopped as the screen was covered");
        let count = stage.shaken().len();
        stage.press(Key::Back);
        assert_eq!((has(&stage), stage.shaken().len()), (own, count));
    }
    stage.tap(Key::Ok);
    stage.tap(Key::Back);
    assert!(stage.has_left());
    assert_eq!(has(&stage), NOTHING);
    assert!(stage.shaken().last().is_some_and(|last| last.until - last.from < 1_000));
    assert_eq!(stage.deeds(), [Deed::Played; 3]);
}

#[test]
fn a_covered_app_sets_its_light_for_later_and_vibrates_nothing() {
    let mut stage = stage();
    stage.press(Key::Down);
    assert_eq!((stage.light(), stage.app().took), (Some(Rgb::BLUE), BEATS));
    stage.hold(Key::Back, HOLD + 10);
    let count = stage.shaken().len();
    stage.wait(2_000);
    assert_eq!((has(&stage), stage.app().took, stage.shaken().len()), (NOTHING, 0, count));
    stage.press(Key::Back);
    assert_eq!(has(&stage), (Some(Rgb::BLUE), false, Some(40)));
}

#[test]
fn random_bytes_are_those_of_the_chip_or_none() {
    let battery = Battery { percent: None, is_charging: true };
    for (random, key) in [(vec![7, 8, 9], Ok([7, 8, 9, 7])), (Vec::new(), Err(NoRandom))] {
        for (language, turn) in [(Language::English, Turn::Landscape), (Language::Portuguese, Turn::Portrait)] {
            let body = Body::new(battery, random.clone());
            let stage = Stage::<Lamp>::with_body(Slot::new(Card::In(&[])), body, language, turn);
            assert_eq!((stage.app().key, stage.app().battery), (key, battery));
            assert!(stage.draw().fit() == Fit::Whole);
        }
    }
}
