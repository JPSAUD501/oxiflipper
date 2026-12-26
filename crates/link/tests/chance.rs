// SPDX-License-Identifier: GPL-3.0-only

//! Three programs, a person and a device do things in an order that comes from chance, always the same one. What Back and
//! the lock promise has to hold in each. Every review found an order that nobody had thought of, so this looks for them.

use oxiflipper_client::{
    oxi::{Message as Ours, event, message::Body},
    pb::{Main, main::Content},
    pb_app, pb_gui, pb_storage as storage, result,
};
use oxiflipper_link::{
    Area, Areas, Asked, Decision, End, Link, MOST_PAIRINGS, Manners, NotSaid, Order, SessionId, Ticket,
};
use oxiflipper_protocol::{
    app::AppState,
    gui::{InputKey, InputType, ScreenFrame},
    oxi::{ActorWay, JobFound, Request},
    pb::{CommandStatus, HeardMainContent as Heard, SaidMainContent},
};
use prost::Message as _;
use serde_json::{Value, json};

const RUNS: u64 = 400;
const STEPS: u64 = 150;

struct Chance(u64);

impl Chance {
    fn below(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % most
    }

    fn is(&mut self) -> bool {
        self.below(2) == 0
    }
}

/// A program as it really is. The link only knows what it says of itself.
struct Program {
    name: &'static str,
    /// It always comes by the same one, as the link cannot know one that nobody paired when it comes by another.
    way: ActorWay,
    session: Option<SessionId>,
    /// What it got when it was paired. It does not always show it.
    secret: Option<Value>,
    sends: Vec<u8>,
    command_id: u32,
    file: Option<u32>,
    /// By Back, and the person did not let it go on or pair it since.
    is_stopped: bool,
}

/// What the device was told to do. It does it at once, and answers later.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Press(InputKey),
    /// Anyone may, as it takes something away.
    LetGo,
    Display,
    App,
    File {
        has_more: bool,
    },
}

struct World {
    link: Link<3>,
    chance: Chance,
    now: u64,
    programs: [Program; 3],
    is_locked: bool,
    question: Option<(u32, String, bool)>,
    /// What waits for its answer, and what it holds.
    waits: Vec<(Ticket, What)>,
    keys: Vec<InputKey>,
    has_display: bool,
    app: Option<Ticket>,
    files: Vec<Ticket>,
    /// Each job, whether it sends, and whether it was told to stop.
    jobs: Vec<(u32, bool, bool)>,
    secrets: u8,
    acts: u32,
}

impl World {
    fn new(seed: u64) -> Self {
        let areas = [Area::Device, Area::Storage, Area::Keys, Area::Mirror, Area::Display, Area::Apps];
        let areas = areas.into_iter().chain([Area::Tags, Area::Signals]).fold(Areas::NONE, Areas::with);
        let program = |name, way| Program {
            name,
            way,
            session: None,
            secret: None,
            sends: Vec::new(),
            command_id: 0,
            file: None,
            is_stopped: false,
        };
        Self {
            link: Link::new(areas, [None; MOST_PAIRINGS], 7),
            chance: Chance(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
            now: 1_000,
            programs: [
                program("claude", ActorWay::Usb),
                program("codex", ActorWay::Bluetooth),
                program("goose", ActorWay::Usb),
            ],
            is_locked: false,
            question: None,
            waits: Vec::new(),
            keys: Vec::new(),
            has_display: false,
            app: None,
            files: Vec::new(),
            jobs: Vec::new(),
            secrets: 0,
            acts: 0,
        }
    }

    fn says(&mut self, index: usize, content: Content) {
        let program = &mut self.programs[index];
        program.command_id += 1;
        let main = Main { command_id: program.command_id, content: Some(content), ..Default::default() };
        program.sends.extend(main.encode_length_delimited_to_vec());
    }

    fn asks(&mut self, index: usize, operation: &str, arguments: Value) {
        let request = oxiflipper_client::request(operation, arguments).expect("a request");
        self.says(index, Content::Oxi(Ours { body: Some(Body::Request(request)) }));
    }

    fn says_hello(&mut self, index: usize) {
        let name = self.programs[index].name;
        let secret = self.programs[index].secret.clone().filter(|_| self.chance.below(3) > 0);
        self.asks(index, "hello", json!({ "program": name, "token": secret.unwrap_or(json!("")) }));
    }

    /// Nobody whom the person stopped does more than read, and nobody does on a locked device.
    fn acts(&mut self, name: &str) {
        self.acts += 1;
        assert!(!self.is_locked, "{name} acts on a locked device");
        let is_stopped = self.programs.iter().any(|program| program.name == name && program.is_stopped);
        assert!(!is_stopped, "{name} acts after Back");
    }

    fn holds_nothing(&self) -> bool {
        let runs = self.jobs.iter().any(|(_, _, is_told)| !is_told);
        let is_answered = self.waits.iter().all(|(_, what)| *what == What::LetGo);
        self.keys.is_empty() && self.files.is_empty() && is_answered && !self.has_display && self.app.is_none() && !runs
    }

    /// The next order, done as far as it can be at once. False when there is none.
    fn does_one(&mut self) -> bool {
        let Some(order) = self.link.next(self.now) else { return false };
        match order {
            Order::Do { ticket, who, asked, has_more } => {
                let name = who.program;
                let what = match asked {
                    Asked::Old(Heard::GuiSendInputEventRequest(event)) => match event.r#type {
                        InputType::Press => What::Press(event.key),
                        _ => {
                            self.keys.retain(|key| *key != event.key);
                            What::LetGo
                        }
                    },
                    Asked::Old(Heard::GuiStartVirtualDisplayRequest(_)) => What::Display,
                    Asked::Old(Heard::AppStartRequest(_)) => What::App,
                    Asked::Old(Heard::StorageWriteRequest(_)) => What::File { has_more },
                    other => panic!("{other:?}"),
                };
                match what {
                    What::Press(key) if !self.keys.contains(&key) => self.keys.push(key),
                    What::Display => self.has_display = true,
                    What::App => self.app = self.app.or(Some(ticket)),
                    What::File { .. } if !self.files.contains(&ticket) => self.files.push(ticket),
                    _ => {}
                }
                self.waits.push((ticket, what));
                if what != What::LetGo {
                    self.acts(name.as_str());
                }
            }
            Order::Start { job, who, asked } => {
                let name = who.program;
                let sends = matches!(asked, Request::SignalSend(_));
                assert!(!sends || self.jobs.iter().all(|(_, sends, _)| !sends), "two send at once");
                self.jobs.push((job, sends, false));
                self.acts(name.as_str());
            }
            Order::Stop { job, .. } => {
                let told = self.jobs.iter_mut().find(|(number, ..)| *number == job).expect("it runs");
                assert!(!std::mem::replace(&mut told.2, true), "it is told once");
            }
            Order::Abandon(ticket) => {
                self.waits.retain(|(own, _)| *own != ticket);
                self.files.retain(|own| *own != ticket);
            }
            Order::Ask(question) => {
                assert!(!self.is_locked, "a question on a locked device");
                self.question = Some((question.number, question.who.program.as_str().into(), question.code.is_some()));
            }
            Order::AskNoMore => self.question = None,
            Order::Release(key) => self.keys.retain(|own| *own != key),
            Order::LeaveApp => {
                if let Some(ticket) = self.app.take() {
                    let _ = self.link.app_is(ticket, AppState::AppClosed);
                }
            }
            Order::EndDisplay => self.has_display = false,
            Order::Draw(_) | Order::Close(_) => {}
        }
        true
    }

    fn settle(&mut self) {
        loop {
            let mut went_on = false;
            for program in &mut self.programs {
                if let Some(session) = program.session {
                    let taken = self.link.feed(session, &program.sends);
                    program.sends.drain(..taken);
                    went_on |= taken > 0;
                }
            }
            while self.does_one() {
                went_on = true;
            }
            if self.link.wants_picture() {
                self.link.show_picture(ScreenFrame { data: &[0; 1024], ..Default::default() });
            }
            for index in 0..self.programs.len() {
                went_on |= self.hears(index);
            }
            if !went_on {
                break;
            }
        }
        assert!(self.link.acting().is_some() || self.holds_nothing(), "nobody acts, and something is held");
    }

    /// Takes all that is sent to a program.
    fn hears(&mut self, index: usize) -> bool {
        let Some(session) = self.programs[index].session else { return false };
        let mut bytes = Vec::new();
        let mut packet = [0; 64];
        while let length @ 1.. = self.link.take(session, &mut packet) {
            bytes.extend_from_slice(&packet[..length]);
        }
        let mut rest = bytes.as_slice();
        while !rest.is_empty() {
            match Main::decode_length_delimited(&mut rest).expect("a message").content {
                Some(Content::GuiScreenFrame(_)) => assert!(!self.is_locked, "a picture of a locked device"),
                Some(Content::Oxi(Ours { body: Some(Body::Event(event)) })) => {
                    let is_lock = matches!(event.what, Some(event::What::Lock(_)));
                    assert!(is_lock || !self.is_locked, "{event:?} of a locked device");
                }
                Some(Content::Oxi(Ours { body: Some(Body::Reply(reply)) })) => {
                    let mut said = result(&reply);
                    if said["token"].is_string() {
                        self.programs[index].secret = Some(said["token"].take());
                    }
                }
                _ => {}
            }
        }
        !bytes.is_empty()
    }

    /// Answers what waited longest.
    fn answers(&mut self) {
        if self.waits.is_empty() {
            return;
        }
        let (ticket, what) = self.waits.remove(0);
        if what == (What::File { has_more: true }) && self.chance.below(5) > 0 {
            return self.link.go_on(ticket);
        }
        let is_led_by_another = what == What::App && self.app != Some(ticket);
        let went_wrong = is_led_by_another || what != What::LetGo && self.chance.below(5) == 0;
        if went_wrong {
            match what {
                What::Display => self.has_display = false,
                What::App if !is_led_by_another => self.app = None,
                _ => {}
            }
        }
        self.files.retain(|own| *own != ticket);
        let status = if went_wrong { CommandStatus::Error } else { CommandStatus::Ok };
        assert_eq!(self.link.say(ticket, status, SaidMainContent::Empty, false), Ok(()), "{what:?}");
    }

    fn program_does_something(&mut self, index: usize) {
        if self.programs[index].session.is_none() {
            let manners = Manners { asks: self.chance.is(), works_locked: false };
            self.programs[index].session = self.link.open(self.programs[index].way, manners);
            return self.says_hello(index);
        }
        match self.chance.below(12) {
            0 => {
                let program = &mut self.programs[index];
                program.sends.clear();
                program.file = None;
                if let Some(session) = program.session.take() {
                    self.link.close(session);
                }
            }
            1 => self.says_hello(index),
            2 => self.asks(index, "pair", json!({ "program": self.programs[index].name })),
            3..=5 => {
                let (key, r#type) = (self.chance.below(3) as i32, self.chance.below(2) as i32);
                self.says(index, Content::GuiSendInputEventRequest(pb_gui::SendInputEventRequest { key, r#type }));
            }
            6 => {
                let is_start = self.chance.is();
                let start = Content::GuiStartVirtualDisplayRequest(Default::default());
                self.says(
                    index,
                    if is_start { start } else { Content::GuiStopVirtualDisplayRequest(Default::default()) },
                );
            }
            7 => {
                let app = pb_app::StartRequest { name: "Sub-GHz".into(), args: "RPC".into() };
                self.says(index, Content::AppStartRequest(app));
            }
            8 => {
                let has_next = self.chance.below(3) > 0;
                let program = &mut self.programs[index];
                program.command_id += 1;
                let command_id = *program.file.get_or_insert(program.command_id);
                program.file.take_if(|_| !has_next);
                let content = Content::StorageWriteRequest(storage::WriteRequest { path: "/ext/a".into(), file: None });
                let part = Main { command_id, has_next, content: Some(content), ..Default::default() };
                program.sends.extend(part.encode_length_delimited_to_vec());
            }
            9 => self.asks(index, "tag.read", json!({})),
            10 => self.asks(index, "signal.send", json!({ "path": "/ext/subghz/gate.sub" })),
            _ => {
                self.asks(index, "events.follow", json!({}));
                self.says(index, Content::GuiStartScreenStreamRequest(Default::default()));
            }
        }
    }

    fn person_does_something(&mut self) {
        match self.chance.below(8) {
            0 | 1 => self.person_answers(),
            2 | 3 => self.presses_back(),
            4 => self.turns_the_lock(),
            5 | 6 => {
                self.link.ask_again(ActorWay::Usb);
                self.link.ask_again(ActorWay::Bluetooth);
                self.link.let_go_on();
                for program in &mut self.programs {
                    program.is_stopped = false;
                }
            }
            _ => {
                let pairing = self.link.pairings().iter().flatten().next().copied();
                if let Some(pairing) = pairing {
                    self.link.forget(&pairing.program);
                }
            }
        }
    }

    fn person_answers(&mut self) {
        let Some((number, name, is_pairing)) = self.question.take() else { return };
        let is_yes = self.chance.below(6) > 0;
        self.secrets += 1;
        self.link.decide(number, if is_yes { Decision::Yes([self.secrets; 16]) } else { Decision::No });
        if is_yes && is_pairing {
            for program in self.programs.iter_mut().filter(|program| program.name == name) {
                program.is_stopped = false;
            }
        }
        self.settle();
    }

    fn turns_the_lock(&mut self) {
        self.is_locked = !self.is_locked;
        self.link.set_locked(self.is_locked);
        self.settle();
        assert!(!self.is_locked || self.holds_nothing(), "something is held after the lock");
    }

    /// As often as it stops someone.
    fn presses_back(&mut self) {
        for _ in 0..=self.programs.len() {
            let acting = self.link.acting();
            if !self.link.stop() {
                self.settle();
                return assert!(self.holds_nothing(), "something is held after Back");
            }
            let name = acting.expect("who is stopped").program;
            for program in self.programs.iter_mut().filter(|program| program.name == name.as_str()) {
                program.is_stopped = true;
            }
        }
        panic!("Back never ends");
    }

    fn step(&mut self) {
        if self.question.is_some() && self.chance.is() {
            self.person_answers();
        }
        if self.is_locked && self.chance.is() {
            self.turns_the_lock();
        }
        match self.chance.below(10) {
            0..=5 => {
                let index = self.chance.below(3) as usize;
                self.program_does_something(index);
            }
            6 | 7 => self.person_does_something(),
            8 => {
                self.now += self.chance.below(3_000);
                self.link.screen_changed(1);
                self.link.card_changed(true);
                self.link.drawn();
            }
            _ => {
                if let Some((job, ..)) = self.jobs.pop() {
                    self.link.end(job, End::Stopped, JobFound::Unknown);
                } else if let Some(ticket) = self.app {
                    let said = self.link.app_is(ticket, AppState::AppStarted);
                    assert!(matches!(said, Ok(()) | Err(NotSaid::Full)), "{said:?}");
                }
            }
        }
        self.settle();
        for _ in 0..self.chance.below(3) {
            self.answers();
            self.settle();
        }
    }
}

#[test]
fn back_and_the_lock_hold_in_any_order() {
    let mut acts = 0;
    for seed in 1..=RUNS {
        let mut world = World::new(seed);
        for _ in 0..STEPS {
            world.step();
        }
        acts += world.acts;
    }
    // Or it would prove nothing.
    assert!(u64::from(acts) > RUNS * STEPS / 10, "{acts}");
}
