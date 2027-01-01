// SPDX-License-Identifier: GPL-3.0-only

//! Three programs, a person and a device do things in an order that comes from chance, always the same one. What Back and
//! the lock promise has to hold in each. Every review found an order that nobody had thought of, so this looks for them.
//!
//! One of the programs has two connections. Each is what it says it is, but it does not always say it at first.

use std::collections::HashMap;

use oxiflipper_client::{
    oxi::{Message as Ours, event, message::Body},
    pb::{Main, main::Content},
    pb_app, pb_gui, pb_storage as storage, result,
};
use oxiflipper_link::{
    Area, Areas, Decision, End, MOST_PAIRINGS, Manners, NotSaid, Room, SessionId, Ticket, Who,
    typed::{Asked, Link, Order},
};
use oxiflipper_protocol::{
    Written,
    app::AppState,
    gui::{InputKey, InputType, ScreenFrame},
    oxi::{ActorWay, Request},
    pb::{CommandStatus, HeardMainContent as Heard, SaidMainContent},
};
use prost::Message as _;
use serde_json::{Value, json};

/// How long a program that Back stopped can only read.
const REFUSED_FOR: u64 = 10_000;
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

/// A connection of a program. No two have the same name and come the same way.
struct Program {
    name: &'static str,
    way: ActorWay,
    session: Option<SessionId>,
    /// It showed in this session that it is the paired one.
    is_known: bool,
    sends: Vec<u8>,
    command_id: u32,
    file: Option<u32>,
    /// Where it last did more than listen.
    acted_in: Option<SessionId>,
    /// Back stopped it in a session, then.
    stopped: Option<(SessionId, u64)>,
}

/// What a pairing is, whoever shows it.
#[derive(Default)]
struct Pairing {
    secret: Option<Value>,
    stopped_at: Option<u64>,
    /// Back stopped it, and it did not hear of it.
    is_unaware: bool,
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

struct Job {
    number: u32,
    sends: bool,
    /// It was told to stop.
    is_told: bool,
    /// Which program began it, and where.
    by: usize,
    session: Option<SessionId>,
}

struct World<'r> {
    link: Link<'r, 4>,
    chance: Chance,
    now: u64,
    programs: [Program; 4],
    pairings: HashMap<&'static str, Pairing>,
    /// When Back stopped one that nobody paired and that came this way.
    strangers: HashMap<u8, u64>,
    is_locked: bool,
    /// Its number, who asks, and whether that is to be paired.
    question: Option<(u32, usize, bool)>,
    /// What waits for its answer, and what it holds.
    waits: Vec<(Ticket, What)>,
    keys: Vec<InputKey>,
    has_display: bool,
    app: Option<Ticket>,
    files: Vec<Ticket>,
    jobs: Vec<Job>,
    secrets: u8,
    acts: u32,
}

impl<'r> World<'r> {
    fn new(room: &'r mut Room<4>, seed: u64) -> Self {
        let areas = [Area::Device, Area::Storage, Area::Keys, Area::Mirror, Area::Display, Area::Apps];
        let areas = areas.into_iter().chain([Area::Tags, Area::Signals]).fold(Areas::NONE, Areas::with);
        let program = |name, way| Program {
            name,
            way,
            session: None,
            is_known: false,
            sends: Vec::new(),
            command_id: 0,
            file: None,
            acted_in: None,
            stopped: None,
        };
        Self {
            link: Link::new(room, areas, [None; MOST_PAIRINGS], 7),
            chance: Chance(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
            now: 1_000,
            programs: [
                program("claude", ActorWay::Usb),
                program("codex", ActorWay::Bluetooth),
                program("goose", ActorWay::Usb),
                program("claude", ActorWay::Bluetooth),
            ],
            pairings: HashMap::new(),
            strangers: HashMap::new(),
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

    /// Not always with the secret at first, but one that showed it does not hide it.
    fn says_hello(&mut self, index: usize) {
        let Program { name, is_known, .. } = self.programs[index];
        let shows = is_known || self.chance.below(3) > 0;
        let secret = self.pairings.entry(name).or_default().secret.clone().filter(|_| shows);
        self.asks(index, "hello", json!({ "program": name, "token": secret.unwrap_or(json!("")) }));
    }

    fn index(&self, who: &Who) -> usize {
        let is_it = |program: &Program| program.name == who.program.as_str() && program.way == who.way;
        self.programs.iter().position(is_it).expect("one of them")
    }

    /// Nobody whom the person stopped does more than read before the time is over and it heard of it, and nobody does on a
    /// locked device.
    fn acts(&mut self, index: usize) {
        self.acts += 1;
        // What the link said until now tells who it takes them for.
        for index in 0..self.programs.len() {
            self.hears(index);
        }
        let now = self.now;
        let holds = |at: u64| now < at + REFUSED_FOR;
        let program = &mut self.programs[index];
        let name = program.name;
        assert!(!self.is_locked, "{name} acts on a locked device");
        let here = program.stopped.filter(|(session, _)| Some(*session) == program.session).map(|(_, at)| at);
        assert!(!here.is_some_and(holds), "{name} acts after Back in the same session");
        if program.is_known {
            let pairing = self.pairings.entry(name).or_default();
            assert!(!pairing.stopped_at.is_some_and(holds), "{name} acts after Back");
            assert!(!pairing.is_unaware, "{name} acts and does not know of Back");
        } else {
            let stopped_at = self.strangers.get(&(program.way as u8)).copied();
            assert!(!stopped_at.is_some_and(holds), "{name} acts after Back, and nobody paired it");
        }
    }

    /// What Back promises about a program. One that did it all in a session that is over, before it said who it is, can be
    /// anyone, so nothing is promised about the one that comes after it.
    fn is_stopped(&mut self, index: usize) {
        let program = &self.programs[index];
        let (name, way, is_known) = (program.name, program.way, program.is_known);
        let mut jobs = self.jobs.iter().filter(|job| job.by == index).peekable();
        let is_here = match jobs.peek() {
            Some(_) => jobs.all(|job| job.session == program.session),
            None => program.acted_in == program.session,
        };
        if program.session.is_none() || !is_here {
            return;
        }
        if !is_known {
            self.strangers.insert(way as u8, self.now);
            self.programs[index].stopped = program.session.map(|session| (session, self.now));
            return;
        }
        let pairing = self.pairings.entry(name).or_default();
        (pairing.stopped_at, pairing.is_unaware) = (Some(self.now), true);
        for program in self.programs.iter_mut().filter(|program| program.name == name && program.is_known) {
            program.stopped = program.session.map(|session| (session, self.now));
        }
    }

    /// The link takes it for the paired one from now on. When Back stopped it before, that is no longer about others.
    fn is_known(&mut self, index: usize) {
        let program = &mut self.programs[index];
        if !program.is_known && program.stopped.is_some_and(|(session, _)| Some(session) == program.session) {
            self.strangers.remove(&(program.way as u8));
        }
        program.is_known = true;
    }

    /// The link takes it for a stranger from now on. What it did as the paired one is not what this one did.
    fn is_unknown(&mut self, index: usize) {
        let program = &mut self.programs[index];
        if std::mem::take(&mut program.is_known) {
            program.acted_in = None;
            for job in self.jobs.iter_mut().filter(|job| job.by == index) {
                job.session = None;
            }
        }
    }

    /// The pairing with this name is gone.
    fn is_forgotten(&mut self, name: &str) {
        for index in 0..self.programs.len() {
            if self.programs[index].name == name {
                self.is_unknown(index);
            }
        }
        if let Some(pairing) = self.pairings.get_mut(name) {
            (pairing.stopped_at, pairing.is_unaware) = (None, false);
        }
    }

    fn holds_nothing(&self) -> bool {
        let runs = self.jobs.iter().any(|job| !job.is_told);
        let is_answered = self.waits.iter().all(|(_, what)| *what == What::LetGo);
        self.keys.is_empty() && self.files.is_empty() && is_answered && !self.has_display && self.app.is_none() && !runs
    }

    /// The next order, done as far as it can be at once. False when there is none.
    fn does_one(&mut self) -> bool {
        let Some(order) = self.link.next(self.now) else { return false };
        match order {
            Order::Do { ticket, who, asked, has_more } => {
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
                    let index = self.index(&who);
                    self.acts(index);
                    self.programs[index].acted_in = self.programs[index].session;
                }
            }
            Order::Start { job, who, asked } => {
                let (sends, is_seen) = (matches!(asked, Request::SignalSend(_)), !matches!(asked, Request::TagRead(_)));
                let index = self.index(&who);
                let session = self.programs[index].session;
                assert!(!sends || self.jobs.iter().all(|job| !job.sends), "two send at once");
                self.jobs.push(Job { number: job, sends, is_told: false, by: index, session });
                self.acts(index);
                if is_seen {
                    self.programs[index].acted_in = session;
                }
            }
            Order::Stop { job, .. } => {
                let told = self.jobs.iter_mut().find(|own| own.number == job).expect("it runs");
                assert!(!std::mem::replace(&mut told.is_told, true), "it is told once");
            }
            Order::Abandon(ticket) => {
                self.waits.retain(|(own, _)| *own != ticket);
                self.files.retain(|own| *own != ticket);
            }
            Order::Ask(question) => {
                assert!(!self.is_locked, "a question on a locked device");
                self.question = Some((question.number, self.index(&question.who), question.code.is_some()));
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
                    let Program { name, is_known, .. } = self.programs[index];
                    if let Some(event::What::Job(job)) = event.what
                        && is_known
                        && job.by.as_ref().is_none_or(|by| by.program != name)
                    {
                        let why = job.problem.unwrap_or_default().code().as_str_name();
                        assert!(!["STOPPED_BY_PERSON", "NOT_PAIRED"].contains(&why), "{name} hears {why} of another");
                    }
                }
                Some(Content::Oxi(Ours { body: Some(Body::Reply(reply)) })) => {
                    let mut said = result(&reply);
                    let name = self.programs[index].name;
                    if said["token"].is_string() {
                        self.pairings.entry(name).or_default().secret = Some(said["token"].take());
                    }
                    match said["is_paired"].as_bool() {
                        Some(true) => self.is_known(index),
                        // It asked twice before it heard anything, and did not show its secret the second time.
                        Some(false) => self.is_unknown(index),
                        None => {}
                    }
                    if said["code"] == "STOPPED_BY_PERSON" && self.programs[index].is_known {
                        self.pairings.entry(name).or_default().is_unaware = false;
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
            self.programs[index].is_known = false;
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
            }
            _ => {
                let pairing = self.link.pairings().iter().flatten().next().copied();
                if let Some(pairing) = pairing {
                    self.link.forget(&pairing.program);
                    self.is_forgotten(pairing.program.as_str());
                }
            }
        }
    }

    fn person_answers(&mut self) {
        let Some((number, index, is_pairing)) = self.question.take() else { return };
        let is_yes = self.chance.below(6) > 0;
        self.secrets += 1;
        self.link.decide(number, if is_yes { Decision::Yes([self.secrets; 16]) } else { Decision::No });
        if is_yes && is_pairing {
            self.is_forgotten(self.programs[index].name);
            self.is_known(index);
            self.programs[index].stopped = None;
        }
        self.settle();
    }

    fn turns_the_lock(&mut self) {
        self.is_locked = !self.is_locked;
        self.link.set_locked(self.is_locked);
        self.settle();
        assert!(!self.is_locked || self.holds_nothing(), "something is held after the lock");
    }

    /// As often as it stops someone. Each press stops another one of the three pairings, or all strangers of one of the two
    /// ways.
    fn presses_back(&mut self) {
        for _ in 0..=5 {
            let acting = self.link.acting();
            if !self.link.stop(self.now) {
                self.settle();
                return assert!(self.holds_nothing(), "something is held after Back");
            }
            self.is_stopped(self.index(&acting.expect("who is stopped")));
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
                let index = self.chance.below(4) as usize;
                self.program_does_something(index);
            }
            6 | 7 => self.person_does_something(),
            8 => {
                self.now += self.chance.below(8_000);
                self.link.screen_changed(1);
                self.link.card_changed(true);
                self.link.drawn();
            }
            _ => {
                if let Some(job) = self.jobs.pop() {
                    self.link.end(job.number, End::Stopped, Written::default());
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
    // What the link before left there is nothing to the next one.
    let mut room = Box::new(Room::new());
    for seed in 1..=RUNS {
        let mut world = World::new(&mut room, seed);
        for _ in 0..STEPS {
            world.step();
        }
        acts += world.acts;
    }
    // Or it would prove nothing.
    assert!(u64::from(acts) > RUNS * STEPS / 10, "{acts}");
}
