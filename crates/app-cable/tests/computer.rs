// SPDX-License-Identifier: GPL-3.0-only

//! An app with a command in the terminal, one that carries the remote control, and one that a program leads.

use std::{
    pin::pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use oxiflipper_app_cable::{
    AppCommands, AppLeader, AppSession, AppTerminal, LeadDesk, NEWS, Place, SessionDesk, TerminalDesk, Unheard, Use,
};
use oxiflipper_console::{Greeting, List, Running, Shell, Trust, Work};
use oxiflipper_kit::{
    Ban, Button, By, Ending, Leader, Leaves, Led, MESSAGE, Missing, Mistake, News, Part, Refusal, Session, Terminal,
    terminal::{Key, Pressed},
};

type Commands = AppCommands<Rc<TerminalDesk>>;
const LIST: &List = &<Commands as oxiflipper_console::Commands>::LIST.with_ours();
type App = AppTerminal<'static, Rc<TerminalDesk>, fn() -> Option<Rc<TerminalDesk>>>;

fn poll<T>(future: impl Future<Output = T>) -> Poll<T> {
    pin!(future).poll(&mut Context::from_waker(Waker::noop()))
}

/// What the app hears, as a text.
fn next(app: &mut App) -> Option<String> {
    let mut into = [0; NEWS];
    match app.poll_news(&mut Context::from_waker(Waker::noop()), &mut into) {
        Poll::Ready(news) => Some(format!("{news:?}")),
        Poll::Pending => None,
    }
}

/// The other end of the cable, and the clock.
struct Computer {
    shell: Shell,
    commands: Running<Commands>,
    now: u64,
}

impl Computer {
    fn new(trust: Trust) -> (Self, App) {
        let place: &'static Place<_> = Box::leak(Box::new(Place::new()));
        let mut computer =
            Self { shell: Shell::new(LIST), commands: Running::new(AppCommands::new(place)), now: 1_000 };
        computer.shell.open(Greeting::default(), trust, 0);
        computer.see();
        let make = || Some(Rc::new(TerminalDesk::new()));
        (computer, AppTerminal::new(place, make, |name| LIST.knows(name)))
    }

    fn see(&mut self) -> String {
        let mut seen = Vec::new();
        self.now += 20;
        loop {
            let Poll::Ready(work) = poll(self.shell.work(&mut self.commands, self.now)) else { panic!("it waits") };
            let mut packet = [0; 64];
            while let count @ 1.. = self.shell.take(&mut packet) {
                seen.extend_from_slice(&packet[..count]);
            }
            if work != Work::Again {
                return String::from_utf8(seen).expect("text");
            }
        }
    }

    fn types(&mut self, text: &str) -> String {
        assert_eq!(self.shell.feed(text.as_bytes()), text.len());
        self.see()
    }
}

#[test]
fn an_app_answers_a_line_in_the_terminal() {
    let (mut computer, mut app) = Computer::new(Trust::Yes);
    assert!(computer.types("dice 2\r").contains("could not find command"));
    assert_eq!(app.open("help"), Err(Refusal::InUse(By::Other)));
    app.open("dice").expect("it may");
    assert_eq!(app.print("nobody asked"), Err(Refusal::NotPossible));

    computer.types("dice  2 \r");
    assert_eq!(next(&mut app).as_deref(), Some(r#"Command("2")"#));
    // It is more than there is room for, and a letter is whole on both sides.
    let answer = "1é".repeat(1_000);
    let mut left = answer.as_str();
    let mut seen = String::new();
    while !left.is_empty() {
        let count = app.print(left).expect("it may");
        left = &left[count..];
        assert_eq!(next(&mut app), None);
        seen += &computer.see();
        assert_eq!(next(&mut app).is_some(), !left.is_empty(), "there is room again");
    }
    assert_eq!(seen, answer);
    app.print("\r\n").expect("it may");
    app.done().expect("it may");
    assert_eq!(computer.see(), "\r\n\r\n>: ");

    // Without a yes on the device it never hears of the line.
    let (mut computer, mut app) = Computer::new(Trust::No);
    app.open("dice").expect("it may");
    assert!(computer.types("dice\r").contains("not allowed"));
    assert_eq!(next(&mut app), None);
}

#[test]
fn ctrl_c_always_ends_the_answer() {
    let (mut computer, mut app) = Computer::new(Trust::Yes);
    app.open("dice").expect("it may");
    computer.types("dice\r");
    next(&mut app);
    app.print("lost").expect("it may");
    assert_eq!(computer.types("\x03"), "\r\n>: ");
    // The next line comes before the app heard that, and nothing of the last answer gets in it.
    computer.types("dice again\r");
    app.print("late").expect("nobody reads it");
    assert_eq!(next(&mut app).as_deref(), Some("Interrupted"));
    assert_eq!(next(&mut app).as_deref(), Some(r#"Command("again")"#));

    app.take_keys().expect("there is a line");
    computer.types("a\x1b[A");
    let key = |key| Some(format!("{:?}", News::Key(Pressed { key, held: Default::default() })));
    assert_eq!(next(&mut app), key(Key::Letter('a')));
    assert_eq!(next(&mut app), key(Key::Up));
    // An app that hangs takes no more of them.
    computer.types(&"x".repeat(100));
    assert_eq!(computer.types("\x03"), "\r\n>: ");
    assert_eq!(next(&mut app).as_deref(), Some("Interrupted"));

    // It closes in the middle of a line.
    computer.types("dice\r");
    next(&mut app);
    drop(app);
    assert_eq!(computer.see(), "\r\n>: ");
    assert!(computer.types("dice\r").contains("could not find command"));
}

#[test]
fn what_is_typed_ahead_waits_for_the_app_or_for_the_prompt() {
    let (mut computer, mut app) = Computer::new(Trust::Yes);
    app.open("dice").expect("it may");
    computer.types("dice\rab");
    computer.types("c");
    assert_eq!(next(&mut app).as_deref(), Some(r#"Command("")"#));
    app.take_keys().expect("there is a line");
    computer.see();
    for letter in ['a', 'b', 'c'] {
        let key = Pressed { key: Key::Letter(letter), held: Default::default() };
        assert_eq!(next(&mut app), Some(format!("{:?}", News::Key(key))));
    }
    // This is for the app too, which does not want it any more.
    computer.types("d");
    app.done().expect("it may");
    assert_eq!(computer.see(), "\r\n>: ");

    computer.types("dice 1\rdice 2\r");
    assert_eq!(next(&mut app).as_deref(), Some(r#"Command("1")"#));
    app.print("one\r\n").expect("it may");
    computer.types("dice 3\r");
    app.done().expect("it may");
    assert!(computer.see().ends_with(">: dice 2\r\n"));
    assert_eq!(next(&mut app).as_deref(), Some(r#"Command("2")"#));
    app.done().expect("it may");
    computer.see();
    assert_eq!(next(&mut app).as_deref(), Some(r#"Command("3")"#));
}

#[test]
fn an_app_carries_the_remote_control() {
    let place = Place::new();
    let desk = || Some(Rc::new(SessionDesk::new()));
    let mut app = AppSession::new(&place, desk);
    let cx = &mut Context::from_waker(Waker::noop());
    let into = &mut [0; NEWS];
    app.open().expect("there is room");
    let Poll::Ready(link) = poll(place.next()) else { panic!("it is there") };

    assert_eq!(app.feed(&[7; 600]), Ok(512));
    assert_eq!(app.poll_news(cx, into), Poll::Pending);
    let mut bytes = [0; 600];
    assert_eq!(poll(link.read(&mut bytes)), Poll::Ready(512));
    assert_eq!(app.poll_news(cx, into), Poll::Ready(News::Room(Part::Session, 0)));
    assert_eq!(poll(link.read(&mut bytes)), Poll::Pending);

    assert_eq!(poll(link.write(b"the last words")), Poll::Ready(14));
    link.end(Ending::Whole);
    assert_eq!(app.poll_news(cx, into), Poll::Ready(News::Waiting));
    assert_eq!(app.poll_news(cx, into), Poll::Pending);
    assert_eq!(app.take(&mut bytes), Ok(14));
    assert_eq!(app.poll_news(cx, into), Poll::Ready(News::Ended(Part::Session, Ending::Whole)));
    assert_eq!(app.take(&mut bytes), Err(Refusal::NotAllowed(Ban::Key)));

    app.open().expect("there is room");
    let link = place.look().expect("it is there");
    app.leave(Leaves::Lock);
    assert_eq!(poll(link.read(&mut bytes)), Poll::Ready(0));
    assert!(place.look().is_none());
    assert_eq!(app.poll_news(cx, into), Poll::Ready(News::Ended(Part::Session, Ending::Stopped)));
}

#[test]
fn a_program_leads_an_app_with_one_wish_at_a_time() {
    let desk = Rc::new(LeadDesk::new());
    let mut app = AppLeader::new(Some(desk.clone()));
    let cx = &mut Context::from_waker(Waker::noop());
    let mut into = [0; NEWS];
    let answer = || poll(desk.answer(|answer| answer.map_err(|mistake| (mistake.code, mistake.text.to_owned()))));

    assert_eq!(app.answer(Ok(())), Err(Refusal::NotPossible));
    desk.ask(Led::Press(Button::Named("Power"))).expect("nothing else waits");
    assert_eq!(desk.ask(Led::Release), Err(Unheard::Busy));
    assert_eq!(app.poll_news(cx, &mut into), Poll::Ready(News::Led(Led::Press(Button::Named("Power")))));
    assert_eq!(answer(), Poll::Pending);
    app.answer(Err(Mistake { code: 3, text: "no such button" })).expect("it was asked");
    assert_eq!(answer(), Poll::Ready(Some(Err((3, "no such button".into())))));
    assert_eq!(desk.ask(Led::Bytes(&[0; NEWS + 1])), Err(Unheard::TooLong));
    desk.ask(Led::Release).expect("the last one was answered");

    let mut message = [0; MESSAGE];
    assert_eq!(app.send(&[0; MESSAGE + 1]), Err(Refusal::NotPossible));
    app.send(&[5; MESSAGE]).expect("room");
    app.send(b"short").expect("room");
    assert_eq!(app.send(&[6; MESSAGE]), Err(Refusal::InUse(By::Other)));
    assert_eq!(poll(desk.message(&mut message)), Poll::Ready(Some(&[5; MESSAGE][..])));
    assert_eq!(poll(desk.message(&mut message)), Poll::Ready(Some(&b"short"[..])));

    drop(app);
    assert_eq!(answer(), Poll::Ready(None));
    assert_eq!(poll(desk.message(&mut message)), Poll::Ready(None));

    let mut app = AppLeader::<Rc<LeadDesk>>::new(None);
    assert_eq!(app.send(b"anybody?"), Err(Refusal::Missing(Missing::Computer)));
}
