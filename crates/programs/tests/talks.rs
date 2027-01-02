// SPDX-License-Identifier: GPL-3.0-only

//! Whole talks of an agent with the device, from its first bytes to the end of what it began. The link, the shell and the
//! areas are what runs on the device, and the other end is the crate that a computer uses. Only the work is made up.

use core::task::{Context, Poll};
use std::cell::{Cell, RefCell};

use oxiflipper_area_connection as connection;
use oxiflipper_area_settings::Counter;
use oxiflipper_client::{
    oxi::{Message as Ours, message::Body},
    pb::{Main, main::Content},
    request, result,
};
use oxiflipper_design::{HOLD, Key, Text, Turn};
use oxiflipper_link::{Area as Part, Areas as Can, Link, Manners, PICTURE, SessionId, Ticket, Token};
use oxiflipper_ports::{Deed, LinkTrouble, Links, Peer, Permit, Stack, StackKind, StackVersion, Which};
use oxiflipper_pretend::Heap;
use oxiflipper_programs::{Known, Programs, Ringer, Taken, Typist, Wants, World};
use oxiflipper_protocol::{
    gui::InputKey,
    oxi::{ActorWay, Operation, ProblemCode, StatusResult},
    pb::HeardMainContent,
};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{Condition, Ending, Language, Order, Settings, Shell, Told};
use prost::Message as _;
use serde_json::{Value, json};

mod device {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        files: Files = oxiflipper_area_files::Files;
        connection: Connection = oxiflipper_area_connection::Connection;
        settings: Settings = oxiflipper_area_settings::Settings;
    }
}

use device::{Found, Work};

type System = device::System<Heap>;

const REFUSED_FOR: u64 = 10_000;

/// The device without its screens and its link.
struct Desk {
    peers: RefCell<Vec<Peer>>,
    /// The source of chance does not answer yet.
    is_deaf: Cell<bool>,
    secrets: u8,
    has_reset: bool,
    typist: Typist,
    ringer: Ringer,
}

impl Desk {
    fn new() -> Self {
        Self {
            peers: RefCell::default(),
            is_deaf: Cell::default(),
            secrets: 0,
            has_reset: false,
            typist: Typist::default(),
            ringer: Ringer::new(&oxiflipper_area_home::ALARM),
        }
    }
}

impl World for Desk {
    fn status(&self) -> StatusResult<'_> {
        StatusResult { firmware: "Oxiflipper", battery_percent: 78, ..StatusResult::default() }
    }

    fn token(&mut self) -> Option<Token> {
        if self.is_deaf.get() {
            return None;
        }
        self.secrets += 1;
        Some([self.secrets; 16])
    }

    fn now(&self) -> Stamp {
        Stamp::EARLIEST
    }

    fn links(&self) -> &dyn Links {
        self
    }

    fn old(&mut self, _: Ticket, _: &HeardMainContent<'_>, _: bool) -> Taken {
        Taken::Not
    }

    fn abandon(&mut self, _: Ticket) {}

    fn release(&mut self, _: InputKey) {}

    fn picture(&self, give: &mut dyn FnMut(&[u8; PICTURE], Turn)) {
        give(&[0; PICTURE], Turn::Landscape);
    }

    fn reset(&mut self) {
        self.has_reset = true;
    }

    fn close(&mut self, _: SessionId) {}

    fn ringer(&mut self) -> &mut Ringer {
        &mut self.ringer
    }

    fn typist(&self) -> Typist {
        self.typist
    }

    fn allow_typist(&mut self, is_allowed: bool) {
        self.typist = Typist { asks: None, acts: is_allowed };
    }

    fn stop_typist(&mut self) {
        self.typist.acts = false;
    }

    fn lock_typist(&mut self, _: bool) {}
}

impl Links for Desk {
    fn stack(&self) -> Stack {
        let needed = StackVersion { major: 1, minor: 20, patch: 0, kind: StackKind::Light };
        Stack { found: Some(needed), needed, is_fit: true }
    }

    fn peer(&self, at: usize) -> Option<Peer> {
        self.peers.borrow().get(at).cloned()
    }

    /// Nobody looks for long.
    fn poll_changed(&self, _: &mut Context<'_>, _: u32) -> Poll<u32> {
        Poll::Ready(1)
    }

    fn ask_again(&self) {}

    fn poll_deed(&self, _: &mut Context<'_>, _: Option<&str>, _: usize, _: &mut dyn FnMut(Deed)) -> Poll<usize> {
        Poll::Ready(0)
    }

    fn poll_forget(&self, _: &mut Context<'_>, _: Which, _: &dyn Permit) -> Poll<Result<(), LinkTrouble>> {
        Poll::Ready(Ok(()))
    }

    fn poll_free(&self, _: &mut Context<'_>, _: &str, _: &dyn Permit) -> Poll<Result<(), LinkTrouble>> {
        Poll::Ready(Ok(()))
    }
}

struct Flipper {
    link: Link<'static, 2>,
    shell: Shell<System>,
    programs: Programs<System>,
    known: Known,
    desk: Desk,
    now: u64,
    /// The work that takes its time. All the other work is over at once.
    going: Option<Order<Work>>,
    did: Vec<&'static str>,
}

type Answers = Vec<(u32, Value)>;

impl Flipper {
    fn new() -> Self {
        Self::with(None)
    }

    /// With what was kept before it was off.
    fn with(kept: Option<&[u8]>) -> Self {
        let known = Known::read(kept);
        let mut shell = Shell::of_scene(System::default(), Settings::new(Language::English, Turn::Landscape));
        shell.condition = Some(Condition { time: Text::of("14:32"), battery: Some(78), ..Condition::default() });
        let can = Can::NONE
            .with(Part::Screen)
            .with(Part::Files)
            .with(Part::Connection)
            .with(Part::Settings)
            .with(Part::FactoryReset);
        let mut flipper = Self {
            link: Link::new(Box::leak(Box::default()), can, known.pairings(), 7),
            shell,
            programs: Programs::new(oxiflipper_programs::Answers::Here(oxiflipper_area_settings::answer)),
            known,
            desk: Desk::new(),
            now: 1_000,
            going: None,
            did: Vec::new(),
        };
        flipper.wait(100);
        flipper
    }

    fn connect(&mut self) -> SessionId {
        self.link.open(ActorWay::Usb, Manners { asks: true, works_locked: false }).expect("a free place")
    }

    /// With a program that the person let in.
    fn paired(&mut self, program: &str) -> SessionId {
        let id = self.connect();
        assert_eq!(self.ask(id, 1, "pair", json!({ "program": program })), []);
        self.says_yes();
        assert!(self.heard(id)[0].1["token"].is_string(), "it is let in");
        id
    }

    /// The question does not listen to a finger that was on its way already.
    fn says_yes(&mut self) {
        self.wait(1_000);
        self.hold(Key::Ok);
        self.wait(1_500);
    }

    fn ask(&mut self, id: SessionId, command_id: u32, operation: &str, arguments: Value) -> Answers {
        let bytes = message(command_id, operation, arguments);
        assert_eq!(self.link.feed(id, &bytes), bytes.len());
        self.wait(100);
        self.heard(id)
    }

    fn heard(&mut self, id: SessionId) -> Answers {
        let (mut bytes, mut packet) = (Vec::new(), [0; 64]);
        loop {
            let length = self.link.take(id, &mut packet);
            if length == 0 {
                break;
            }
            bytes.extend_from_slice(&packet[..length]);
            self.run();
        }
        let (mut rest, mut heard) = (bytes.as_slice(), Vec::new());
        while !rest.is_empty() {
            let main = Main::decode_length_delimited(&mut rest).expect("a message");
            if let Some(Content::Oxi(Ours { body: Some(Body::Reply(reply)) })) = main.content {
                heard.push((main.command_id, result(&reply)));
            }
        }
        heard
    }

    fn wait(&mut self, milliseconds: u64) {
        for _ in 0..milliseconds / 10 {
            self.now += 10;
            self.shell.tick(self.now as u32);
            self.run();
        }
    }

    fn press(&mut self, key: Key) {
        self.down(key);
        self.shell.up(key, self.now as u32);
        self.wait(100);
    }

    fn hold(&mut self, key: Key) {
        self.down(key);
        self.wait(u64::from(HOLD) + 100);
        self.shell.up(key, self.now as u32);
        self.wait(100);
    }

    fn down(&mut self, key: Key) {
        if key == Key::Back {
            self.programs.back(self.now, &mut self.link, &mut self.shell, &mut self.desk);
        } else {
            self.shell.down(key, self.now as u32);
        }
        self.run();
    }

    fn run(&mut self) {
        let Self { link, shell, programs, desk, .. } = self;
        while programs.turn(self.now, link, shell, desk) {}
        if let Some(order) = self.going.take_if(|order| !self.shell.wants(order.number)) {
            self.tell(order.number, Told::Over(Ending::Stopped));
        }
        while self.going.is_none()
            && let Some(order) = self.programs.order(self.now, &mut self.link, &mut self.shell)
        {
            let order = self.shell.whole(order).expect("a computer has room for all of its screens");
            match &order.work {
                Work::Home(oxiflipper_area_home::Work::Things) => {
                    let found = Found::Home(oxiflipper_area_home::Found::Things(true));
                    self.tell(order.number, Told::Found(found));
                }
                Work::Files(oxiflipper_area_files::Work::Copy { .. }) => {
                    self.did.push("copies");
                    self.going = Some(order);
                    continue;
                }
                Work::Connection(connection::Work::Forget(Which::One(id))) => {
                    self.did.push("forgets");
                    self.desk.peers.borrow_mut().retain(|peer| peer.id != *id);
                }
                _ => {}
            }
            self.tell(order.number, Told::Over(Ending::Done));
        }
        if self.shell.picture().is_some() {
            self.programs.drawn(&mut self.link, &mut self.shell);
        }
    }

    fn tell(&mut self, number: u32, told: Told<Found>) {
        self.programs.tell(number, told, self.now, &mut self.link, &mut self.shell);
    }
}

fn message(command_id: u32, operation: &str, arguments: Value) -> Vec<u8> {
    let request = request(operation, arguments).expect("a request");
    let content = Content::Oxi(Ours { body: Some(Body::Request(request)) });
    Main { command_id, content: Some(content), ..Main::default() }.encode_length_delimited_to_vec()
}

fn copy() -> Value {
    json!({ "path": "/ext/nfc/Office.nfc", "to": "/ext/nfc/Copy.nfc" })
}

/// Its code, and for how long the program is to wait.
fn problem(answers: &Answers) -> (&str, u64) {
    let [(_, answer)] = &answers[..] else { panic!("{answers:?}") };
    let Some(code) = answer["code"].as_str() else { panic!("{answer}") };
    (code, answer["again_after_ms"].as_u64().unwrap_or(0))
}

#[test]
fn a_program_is_let_in_with_a_held_ok_and_is_known_after_a_restart() {
    let mut flipper = Flipper::new();
    let id = flipper.connect();
    assert_eq!(problem(&flipper.ask(id, 1, "file.copy", copy())).0, "NOT_PAIRED");
    assert_eq!(flipper.ask(id, 2, "pair", json!({ "program": "claude", "code": 1234 })), []);
    // The secret comes later, when nobody is asked any more.
    flipper.desk.is_deaf.set(true);
    flipper.says_yes();
    assert_eq!(flipper.heard(id), []);
    flipper.desk.is_deaf.set(false);
    flipper.wait(100);
    let token = flipper.heard(id)[0].1["token"].clone();
    assert!(token.is_string());

    assert!(flipper.known.follow(&flipper.link, Stamp::EARLIEST));
    let kept = flipper.known.write();
    assert!(!flipper.known.follow(&flipper.link, Stamp::EARLIEST), "what is kept is not kept again");

    let mut flipper = Flipper::with(Some(&kept));
    let id = flipper.connect();
    let hello = json!({ "program": "claude", "token": token });
    assert_eq!(flipper.ask(id, 1, "hello", hello)[0].1["is_paired"], true);
    let started = flipper.ask(id, 2, "file.copy", copy());
    assert_eq!(started[0].1["state"], "RUNNING");
    flipper.known.follow(&flipper.link, Stamp::EARLIEST);
    let peer = flipper.known.peer(0).expect("the person sees it");
    assert_eq!((peer.name.as_str(), peer.is_here), ("claude", true));
}

#[test]
fn back_stops_the_job_and_keeps_the_program_out_for_a_while() {
    let mut flipper = Flipper::new();
    let id = flipper.paired("claude");
    let started = flipper.ask(id, 2, "file.copy", copy());
    let number = started[0].1["job"].as_u64().expect("a job") as u32;
    assert_eq!(flipper.did, ["copies"]);
    flipper.tell(number, Told::Progress { done: 3, total: 9 });
    let job = &flipper.ask(id, 3, "job.get", json!({ "job": number }))[0].1;
    assert_eq!(job["done"], 3, "{job}");

    flipper.press(Key::Back);
    assert!(flipper.going.is_none());
    flipper.heard(id);
    let refused = flipper.ask(id, 4, "file.copy", copy());
    let (code, wait) = problem(&refused);
    assert_eq!(code, "STOPPED_BY_PERSON");
    assert!((1..=REFUSED_FOR).contains(&wait), "{wait}");
    assert_eq!(flipper.did, ["copies"]);

    flipper.wait(REFUSED_FOR);
    flipper.ask(id, 5, "file.copy", copy());
    assert_eq!(flipper.did, ["copies", "copies"]);
}

#[test]
fn a_second_program_waits_for_the_first_and_a_lock_ends_what_goes_on() {
    let mut flipper = Flipper::new();
    let first = flipper.paired("claude");
    let second = flipper.paired("codex");
    flipper.ask(first, 2, "file.copy", copy());
    assert_eq!(problem(&flipper.ask(second, 2, "file.copy", copy())).0, "BUSY");
    flipper.shell.lock();
    flipper.wait(100);
    assert!(flipper.going.is_none());
    flipper.heard(first);
    assert_eq!(problem(&flipper.ask(first, 3, "file.copy", copy())).0, "LOCKED");
    assert_eq!(flipper.did, ["copies"]);
}

#[test]
fn what_takes_a_pairing_away_asks_each_time() {
    let mut flipper = Flipper::new();
    let id = flipper.paired("claude");
    flipper.paired("codex");
    flipper.known.follow(&flipper.link, Stamp::EARLIEST);
    let other = flipper.known.peer(1).expect("two are let in");
    *flipper.desk.peers.borrow_mut() = vec![flipper.known.peer(0).expect("two are let in"), other.clone()];
    let forget = || json!({ "thing": other.id, "name": "codex" });

    flipper.ask(id, 2, "connection.forget", forget());
    assert!(flipper.did.is_empty(), "the person is asked first");
    flipper.wait(1_000);
    flipper.press(Key::Back);
    flipper.wait(1_500);
    assert!(flipper.did.is_empty());

    flipper.heard(id);
    assert_eq!(problem(&flipper.ask(id, 3, "connection.forget", forget())).0, "STOPPED_BY_PERSON");
    flipper.wait(REFUSED_FOR);
    flipper.ask(id, 4, "connection.forget", forget());
    flipper.wait(1_000);
    let press = json!({ "key": "DOWN" });
    assert!(flipper.ask(id, 5, "screen.press", press)[0].1["code"].is_string(), "only a finger answers it");
    flipper.press(Key::Down);
    flipper.wait(1_000);
    flipper.press(Key::Ok);
    flipper.wait(500);
    assert_eq!(flipper.did, ["forgets"]);
}

#[test]
fn a_program_that_reads_nothing_keeps_nobody_else_waiting() {
    let mut flipper = Flipper::new();
    let slow = flipper.paired("claude");
    let other = flipper.paired("codex");
    // It asks until nothing more goes in, and never takes an answer.
    let look = message(9, "screen.look", json!({}));
    for _ in 0..200 {
        flipper.link.feed(slow, &look);
        flipper.run();
    }
    assert!(flipper.ask(other, 2, "screen.look", json!({}))[0].1["revision"].is_u64());
    flipper.link.close(slow);
    flipper.wait(100);
    let again = flipper.connect();
    assert_eq!(problem(&flipper.ask(again, 1, "file.copy", copy())).0, "NOT_PAIRED");
}

/// In the firmware that code is on the card.
#[test]
fn a_question_about_the_settings_waits_for_the_code_that_knows_them() {
    let counter: &'static Counter<System> = Box::leak(Box::default());
    let mut flipper = Flipper::new();
    flipper.programs = Programs::new(oxiflipper_programs::Answers::FromCard(counter));
    let id = flipper.paired("claude");
    let get = json!({ "key": "lock.after" });
    assert_eq!(flipper.ask(id, 2, "settings.get", get.clone()), []);
    counter.refuse(ProblemCode::NoCard);
    flipper.wait(10);
    assert_eq!(problem(&flipper.heard(id)).0, "NO_CARD");

    assert_eq!(flipper.ask(id, 3, "settings.get", get.clone()), []);
    let open = counter.open(oxiflipper_area_settings::answer);
    flipper.wait(10);
    assert_eq!(flipper.heard(id)[0].1["key"], "lock.after");
    assert!(open.was_used());
    assert_eq!(flipper.ask(id, 4, "settings.get", get.clone())[0].0, 4);
    drop(open);
    assert_eq!(flipper.ask(id, 5, "settings.get", get), []);
}

#[test]
fn whoever_types_is_asked_about_once_and_back_stops_them_too() {
    let mut flipper = Flipper::new();
    flipper.desk.typist.asks = Some(Wants::Act);
    flipper.wait(1_100);
    flipper.press(Key::Ok);
    assert_eq!(flipper.desk.typist, Typist { asks: None, acts: true });
    flipper.wait(2_000);
    flipper.press(Key::Back);
    assert!(!flipper.desk.typist.acts);
}

#[test]
fn what_erases_asks_each_time_also_in_the_old_words() {
    let mut flipper = Flipper::new();
    let id = flipper.connect();
    let reset = |command_id| {
        let content = Content::SystemFactoryResetRequest(Default::default());
        Main { command_id, content: Some(content), ..Main::default() }.encode_length_delimited_to_vec()
    };
    for (command_id, keys, is_done) in [(2, &[Key::Ok][..], false), (3, &[Key::Down, Key::Ok], true)] {
        flipper.link.feed(id, &reset(command_id));
        if command_id == 2 {
            // Such a program has no name, so first it is asked whether it may act at all.
            flipper.says_yes();
        }
        flipper.wait(1_100);
        let mut packet = [0; 64];
        assert_eq!(flipper.link.take(id, &mut packet), 0, "the person is asked first: {packet:?}");
        assert!(!flipper.desk.has_reset);
        for key in keys {
            // What erases is held.
            flipper.down(*key);
            flipper.wait(if *key == Key::Ok { 1_500 } else { 100 });
            flipper.shell.up(*key, flipper.now as u32);
            flipper.wait(1_000);
        }
        assert_eq!(flipper.desk.has_reset, is_done);
        assert_eq!(flipper.link.take(id, &mut packet) > 0, !is_done, "only a no is answered");
    }

    flipper.desk.typist.asks = Some(Wants::Once(Operation::CardFormat));
    flipper.wait(1_100);
    flipper.press(Key::Back);
    assert_eq!(flipper.desk.typist, Typist::default());
}

#[test]
fn a_no_is_final_until_the_cable_was_out() {
    for wait in [0, 50, 200, 1_000, 2_500, 5_000, 12_000] {
        let mut flipper = Flipper::new();
        let id = flipper.connect();
        flipper.ask(id, 1, "pair", json!({ "program": "claude" }));
        flipper.wait(1_000);
        flipper.press(Key::Back);
        flipper.wait(wait);
        assert_eq!(problem(&flipper.heard(id)).0, "REFUSED");
        flipper.link.close(id);
        let id = flipper.connect();
        assert_eq!(problem(&flipper.ask(id, 2, "pair", json!({ "program": "claude" }))).0, "REFUSED");
        flipper.link.close(id);
        flipper.link.ask_again(ActorWay::Usb);
        let id = flipper.connect();
        assert_eq!(flipper.ask(id, 3, "pair", json!({ "program": "claude" })), []);
        flipper.says_yes();
        assert!(flipper.heard(id).first().is_some_and(|(_, answer)| answer["token"].is_string()), "{wait}");
    }
}
