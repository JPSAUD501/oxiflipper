// SPDX-License-Identifier: GPL-3.0-only

//! A Flipper with no hardware: the crates that a real one runs, `crates/link`, `crates/device`, `crates/ui` and the
//! areas, joined as the firmware will join them. Time and bytes come in as values, and the only one who holds its keys is
//! whoever calls [`Flipper::act`].

use std::collections::VecDeque;

use oxiflipper_area_connection as connection;
use oxiflipper_catalog::{Options, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_device::{End as Ends, Messages};
use oxiflipper_link::{
    Area, Areas, Asked, Decision, End, Link, MOST_PAIRINGS, Manners, NotSaid, Order, Pairing, Program, SessionId,
    Ticket, problem,
};
use oxiflipper_ports::Permit;
use oxiflipper_protocol::{
    Kept as KeptReply, KeptDetail,
    gui::{InputKey, InputType, ScreenFrame, ScreenOrientation},
    oxi::{
        ActorWay, ConnectionForget, JobFound, ProblemCode, Reply, Request, ScreenImageResult, ScreenImageResultTurn,
        SignalSendResult, StatusResult, TagReadResult, TagReadTechnology,
    },
    pb::{CommandStatus as Status, SaidMainContent as Said},
};
use oxiflipper_ui::{Ending, Reply as Answered, Settings, Told, settings::LockAfter};

use super::{
    inside::{Inside, written},
    people::People,
    room::Room,
};
use crate::picture::Picture;

/// Programs that can be connected at once.
pub const SESSIONS: usize = 2;
const MANNERS: Manners = Manners { asks: true, works_locked: false };
/// What the tag that is not there has, and how long each part of a job takes, in milliseconds.
const PARTS: u32 = 16;
const PART_TAKES: u64 = 100;

pub const FIRMWARE: &str = "Oxiflipper";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the person does. None of it can be asked for through the link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// The answer to the question of a program.
    Yes,
    No,
    Press(Key),
    Hold(Key),
    /// Takes back every pairing.
    Forget,
    Lock,
    TakeCard,
    PutCard,
    /// Nothing more fits on it.
    FillCard,
    /// The cable, out and in again.
    Unplug,
    /// Off and on again. What it has in memory is gone, and the pairings and the card are not.
    Restart,
}

/// What the person sees on the device, or hears of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Asks {
        program: String,
        code: Option<u32>,
    },
    AsksNoMore,
    /// The display says who acts, and nobody when it is empty.
    Acts(String),
    /// Back stopped this one.
    Stopped(String),
    Started {
        job: u32,
        operation: &'static str,
    },
    Ended {
        job: u32,
    },
    Rings {
        hour: u8,
        minute: u8,
    },
    /// It lights up, sounds and vibrates, so that somebody finds it.
    IsHere,
    TurnedOff,
    /// It waits for a computer that writes its firmware.
    Waits,
}

/// What it still knows when it starts again.
pub struct Kept {
    pairings: [Option<Pairing>; MOST_PAIRINGS],
    settings: Settings,
    options: Options,
}

impl Kept {
    /// Of a new device.
    pub fn new() -> Self {
        let mut settings = Settings { sound: Some(false), ..Settings::default() };
        settings.lock.after = LockAfter::Never;
        Self { pairings: [None; MOST_PAIRINGS], settings, options: Options::default() }
    }
}

/// From one start to the next.
pub struct Flipper<'r, 'b> {
    link: Link<SESSIONS>,
    /// Of the programs that ask with the messages of every Flipper.
    messages: Messages<SESSIONS>,
    inside: Inside<'r, 'b>,
    question: Option<u32>,
    /// What still has to go out, in its order.
    answers: VecDeque<(Ticket, Answer)>,
    job: Option<Job>,
    asks: Option<Asks>,
    /// What a program draws on the display that it has.
    lent: Option<Picture>,
    picture: Picture,
    acting: String,
    /// It has no power, though nobody turned it off with its own screen.
    is_out: bool,
}

/// One that is only made up, as no area on this device does it yet.
struct Job {
    number: u32,
    kind: Kind,
    began: u64,
    told: u32,
    parts: u32,
}

#[derive(Clone, Copy)]
enum Kind {
    Tag,
    Signal,
}

/// A program wants some of those forgotten that the person let in, and waits for their answer on the display.
struct Asks {
    job: u32,
    guest: u32,
    thing: u32,
    name: String,
    all: bool,
}

/// What is said to a program that asked in our words.
pub enum Answer {
    /// As its bytes.
    Reply(Vec<u8>),
    /// The link knows a part of it.
    Status(StatusResult<'static>),
    Problem(ProblemCode, KeptDetail),
    /// Those who are let in, from this one on.
    People(u32),
    /// It asked in the words of every Flipper for what this one does not do.
    NotThere,
}

impl<'r, 'b> Flipper<'r, 'b> {
    /// Two that run at once need two chips. With `is_planned` it also does what no firmware does yet.
    pub fn new(room: &'r Room<'b>, kept: Kept, is_planned: bool) -> Self {
        let Kept { pairings, settings, options } = kept;
        let mut link = Link::new(areas(is_planned), pairings, number());
        let inside = Inside::new(room, &mut link, settings, options, is_planned);
        Self {
            link,
            messages: Messages::new(),
            inside,
            question: None,
            answers: VecDeque::new(),
            job: None,
            asks: None,
            lent: None,
            picture: Picture::default(),
            acting: String::new(),
            is_out: false,
        }
    }

    /// What it has in memory is gone, and this is not.
    pub fn take_kept(&mut self) -> Kept {
        let (settings, options) = self.inside.take_settings();
        Kept { pairings: *self.link.pairings(), settings, options }
    }

    pub fn connect(&mut self) -> Option<SessionId> {
        if self.is_off() { None } else { self.link.open(ActorWay::Simulator, MANNERS) }
    }

    /// Any key turns it on again.
    pub fn is_off(&self) -> bool {
        self.is_out || self.inside.shell.is_off()
    }

    pub fn disconnect(&mut self, session: SessionId) {
        self.link.close(session);
        self.inside.shell.program_left();
    }

    /// Takes bytes that came, and says how many. The rest comes again after [`Flipper::go_on`].
    pub fn feed(&mut self, session: SessionId, bytes: &[u8]) -> usize {
        self.link.feed(session, bytes)
    }

    pub fn take(&mut self, session: SessionId, room: &mut [u8]) -> usize {
        self.link.take(session, room)
    }

    pub fn notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.inside.notices)
    }

    pub const fn picture(&self) -> &Picture {
        &self.picture
    }

    /// Whether the device starts again now. Ask once all that it said is out.
    pub fn starts_again(&mut self) -> bool {
        match self.inside.ends.take() {
            Some(Ends::Restart) => return true,
            Some(end @ (Ends::Off | Ends::Dfu)) => {
                self.is_out = true;
                self.inside.notices.push(if end == Ends::Dfu { Notice::Waits } else { Notice::TurnedOff });
            }
            // The link lets nobody ask for these here.
            Some(Ends::Update | Ends::FactoryReset) | None => {}
        }
        self.inside.shell.starts_again()
    }

    /// What the person does with the device in their hand.
    pub fn act(&mut self, act: Act) {
        match act {
            Act::Restart => self.inside.ends = Some(Ends::Restart),
            Act::Press(_) | Act::Hold(_) if self.is_off() => self.inside.ends = Some(Ends::Restart),
            _ if self.is_off() => {}
            Act::Yes | Act::No => {
                let Some(question) = self.question.take() else { return };
                let decision = if act == Act::Yes { Decision::Yes(token()) } else { Decision::No };
                self.link.decide(question, decision);
            }
            Act::Press(key) if self.is_for_program(key, InputType::Short) => {}
            Act::Hold(key) if self.is_for_program(key, InputType::Long) => {}
            // One press of Back does one thing: it stops a program, or it is a key of the screen. For what a program asks
            // it is a no.
            Act::Press(Key::Back) if self.asks.is_none() && self.stops() => {}
            Act::Press(key) => self.inside.press(key),
            Act::Hold(key) => self.inside.hold(key),
            Act::Forget => {
                let programs: Vec<Program> =
                    self.link.pairings().iter().flatten().map(|pairing| pairing.program).collect();
                programs.iter().for_each(|program| self.link.forget(program));
                self.inside.shell.program_left();
            }
            Act::Lock => self.inside.shell.lock(),
            Act::TakeCard | Act::PutCard => {
                self.inside.put_card(act == Act::PutCard);
                self.link.card_changed(self.inside.has_card());
            }
            Act::FillCard => self.inside.fill_card(),
            Act::Unplug => self.link.ask_again(ActorWay::Simulator),
        }
    }

    /// A key goes to the program that has the display, when it wants them.
    fn is_for_program(&mut self, key: Key, how: InputType) -> bool {
        let key = match key {
            Key::Up => InputKey::Up,
            Key::Down => InputKey::Down,
            Key::Right => InputKey::Right,
            Key::Left => InputKey::Left,
            Key::Ok => InputKey::Ok,
            Key::Back => InputKey::Back,
        };
        // A program that reads nothing loses keys, as on a real one.
        [InputType::Press, how, InputType::Release]
            .into_iter()
            .fold(false, |is_its, r#type| self.link.key(key, r#type).unwrap_or(true) || is_its)
    }

    fn stops(&mut self) -> bool {
        let acting = self.link.acting();
        let has_stopped = self.link.stop(self.inside.now());
        if has_stopped {
            self.inside.shell.program_left();
        }
        if let Some(who) = acting.filter(|_| has_stopped) {
            self.inside.notices.push(Notice::Stopped(who.program.as_str().into()));
        }
        has_stopped
    }

    /// Does all that there is to do by now. `now` is in milliseconds, and only goes up. Gives the sessions that are over.
    pub fn go_on(&mut self, now: u64) -> Vec<SessionId> {
        let (was_off, mut over) = (self.is_off(), Vec::new());
        self.inside.pass(&mut self.link, now);
        if self.is_off() {
            if !was_off {
                self.inside.notices.push(Notice::TurnedOff);
            }
            return over;
        }
        loop {
            self.inside.settle(&mut self.link);
            self.make_up();
            self.hear_person();
            let went_on = self.obey(&mut over) | self.say_messages();
            self.answer();
            if !went_on {
                break;
            }
        }
        self.look();
        let acting = self.link.acting().map_or(String::new(), |who| who.program.as_str().into());
        if acting != self.acting {
            self.acting = acting;
            self.inside.notices.push(Notice::Acts(self.acting.clone()));
        }
        over
    }

    /// Whether there was anything to obey.
    fn obey(&mut self, over: &mut Vec<SessionId>) -> bool {
        let mut went_on = false;
        loop {
            let now = self.inside.now();
            let Self { link, messages, inside, .. } = self;
            let Some(order) = link.next(now) else { return went_on };
            went_on = true;
            match order {
                Order::Do { ticket, who, asked: Asked::Old(asked), has_more } => {
                    inside.is_asked_by(who.program.as_str());
                    let is_heard = inside.with_doors(async |device, card| {
                        messages.hear(ticket, &asked, has_more, device, card).await
                    });
                    if !is_heard {
                        self.answers.push_back((ticket, Answer::NotThere));
                    }
                }
                Order::Do { ticket, asked: Asked::Ours(Request::ScreenImage), .. } => {
                    let image = self.image();
                    self.answers.push_back((ticket, image));
                }
                Order::Do { ticket, who, asked: Asked::Ours(asked), .. } => {
                    inside.is_asked_by(who.program.as_str());
                    let then = inside.answer(&asked);
                    let answer = inside.complete(then, &mut self.link);
                    self.answers.push_back((ticket, answer));
                    // First of all, because a program that locked the device is shut out by that.
                    self.answer();
                    self.inside.settle(&mut self.link);
                }
                Order::Start { job, who, asked: Request::ConnectionForget(ConnectionForget { thing, name, all }) } => {
                    let (who, name) = (who.program, name.to_owned());
                    self.ask(job, who.as_str(), Asks { job, guest: 0, thing, name, all });
                }
                Order::Start { job, who, asked } => {
                    inside.is_asked_by(who.program.as_str());
                    let operation = asked.operation().map_or("", |operation| operation.name());
                    inside.notices.push(Notice::Started { job, operation });
                    let (kind, parts) = match asked {
                        Request::SignalSend(asked) => (Kind::Signal, asked.times.max(1)),
                        Request::TagRead(_) => (Kind::Tag, PARTS),
                        _ => {
                            let started = inside.start(job, &asked);
                            inside.has_started(job, started, &mut self.link);
                            continue;
                        }
                    };
                    self.job = Some(Job { number: job, kind, began: now, told: 0, parts });
                }
                Order::Stop { job, code } => {
                    if self.job.as_ref().is_some_and(|made_up| made_up.number == job) {
                        self.end_job(End::Stopped);
                    } else if let Some(asks) = self.asks.take_if(|asks| asks.job == job) {
                        inside.shell.withdraw(asks.guest);
                        self.has_asked(asks.job, End::Stopped);
                    } else {
                        inside.stop(job, code);
                    }
                }
                Order::Abandon(ticket) => {
                    self.answers.retain(|(of, _)| *of != ticket);
                    messages.abandon(ticket);
                }
                Order::Ask(question) => {
                    self.question = Some(question.number);
                    let program = question.who.program.as_str().into();
                    inside.notices.push(Notice::Asks { program, code: question.code });
                }
                Order::AskNoMore => {
                    self.question = None;
                    inside.notices.push(Notice::AsksNoMore);
                }
                Order::Close(session) => over.push(session),
                Order::Draw(frame) => self.lent = Some(picture_of(frame)),
                Order::EndDisplay => self.lent = None,
                // A program taps a key here, and never keeps it down, and no app of a program runs.
                Order::Release(_) | Order::LeaveApp => {}
            }
        }
    }

    /// Whether the answers to the messages of every Flipper go on.
    fn say_messages(&mut self) -> bool {
        let Self { link, messages, inside, .. } = self;
        let mut went_on = false;
        while inside.with_doors(async |device, card| messages.work(link, device, card).await) {
            went_on = true;
        }
        went_on
    }

    fn ask(&mut self, job: u32, who: &str, asks: Asks) {
        let operation = Request::ConnectionForget(asks.request()).operation().map_or("", |operation| operation.name());
        self.inside.notices.push(Notice::Started { job, operation });
        let arrival = connection::question(&asks.request(), who, &People::new(&mut self.link, self.inside.now()));
        match arrival.and_then(|arrival| self.inside.shell.come(arrival)) {
            Ok(guest) => self.asks = Some(Asks { guest, ..asks }),
            Err(code) => self.has_asked(job, End::Failed(code)),
        }
    }

    /// What the person said to a program that waits, and does it when that is a yes.
    fn hear_person(&mut self) {
        let Some(asks) = self.asks.take() else { return };
        let (shell, now) = (&mut self.inside.shell, self.inside.room.body.parts.clock.time());
        let end = match shell.reply(|guest| guest == asks.guest) {
            None => return self.asks = Some(asks),
            Some((_, Answered::Yes(yes))) => {
                match shell.ask(asks.job, &Request::ConnectionForget(asks.request()), Some(yes)) {
                    Ok(order) => {
                        let permit = order.permit.as_ref().map(|permit| permit as &dyn Permit);
                        let Work::Connection(work) = &order.work else { unreachable!("it asked for that") };
                        let ending = People::new(&mut self.link, now).work(work, permit);
                        shell.tell(order.number, Told::Over(ending));
                        match ending {
                            Ending::Done => End::Done,
                            Ending::Stopped => End::Stopped,
                            Ending::Failed(code) => End::Failed(code),
                        }
                    }
                    Err(code) => End::Failed(code),
                }
            }
            Some((_, Answered::No)) => End::Failed(ProblemCode::Refused),
            Some((_, Answered::NotAnswered)) => End::Failed(ProblemCode::NotAnswered),
            Some((_, Answered::Locked)) => End::Failed(ProblemCode::Locked),
            Some((_, Answered::NotDone(code))) => End::Failed(code),
        };
        self.has_asked(asks.job, end);
    }

    fn has_asked(&mut self, job: u32, end: End) {
        self.link.end(job, end, JobFound::ConnectionForget);
        self.inside.notices.push(Notice::Ended { job });
    }

    fn answer(&mut self) {
        while let Some((ticket, answer)) = self.answers.front() {
            if answer.say(&mut self.link, *ticket, self.inside.now()) == Err(NotSaid::Full) {
                return;
            }
            self.answers.pop_front();
        }
    }

    /// Goes on with a job that is only made up.
    fn make_up(&mut self) {
        let now = self.inside.now();
        let Some(job) = &mut self.job else { return };
        let done = u32::try_from((now - job.began) / PART_TAKES).unwrap_or(u32::MAX).min(job.parts);
        if done > job.told {
            job.told = done;
            self.link.progress(job.number, done, job.parts);
        }
        if done == job.parts {
            self.end_job(End::Done);
        }
    }

    fn end_job(&mut self, end: End) {
        let Some(job) = self.job.take() else { return };
        let found = match job.kind {
            Kind::Tag => JobFound::TagRead(TagReadResult {
                technology: TagReadTechnology::Nfc,
                kind: "mifare_classic_1k",
                id: "04A1B2C3",
                read: job.told,
                total: job.parts,
                missing: &[],
                is_wrong: false,
                count: 1,
            }),
            Kind::Signal => JobFound::SignalSend(SignalSendResult { sent: job.told }),
        };
        self.link.end(job.number, end, found);
        self.inside.notices.push(Notice::Ended { job: job.number });
    }

    /// What is on the display.
    fn image(&mut self) -> Answer {
        self.look();
        let turn = match self.picture.turn {
            Turn::Landscape => ScreenImageResultTurn::Landscape,
            Turn::LeftHanded => ScreenImageResultTurn::LandscapeFlipped,
            Turn::Portrait => ScreenImageResultTurn::Portrait,
        };
        let revision = self.inside.revision();
        Answer::Reply(written(&Reply::ScreenImage(ScreenImageResult { revision, turn, picture: &self.picture.dots })))
    }

    /// While the device is locked its own screen stays in front of what a program draws.
    fn look(&mut self) {
        let picture = self.lent.clone().filter(|_| !self.inside.shell.is_locked());
        let picture = picture.unwrap_or_else(|| self.inside.picture());
        if picture != self.picture {
            self.picture = picture;
            self.link.drawn();
        }
        if let Some(revision) = self.inside.new_revision() {
            self.link.screen_changed(revision);
        }
        if self.link.wants_picture() {
            let orientation = match self.picture.turn {
                Turn::Landscape => ScreenOrientation::Horizontal,
                Turn::LeftHanded => ScreenOrientation::HorizontalFlip,
                Turn::Portrait => ScreenOrientation::Vertical,
            };
            self.link.show_picture(ScreenFrame { data: &self.picture.dots, orientation, ..ScreenFrame::default() });
        }
    }
}

/// What a program draws has the size of the display, or it is nothing.
fn picture_of(frame: ScreenFrame<'_>) -> Picture {
    let mut dots = frame.data.to_vec();
    dots.resize(Picture::BYTES, 0);
    Picture { dots, turn: Turn::Landscape }
}

fn areas(is_planned: bool) -> Areas {
    const ALWAYS: [Area; 11] = [
        Area::Device,
        Area::Clock,
        Area::Alert,
        Area::Storage,
        Area::Screen,
        Area::Keys,
        Area::Mirror,
        Area::Display,
        Area::Home,
        Area::Lock,
        Area::Settings,
    ];
    /// The way into the loader is of the same area as an old message that restarts the device.
    const PLANNED: [Area; 9] = [
        Area::Power,
        Area::Tags,
        Area::Signals,
        Area::Connection,
        Area::Files,
        Area::Find,
        Area::Login,
        Area::Apps,
        Area::Diagnostics,
    ];
    let areas = ALWAYS.into_iter().chain(PLANNED.into_iter().filter(|_| is_planned));
    areas.fold(Areas::NONE, Areas::with)
}

impl Asks {
    fn request(&self) -> ConnectionForget<'_> {
        ConnectionForget { thing: self.thing, name: &self.name, all: self.all }
    }
}

impl Answer {
    fn say(&self, link: &mut Link<SESSIONS>, ticket: Ticket, now: u64) -> Result<(), NotSaid> {
        match self {
            Self::Reply(reply) => link.reply_kept(ticket, KeptReply(reply)),
            Self::Status(status) => link.reply(ticket, Reply::Status(*status)),
            Self::Problem(code, detail) => link.reply(ticket, Reply::Problem(problem(*code).with(detail.get()))),
            Self::People(first) => People::new(link, now).list(ticket, *first),
            Self::NotThere => link.say(ticket, Status::ErrorNotImplemented, Said::Empty, false),
        }
    }
}

fn token() -> [u8; 16] {
    let mut token = [0; 16];
    getrandom::fill(&mut token).expect("the computer has a source of chance");
    token
}

pub fn number() -> u32 {
    getrandom::u32().expect("the computer has a source of chance")
}
