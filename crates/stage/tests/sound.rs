// SPDX-License-Identifier: GPL-3.0-only

//! What is heard of an app, and when it is over.

use crate::common;

use oxiflipper_design::{HOLD, Key, Touch, Turn, View};
use oxiflipper_kit::{About, App, Ask, Card, Change, Language, NOTES, Note, Pitch, SAMPLES, Scene, With};
use oxiflipper_stage::{Heard, Slot, Stage};

fn stage<A: App + 'static>() -> Stage<A> {
    Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape)
}

/// OK plays a tune, Up adds more than there is room for, Down holds a tone, and Right asks for a number.
struct Tune {
    took: usize,
    beats: Option<u32>,
}

const LOW: Note = Note::new(Pitch::key(60), 100);
const HIGH: Note = Note::new(Pitch::key(72), 200).at(50).fading();

impl App for Tune {
    const ABOUT: About = common::ABOUT;
    const SCENES: &'static [Scene] = &[];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { took: 0, beats: None }
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&common::screen("Tune"));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        self.took = match touch {
            _ if is_ok => with.sound.play(&[LOW, Note::rest(50), HIGH]),
            Touch::Press(Key::Up) => with.sound.add(&[LOW; NOTES + 1]),
            Touch::Press(Key::Down) => with.sound.play(&[Note::held(Pitch::hertz(440)), LOW]),
            Touch::Press(Key::Left) => {
                self.beats = Some(with.now);
                0
            }
            Touch::Press(Key::Right) => {
                return Change::Ask(Ask::Number { title: "Test", least: 1, most: 9, number: 5, unit: "" });
            }
            _ => return Change::Stay,
        };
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
        self.took = with.sound.play(&[LOW]);
        Change::Stay
    }
}

fn times(heard: &[Heard]) -> Vec<(u32, Option<u32>)> {
    let first = heard.first().map_or(0, |heard| heard.from);
    heard.iter().map(|heard| (heard.from - first, heard.until.map(|until| until - first))).collect()
}

#[test]
fn a_tune_goes_on_by_itself_and_one_more_comes_after_it() {
    let mut stage = stage::<Tune>();
    stage.tap(Key::Ok);
    assert_eq!(times(stage.heard()), [(0, Some(100)), (100, Some(150)), (150, Some(350))]);
    stage.tap(Key::Up);
    assert!(stage.app().took < NOTES, "some of the tune is still there");
    let heard = stage.heard();
    assert!(heard.windows(2).all(|pair| pair[0].until == Some(pair[1].from)));
    assert!(stage.is_sounding());
    stage.wait(100 * NOTES as u32 + 350);
    assert!(!stage.is_sounding());

    stage.tap(Key::Up);
    assert_eq!(stage.app().took, NOTES);
    stage.tap(Key::Ok);
    let last = &stage.heard()[stage.heard().len() - 4..];
    assert_eq!(last[0].until, Some(last[1].from), "a new tune takes the place of the one before");
}

#[test]
fn a_tone_that_is_held_goes_on_until_something_else_plays() {
    let mut stage = stage::<Tune>();
    stage.press(Key::Down);
    assert_eq!(stage.app().took, 1);
    stage.wait(60_000);
    assert!(stage.is_sounding());
    stage.tap(Key::Up);
    assert_eq!(stage.app().took, NOTES);
    assert!(stage.heard().windows(2).all(|pair| pair[0].until == Some(pair[1].from)));
}

#[test]
fn nothing_sounds_while_something_else_is_on_the_screen() {
    let mut stage = stage::<Tune>();
    stage.press(Key::Left);
    stage.wait(3_000);
    let before = stage.heard().len();
    assert!(before >= 6);

    stage.hold(Key::Back, HOLD + 10);
    let covered = stage.heard().len();
    stage.wait(3_000);
    assert_eq!(stage.heard().len(), covered, "the panel is there");
    stage.press(Key::Back);
    stage.wait(1_000);
    assert!(stage.heard().len() > covered, "the app is back, and did not need a key for that");

    stage.press(Key::Right);
    let asked = stage.heard().len();
    stage.wait(3_000);
    assert_eq!((stage.heard().len(), stage.app().took), (asked, 0), "its own question is there");
    stage.press(Key::Back);
    stage.wait(1_000);
    assert!(stage.heard().len() > asked);

    stage.press(Key::Down);
    stage.tap(Key::Back);
    assert!(stage.has_left() && !stage.is_sounding());
}

/// Samples that count from 0, which stop after 20,000 of them. It begins as it opens.
struct Stream {
    next: i16,
    pieces: u32,
}

const RATE: u32 = 8_000;
const LAST: i16 = 20_000;

impl App for Stream {
    const ABOUT: About = common::ABOUT;
    const SCENES: &'static [Scene] = &[];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        assert!(!with.sound.stream(999) && !with.sound.stream(96_001));
        assert!(with.sound.stream(RATE));
        Self { next: 0, pieces: 0 }
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&common::screen("Stream"));
    }

    fn touch(&mut self, _touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if is_ok {
            assert!(with.sound.stream(RATE));
        }
        Change::Stay
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }

    fn samples(&mut self, into: &mut [i16], _with: &mut With<'_>) -> usize {
        assert_eq!(into.len(), SAMPLES);
        self.pieces += 1;
        let count = into.len().min((LAST - self.next) as usize);
        for sample in &mut into[..count] {
            *sample = self.next;
            self.next += 1;
        }
        count
    }
}

#[test]
fn a_stream_is_asked_for_as_it_is_heard_until_it_ends() {
    let mut stage = stage::<Stream>();
    let begun = stage.app().next;
    stage.wait(1_000);
    let more = u32::from((stage.app().next - begun) as u16);
    assert!(more.abs_diff(RATE) <= SAMPLES as u32, "{more} in a second");
    stage.wait(2_000);
    let pieces = stage.app().pieces;
    assert!(stage.samples().iter().copied().eq(0..LAST));
    assert!(!stage.is_sounding());
    stage.wait(1_000);
    assert_eq!(stage.app().pieces, pieces, "nobody asks after the end");
}

#[test]
fn a_stream_stops_under_the_panel_and_the_app_begins_it_again() {
    let mut stage = stage::<Stream>();
    stage.hold(Key::Back, HOLD + 10);
    let given = stage.app().next;
    stage.wait(1_000);
    assert_eq!(stage.app().next, given);
    stage.press(Key::Back);
    stage.wait(1_000);
    assert_eq!(stage.app().next, given, "it does not come back by itself");
    stage.press(Key::Ok);
    stage.wait(5_000);
    assert_eq!(stage.app().next, LAST);
    assert!(stage.samples().iter().copied().eq(0..LAST), "none was lost or given twice");
}
