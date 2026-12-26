// SPDX-License-Identifier: GPL-3.0-only

//! What an app does with a computer is the same when it crosses as bytes, also what does not fit in one message.

mod common;

use common::Crossed;
use oxiflipper_design::{Action, Content, Key, Message, Name, Picture, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Both, Button, Card, Change, Command, Endpoint, EndpointKind, Group, Language, Led, License, Mistake,
    News, Origin, Part, Refusal, Right, Rights, Scene, SmartCard, UsbClass, UsbInterface, UsbRole, Way, With,
    ccid::{self, Atr, Status},
    hid::{Report, UsbIdentity},
    terminal::{Held, Key as Typed, Pressed},
};
use oxiflipper_stage::{Act, Bench, Slot, Stage};

/// Does something else with each key, and writes down what comes of all of it.
struct Busy;

/// More than two messages, with letters of two bytes where one ends.
fn long() -> String {
    "é".repeat(1_300)
}

fn write<T: std::fmt::Debug>(with: &mut With<'_>, what: T) {
    with.files.add("log.txt", format!("{what:?}\n").as_bytes()).expect("there is room");
}

impl App for Busy {
    const ABOUT: About = About {
        id: "busy",
        name: Both { english: "Busy", portuguese: "Ocupado" },
        purpose: Both { english: "Does all of it", portuguese: "Faz de tudo" },
        group: Group::Tools,
        folder: "busy",
        old_folder: None,
        origin: Origin::Follows { source: "", authors: "", license: License::Gpl3, notice: "" },
    };
    const RIGHTS: Rights =
        Rights::NONE.with(Right::Terminal).with(Right::Accessory).with(Right::Keyboard).with(Right::Remote);
    const SCENES: &'static [Scene] = &[];
    const COMMAND: Option<Command> = Some(Command::new("busy", "<what>", "Does all of it"));
    const IS_LED: bool = true;

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let does = Some(Action::press("Do").sends());
        let message = Message { picture: Picture::Dolphin, heading: "Busy", body: "", progress: None };
        let message = Content::Message(message);
        show(&View { action: does, left: does, right: does, ..View::new(Name("Busy"), message) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let identity = UsbIdentity::default();
        let begun = match touch {
            _ if is_ok => {
                let endpoints = [
                    Endpoint::new(1, Way::ToComputer, EndpointKind::Bulk),
                    Endpoint::new(1, Way::FromComputer, EndpointKind::Bulk),
                ];
                let interfaces = [
                    UsbInterface::new([0xFF, 0, 0], &[1, 2], &endpoints[..1]),
                    UsbInterface::new([0xFF, 0, 1], &[], &endpoints[1..]),
                ];
                with.hardware.usb().be(UsbRole::Class(&UsbClass::new(identity, &interfaces)))
            }
            Touch::Press(Key::Left) => {
                let hello = Atr::SHORTEST;
                with.hardware.usb().be(UsbRole::SmartCard(&SmartCard { reader: Some(identity), hello }))
            }
            Touch::Press(Key::Right) => with.hardware.session().open(),
            Touch::Press(Key::Up) => {
                with.hardware.stop(Part::Usb);
                with.hardware.usb().be(UsbRole::Serial)
            }
            _ => return Change::Progress,
        };
        write(with, begun);
        Change::Progress
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        write(with, news);
        match news {
            News::Command(_) => {
                let printed = with.hardware.terminal().print(&long());
                write(with, printed);
                let taken = with.hardware.terminal().take_keys();
                write(with, taken);
            }
            News::Key(_) => {
                let done = with.hardware.terminal().done();
                write(with, done);
            }
            News::Request(..) => {
                let answers = [with.hardware.usb().answer(None), with.hardware.usb().answer(Some(b"1"))];
                write(with, answers);
            }
            News::Bytes(part, channel, bytes) => {
                let sent = with.hardware.usb().send(channel, &bytes.repeat(3));
                write(with, (part, sent));
                let pressed = with.hardware.usb().press(Report::Media(Default::default()));
                write(with, pressed);
            }
            News::CardAsked(command) => {
                let answered = with.hardware.usb().answer_card(command.data, Status::DONE);
                write(with, answered);
                let again = with.hardware.usb().answer_card(&[], Status::DONE);
                write(with, again);
                let is_out = with.hardware.usb().put_card(false);
                write(with, is_out);
            }
            News::Waiting => {
                let mut bytes = [0; 1_500];
                let taken = with.hardware.session().take(&mut bytes);
                write(with, (taken, bytes));
                let fed = with.hardware.session().feed(&bytes);
                write(with, fed);
            }
            News::Led(led) => {
                let sent = with.hardware.leader().send(&[7; 960]);
                let sent = [sent, with.hardware.leader().send(&[7; 961])];
                write(with, sent);
                let mistake = Mistake { code: 3, text: "não há" };
                let told = with.hardware.leader().answer(if led == Led::Release { Ok(()) } else { Err(mistake) });
                write(with, told);
            }
            _ => {}
        }
        Change::Progress
    }
}

/// What goes in pieces is the same as when it goes at once.
fn join(all: &mut Vec<Act>, act: &Act) {
    match (all.last_mut(), act) {
        (Some(Act::Prints(before)), Act::Prints(text)) => before.push_str(text),
        (Some(Act::Feeds(before)), Act::Feeds(bytes)) => before.extend(bytes),
        (Some(Act::Sends(part, channel, before)), Act::Sends(to, on, bytes)) if (*part, *channel) == (*to, *on) => {
            before.extend(bytes);
        }
        _ => all.push(act.clone()),
    }
}

/// All that the app did, and what it wrote down.
fn go<A: App>() -> (Vec<Act>, String) {
    let mut stage = Stage::<A>::new(Slot::new(Card::In(&[])), Language::Portuguese, Turn::Portrait);
    let room = |room| move |bench: &mut Bench| bench.room = room;
    let tell = |stage: &mut Stage<A>, news: News<'_>| assert!(stage.news(news), "{news:?}");
    let key = News::Key(Pressed { key: Typed::Enter, held: Held::NOTHING });
    let line = "é ".repeat(300);
    for most in [None, Some(701)] {
        stage.change_bench(room(most));
        tell(&mut stage, News::Command(&line));
        tell(&mut stage, key);
    }

    stage.press(Key::Ok);
    tell(&mut stage, News::Connected(Part::Usb, true));
    let request = oxiflipper_kit::Request { kind: 0x21, request: 9, value: 1, index: 2, length: 3 };
    tell(&mut stage, News::Request(request, b"abc"));
    for most in [None, Some(700)] {
        stage.change_bench(room(most));
        tell(&mut stage, News::Bytes(Part::Usb, 1, &[0xA5; 1_024]));
    }
    tell(&mut stage, News::Room(Part::Usb, 1));

    stage.press(Key::Left);
    tell(&mut stage, News::Connected(Part::Usb, true));
    tell(&mut stage, News::CardOn);
    let command = ccid::Command { class: 0, instruction: 1, parameters: [2, 3], data: &[9; 255], expects: Some(256) };
    tell(&mut stage, News::CardAsked(command));

    stage.press(Key::Right);
    stage.change_bench(|bench| {
        bench.room = None;
        bench.for_program = (0..1_400).map(|at| at as u8).collect();
    });
    tell(&mut stage, News::Waiting);

    tell(&mut stage, News::Led(Led::Press(Button::Named("Power"))));
    tell(&mut stage, News::Led(Led::Release));
    tell(&mut stage, News::Led(Led::Bytes(&[1; 1_024])));

    // This one takes no key that sends.
    stage.press(Key::Up);
    stage.lock();
    stage.wait(100);
    let log = stage.slot().text("log.txt").expect("it wrote it").to_owned();
    let mut all = Vec::new();
    stage.done().iter().for_each(|done| join(&mut all, &done.act));
    (all, log)
}

#[test]
fn what_an_app_does_with_a_computer_crosses_as_it_is() {
    let (here, crossed) = (go::<Busy>(), go::<Crossed<Busy>>());
    assert_eq!(here.1, crossed.1);
    assert_eq!(here.0, crossed.0);
    assert!(here.1.contains("Ok(2600)") && here.1.contains("Ok(1400)"), "{}", here.1);
}

/// Without the right nothing gets to the other side, and what the app hears is the same as from anyone who refuses.
struct Shy;

impl App for Shy {
    const ABOUT: About = About { folder: "shy", ..Busy::ABOUT };
    const RIGHTS: Rights = Rights::NONE;
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        assert_eq!(with.hardware.terminal().print("a"), Err(Refusal::NotPossible));
        Self
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        Busy.show(language, show);
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut With<'_>) -> Change {
        Change::Stay
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        write(with, news);
        Change::Moved
    }
}

#[test]
fn what_is_typed_on_a_computer_gets_to_an_app_without_a_right() {
    let mut stage = Stage::<Crossed<Shy>>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    stage.type_on_computer("çã");
    assert_eq!(stage.slot().text("log.txt"), Some("Typed('ç')\nTyped('ã')\n"));
    assert!(stage.done().is_empty());
}
