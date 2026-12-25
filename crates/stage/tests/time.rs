// SPDX-License-Identifier: GPL-3.0-only

//! The clock of the device, and work that takes long: what goes on while the person looks elsewhere.

mod common;

use oxiflipper_design::{Content, HOLD, Icon, Key, Message, Picture, Progress, Signal, Touch, Turn, View};
use oxiflipper_kit::{
    About, Answer, App, Ask, Bytes, Card, Change, Clock, DateTime, Hours, Language, Order, Scene, With,
};
use oxiflipper_stage::{Slot, Stage};

fn stage<A: App>(turn: Turn) -> Stage<A> {
    Stage::new(Slot::new(Card::In(&[])), Language::English, turn)
}

/// Shows the time, and wakes once in a minute.
struct Night {
    clock: Clock,
    next: u32,
    wakes: u32,
}

impl Night {
    fn look(&mut self, with: &With<'_>) -> Change {
        self.clock = with.clock;
        self.next = with.now.wrapping_add(with.clock.until_next(60));
        Change::Progress
    }

    fn text(&self) -> String {
        let time = self.clock.time;
        format!("{} {}", self.clock.date(time).as_str(), self.clock.to_minute(time).as_str())
    }
}

impl App for Night {
    const ABOUT: About = common::ABOUT;
    const SCENES: &'static [Scene] = &[];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut new = Self { clock: with.clock, next: with.now, wakes: 0 };
        new.look(with);
        new
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&common::screen(&self.text()));
    }

    fn touch(&mut self, _touch: Touch, _is_ok: bool, _with: &mut With<'_>) -> Change {
        Change::Stay
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }

    fn wakes(&self) -> Option<u32> {
        Some(self.next)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.wakes += 1;
        self.look(with)
    }

    fn clock_set(&mut self, with: &mut With<'_>) -> Change {
        self.look(with)
    }
}

#[test]
fn a_clock_is_right_through_the_minutes_the_panel_and_somebody_who_sets_it() {
    let mut stage = stage::<Night>(Turn::Landscape);
    assert_eq!(stage.app().text(), "25/12/2026 14:32");
    stage.wait(60_000);
    assert_eq!((stage.app().text().as_str(), stage.app().wakes), ("25/12/2026 14:33", 1));

    stage.hold(Key::Back, HOLD + 10);
    stage.wait(120_000);
    assert_eq!(stage.app().text(), "25/12/2026 14:35");
    stage.press(Key::Back);

    // Not at a moment when the app was just called.
    stage.wait(5_000);
    let eve = DateTime::new([2026, 12, 31], [23, 59, 50]).expect("a time");
    stage.set_clock(|clock| {
        *clock = Clock { time: eve, millisecond: 0, hours: Hours::Half { midnight: 12 }, order: Order::MonthDayYear };
    });
    assert_eq!(stage.app().text(), "12/31/2026 11:59 PM");
    stage.wait(9_900);
    assert_eq!(stage.app().text(), "12/31/2026 11:59 PM");
    stage.wait(200);
    assert_eq!(stage.app().text(), "01/01/2027 12:00 AM");
}

/// Works through a hundred pieces, and asks for three bytes when it is done.
struct Work {
    done: u8,
    is_going: bool,
    answer: Option<Vec<u8>>,
    pauses: u32,
}

impl App for Work {
    const ABOUT: About = common::ABOUT;
    const SCENES: &'static [Scene] = &[];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { done: 0, is_going: false, answer: None, pauses: 0 }
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        if !self.is_going {
            return show(&common::screen("Ready"));
        }
        let progress = Some(Progress::Known(self.done));
        let message = Message { picture: Picture::Icon(Icon::Info), heading: "Working", body: "", progress };
        show(&View { back: Some("Stop"), ..View::new("Test", Content::Message(message)) });
    }

    fn touch(&mut self, _touch: Touch, is_ok: bool, _with: &mut With<'_>) -> Change {
        if !is_ok {
            return Change::Stay;
        }
        (self.done, self.is_going) = (0, true);
        Change::Opened
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        std::mem::take(&mut self.is_going).then_some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        if let Answer::Hex(bytes) = answer {
            self.answer = Some(bytes.to_vec());
        }
        Change::Returned
    }

    fn wakes(&self) -> Option<u32> {
        // Any time that is over is now.
        self.is_going.then_some(u32::MAX - 10_000)
    }

    fn wake(&mut self, _with: &mut With<'_>) -> Change {
        self.done += 1;
        match self.done {
            50 => Change::Says(Signal::Attention),
            100 => {
                self.is_going = false;
                Change::Ask(Ask::Hex { title: "Key", least: 3, most: 3, bytes: Bytes::default() })
            }
            _ => Change::Progress,
        }
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        self.pauses += 1;
    }
}

#[test]
fn long_work_goes_a_piece_at_a_time_and_back_stops_it() {
    let mut stage = stage::<Work>(Turn::Landscape);
    stage.tap(Key::Ok);
    stage.wait(300);
    let done = stage.app().done;
    assert!((20..60).contains(&done), "{done}");
    stage.tap(Key::Back);
    assert!(!stage.has_left());
    let done = stage.app().done;
    stage.wait(1_000);
    assert_eq!(stage.app().done, done);
}

#[test]
fn work_is_done_under_the_panel_and_its_question_waits_for_the_person() {
    for turn in [Turn::Landscape, Turn::Portrait] {
        let mut stage = stage::<Work>(turn);
        stage.tap(Key::Ok);
        stage.hold(Key::Back, HOLD + 10);
        assert_eq!(stage.app().pauses, 1);
        let panel = stage.draw();
        stage.wait(2_000);
        assert_eq!((stage.app().done, stage.said()), (100, &[Signal::Attention][..]));
        assert!(stage.draw() == panel, "nothing of it is seen");
        stage.press(Key::Back);
        assert!(stage.is_typing());
        stage.type_text("0A1bFF");
        assert_eq!(stage.app().answer.as_deref(), Some(&[0x0a, 0x1b, 0xff][..]));
    }
}
