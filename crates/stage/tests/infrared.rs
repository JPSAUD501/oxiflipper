// SPDX-License-Identifier: GPL-3.0-only

//! What begins a use of the hardware and what ends it, with a remote that learns a button and sends it.

use crate::common;

use oxiflipper_design::{Action, HOLD, Key, Name, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Ban, Card, Change, Ending, Language, Lasts, News, Part, Refusal, Right, Rights, Scene, With,
    infrared::{Message, Protocol, Raw, Signal},
    signal::Carrier,
};
use oxiflipper_stage::{Act, Slot, Stage};

/// It listens from the start. OK sends what it heard last for as long as it is down, Right sends it twice, Up sends all
/// night, and Down sends without saying so.
struct Remote {
    learned: Option<Message>,
    news: Vec<Ending>,
    refused: Option<Refusal>,
    /// How many are still to go out, one after the other.
    left: u32,
}

impl Remote {
    fn send(&mut self, lasts: Lasts, with: &mut With<'_>) -> Change {
        let Some(message) = self.learned else { return Change::Stay };
        self.refused = with.hardware.infrared().send(Signal::Known(message), lasts).err();
        Change::Progress
    }
}

impl App for Remote {
    const ABOUT: About = common::ABOUT;
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio);
    const SCENES: &'static [Scene] = &[];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let refused = with.hardware.infrared().listen().err();
        Self { learned: None, news: Vec::new(), refused, left: 0 }
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&View {
            title: Name("Tv").into(),
            action: Some(Action::at_once("Send").sends()),
            right: Some(Action::press("Twice").sends()),
            left: Some(Action::press("Three").sends()),
            ..common::screen("Power")
        });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match touch {
            _ if is_ok => self.send(Lasts::WhileHeld, with),
            Touch::Press(Key::Right) => self.send(Lasts::Times(2), with),
            Touch::Press(Key::Left) => {
                self.refused = with.hardware.keep_sending(Part::Infrared).err();
                self.left = 2;
                self.send(Lasts::Once, with)
            }
            Touch::Press(Key::Down) => self.send(Lasts::Once, with),
            _ => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        match news {
            News::Infrared(Signal::Known(message)) => self.learned = Some(message),
            News::Ended(Part::Infrared, Ending::Whole) if self.left > 0 => {
                self.left -= 1;
                return self.send(Lasts::Once, with);
            }
            News::Ended(Part::Infrared, ending) => self.news.push(ending),
            _ => return Change::Stay,
        }
        Change::Moved
    }
}

fn power() -> Message {
    Message::new(Protocol::Nec, 4, 8).expect("it is a button of NEC")
}

fn stage() -> Stage<Remote> {
    let mut stage = Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    assert!(stage.news(News::Infrared(Signal::Known(power()))), "it listens from the start");
    stage.wait(1000);
    stage
}

fn sent<A: App>(stage: &Stage<A>) -> usize {
    stage.done().iter().filter(|done| matches!(done.act, Act::Infrared(..) | Act::Raw(..))).count()
}

#[test]
fn a_held_key_sends_until_it_is_up() {
    let mut stage = stage();
    stage.down(Key::Ok);
    stage.wait(HOLD + 500);
    assert_eq!(stage.done().last().map(|done| &done.act), Some(&Act::Infrared(power(), Lasts::WhileHeld)));
    assert!(!stage.news(News::Infrared(Signal::Known(power()))), "it does not hear itself");
    stage.up(Key::Ok);
    stage.wait(100);
    assert_eq!(stage.app().news, [Ending::Whole]);
    assert!(stage.uses(Part::Infrared), "it listens again");
}

#[test]
fn only_a_key_that_says_so_sends() {
    let mut stage = stage();
    stage.press(Key::Down);
    assert_eq!(stage.app().refused, Some(Refusal::NotAllowed(Ban::Key)));
    assert_eq!(sent(&stage), 0);
    stage.press(Key::Right);
    assert_eq!((stage.app().refused, sent(&stage)), (None, 1));
    assert_eq!(stage.app().news, [Ending::Whole]);
}

#[test]
fn a_person_who_says_no_to_listening_can_still_send() {
    let mut stage = stage();
    stage.allow(Rights::NONE);
    stage.press(Key::Right);
    assert_eq!((stage.app().refused, sent(&stage)), (None, 1));
}

#[test]
fn a_list_goes_out_with_one_key_and_back_ends_it() {
    let mut stage = stage();
    stage.press(Key::Left);
    assert_eq!((stage.app().refused, sent(&stage)), (None, 3));
    stage.tap(Key::Back);
    assert!(!stage.has_left(), "Back ends what is sent first");
    assert_eq!(stage.app().news, [Ending::Whole, Ending::Stopped]);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert!(!stage.uses(Part::Infrared));
}

#[test]
fn the_panel_ends_what_is_sent() {
    let mut stage = stage();
    stage.press(Key::Left);
    stage.hold(Key::Back, HOLD + 100);
    stage.wait(100);
    assert_eq!(stage.app().news.last(), Some(&Ending::Stopped));
    assert!(stage.uses(Part::Infrared), "it still listens");
}

/// Shows what it hears as it came, and says that it is there with one of its own.
struct Scope(Vec<u32>);

impl App for Scope {
    const ABOUT: About = common::ABOUT;
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio);
    const SCENES: &'static [Scene] = &[];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        assert_eq!(with.hardware.infrared().listen_raw(150_000), Ok(()));
        Self(Vec::new())
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&View { title: Name("Scope").into(), action: Some(Action::press("Play").sends()), ..common::screen("") });
    }

    fn touch(&mut self, _touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if is_ok && let Some(raw) = Raw::new(Carrier { frequency: 38_000, duty: 330_000 }, &self.0) {
            assert_eq!(with.hardware.infrared().send(Signal::Raw(raw), Lasts::Once), Ok(()));
        }
        Change::Stay
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, _with: &mut With<'_>) -> Change {
        if let News::Pulses(Part::Infrared, pulses) = news {
            self.0.extend(pulses.iter().map(|pulse| pulse.length()));
        }
        Change::Progress
    }
}

#[test]
fn marks_and_pauses_go_in_and_out_as_they_are() {
    use oxiflipper_kit::signal::Pulse;
    let mut stage = Stage::<Scope>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    let pulses = [Pulse::high(9000), Pulse::low(4500), Pulse::high(560)];
    assert!(stage.news(News::Pulses(Part::Infrared, &pulses)));
    stage.press(Key::Ok);
    let raw =
        stage.done().iter().find_map(|done| if let Act::Raw(_, _, sent, _) = &done.act { Some(sent) } else { None });
    assert_eq!(raw.map(Vec::as_slice), Some(&pulses[..]));
}
