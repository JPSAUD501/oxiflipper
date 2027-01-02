// SPDX-License-Identifier: GPL-3.0-only

//! A Flipper with no hardware: the crates that a real one runs, `crates/link`, `crates/device`, `crates/ui` and the
//! areas, joined as the firmware will join them. Time and bytes come in as values, and the only one who holds its keys is
//! whoever calls [`Flipper::act`].

use std::{cell::RefCell, collections::VecDeque};

use oxiflipper_area_connection as connection;
use oxiflipper_area_update::INSTALLS;
use oxiflipper_catalog::{Options, Work, tv_colors};
use oxiflipper_design::{Frame, Key, Turn};
use oxiflipper_device::{End as Ends, Messages};
use oxiflipper_link::{
    Area, Areas, Decision, End, Link, MOST_PAIRINGS, Manners, NotSaid, Pairing, Program, SessionId, Ticket, Who,
    problem,
    typed::{self, Asked, Order, Orders},
};
use oxiflipper_ports::Permit;
use oxiflipper_protocol::{
    Everyone, Kept as KeptReply, KeptDetail,
    gui::{ScreenFrame, ScreenOrientation},
    oxi::{
        ActorWay, App, AppDeleteResult, AppExitResult, AppInstallResult, AppKind, AppListResult, AppStartResult,
        AppStatusResult, AppStatusResultState, ConnectionForget, JobFound, ProblemCode, Reply, Request,
        ScreenImageResult, ScreenImageResultTurn, ScriptListResult, ScriptOutputResult, ScriptRunResult,
        ScriptRunResultEnd as ScriptEnd, SignalSendResult, StatusResult, TagReadResult, TagReadTechnology,
        UpdateInstallResult, UpdateLastResult, UpdateProblem,
    },
    pb::{CommandStatus as Status, HeardMainContent as Heard},
};
use oxiflipper_ui::{Arrival, Ending, Reply as Answered, Settings, Told, card_code, settings::LockAfter};

use super::{
    apps::{self, Listed},
    inside::{Inside, written},
    people::People,
    room::Room,
    update::{self, Last, Refused},
};
use crate::picture::Picture;

/// Programs that can be connected at once.
pub const SESSIONS: usize = 2;
const WAY: ActorWay = ActorWay::Simulator;
/// What the tag that is not there has, and how long each part of a job takes, in milliseconds.
const PARTS: u32 = 16;
const PART_TAKES: u64 = 100;
/// The most apps in one answer. The definitions say the same.
const APPS: usize = 4;
/// Before that nobody read a question, and the keys do nothing on it. In milliseconds.
const READS: u64 = 1_000;

pub const FIRMWARE: &str = "Oxiflipper";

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
    /// A program wants to install this, and the display asks.
    AsksToInstall {
        program: String,
        name: String,
    },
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
    version: String,
    last_update: Option<Last>,
}

impl Kept {
    /// Of a new device.
    pub fn new() -> Self {
        let mut settings = Settings { sound: Some(false), ..Settings::default() };
        settings.lock.after = LockAfter::Never;
        Self {
            pairings: [None; MOST_PAIRINGS],
            settings,
            options: Options::default(),
            version: env!("CARGO_PKG_VERSION").into(),
            last_update: None,
        }
    }
}

/// From one start to the next.
pub struct Flipper<'r, 'b> {
    link: RefCell<Link<'static, SESSIONS>>,
    orders: Orders,
    /// Of the programs that ask with the messages of every Flipper.
    messages: Messages<SESSIONS>,
    inside: Inside<'r, 'b>,
    last_update: Option<Last>,
    question: Option<u32>,
    /// What still has to go out, in its order.
    answers: VecDeque<(Ticket, Answer)>,
    job: Option<Job>,
    /// A program closes the app that is open.
    closes: bool,
    asks: Option<Asks>,
    picture: Picture,
    acting: String,
    /// The script that ran last, and how it ended. Only one that is paused is still there.
    script: Option<(String, ScriptEnd)>,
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

enum Kind {
    Tag,
    Signal,
    Install {
        path: String,
        group: String,
        may_be_unsigned: bool,
    },
    Delete {
        id: String,
        for_good: bool,
        keep_files: bool,
    },
    /// It goes on until somebody closes it.
    App {
        id: String,
        name: String,
        refusal: &'static str,
    },
    /// The person has to answer the question with this number, and may have said what to answer.
    Update {
        path: String,
        name: String,
        question: u32,
        answer: Option<bool>,
        presses_at: u64,
    },
    LastUpdate,
    /// As an app, it is only a name here, and it ends by itself.
    Script,
    /// Another one is paused.
    ScriptWaits,
    EndScript,
    Scripts,
    /// It ends at once, because of this.
    Not(ProblemCode),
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
    /// The version, and the rest. The link knows a part of it.
    Status(String, StatusResult<'static>),
    Problem(ProblemCode, KeptDetail),
    /// Those who are let in, from this one on.
    People(u32),
    /// To one that asked in the words of every Flipper.
    Old(Status),
}

impl<'r, 'b> Flipper<'r, 'b> {
    /// Two that run at once need two chips. With `is_planned` it also does what no firmware does yet.
    pub fn new(room: &'r Room<'b>, kept: Kept, is_planned: bool) -> Self {
        let Kept { pairings, settings, options, version, last_update } = kept;
        // Its memory stays behind when the device restarts. This is a program that runs for a while on a computer.
        let mut link = Link::new(Box::leak(Box::default()), areas(is_planned), pairings, number());
        let inside = Inside::new(room, &mut link, (settings, options), version, is_planned);
        Self {
            link: RefCell::new(link),
            orders: Orders::default(),
            messages: Messages::new(),
            inside,
            last_update,
            question: None,
            answers: VecDeque::new(),
            job: None,
            closes: false,
            asks: None,
            picture: Picture::default(),
            acting: String::new(),
            script: None,
            is_out: false,
        }
    }

    /// What it has in memory is gone, and this is not.
    pub fn take_kept(&mut self) -> Kept {
        let (settings, options) = self.inside.take_settings();
        let (version, last_update) = (std::mem::take(&mut self.inside.version), self.last_update.take());
        Kept { pairings: *self.link.get_mut().pairings(), settings, options, version, last_update }
    }

    pub fn connect(&mut self) -> Option<SessionId> {
        if self.is_off() {
            return None;
        }
        let works_locked = self.inside.shell.settings.lock.lets(WAY);
        self.link.get_mut().open(WAY, Manners { asks: true, works_locked })
    }

    /// Any key turns it on again.
    pub fn is_off(&self) -> bool {
        self.is_out || self.inside.shell.is_off()
    }

    pub fn disconnect(&mut self, session: SessionId) {
        self.link.get_mut().close(session);
        self.inside.shell.program_left();
    }

    /// Takes bytes that came, and says how many. The rest comes again after [`Flipper::go_on`].
    pub fn feed(&mut self, session: SessionId, bytes: &[u8]) -> usize {
        self.link.get_mut().feed(session, bytes)
    }

    pub fn take(&mut self, session: SessionId, room: &mut [u8]) -> usize {
        self.link.get_mut().take(session, room)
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
                if let Some(Job { kind: Kind::Update { answer, .. }, .. }) = &mut self.job {
                    *answer = Some(act == Act::Yes);
                    return;
                }
                let Some(question) = self.question.take() else { return };
                let decision = if act == Act::Yes { Decision::Yes(token()) } else { Decision::No };
                self.link.get_mut().decide(question, decision);
            }
            // One press of Back does one thing: it stops a program, or it is a key of the screen. For what a program asks
            // it is a no.
            Act::Press(Key::Back) if self.asks.is_none() && self.stops() => {}
            Act::Press(key) => self.inside.press(key),
            Act::Hold(key) => {
                // A display that a program has is taken as the key goes down, and the rest is as for any held key.
                if key == Key::Back && self.link.get_mut().acting().is_some() {
                    self.stops();
                }
                self.inside.hold(key);
            }
            Act::Forget => {
                let programs: Vec<Program> =
                    self.link.get_mut().pairings().iter().flatten().map(|pairing| pairing.program).collect();
                programs.iter().for_each(|program| self.link.get_mut().forget(program));
                self.inside.shell.program_left();
            }
            Act::Lock => self.inside.shell.lock(),
            Act::TakeCard | Act::PutCard => {
                self.inside.put_card(act == Act::PutCard);
                self.link.get_mut().card_changed(self.inside.has_card());
            }
            Act::FillCard => self.inside.fill_card(),
            Act::Unplug => self.link.get_mut().ask_again(ActorWay::Simulator),
        }
    }

    fn stops(&mut self) -> bool {
        // An alarm, or the lock, is over the display that a program has, and Back is for that.
        if self.inside.shell.is_over_lent() {
            return false;
        }
        let acting = self.link.get_mut().acting().copied();
        let has_stopped = self.link.get_mut().stop(self.inside.now());
        if has_stopped {
            self.inside.shell.program_left();
        }
        if let Some(who) = acting.filter(|_| has_stopped) {
            self.inside.notices.push(Notice::Stopped(name_of(who)));
        }
        has_stopped
    }

    /// Does all that there is to do by now. `now` is in milliseconds, and only goes up. Gives the sessions that are over.
    pub fn go_on(&mut self, now: u64) -> Vec<SessionId> {
        let (was_off, mut over) = (self.is_off(), Vec::new());
        self.inside.pass(self.link.get_mut(), now);
        if self.is_off() {
            if !was_off {
                self.inside.notices.push(Notice::TurnedOff);
            }
            return over;
        }
        loop {
            self.inside.settle(self.link.get_mut());
            self.make_up();
            self.hear_person();
            let went_on = self.obey(&mut over) | self.say_messages();
            self.answer();
            let Self { link, inside, .. } = self;
            let link = link.get_mut();
            inside.shell.give_keys(|key, r#type| link.key(key, r#type) != Err(NotSaid::Full));
            if !went_on {
                break;
            }
        }
        self.look();
        let acting = self.link.get_mut().acting().copied().map_or(String::new(), name_of);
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
            let Self { link, orders, inside, script, job: running, .. } = self;
            let link = link.get_mut();
            let Some(order) = orders.next(link, now) else { return went_on };
            went_on = true;
            match all_read(order) {
                Order::Do { ticket, who, asked: Asked::Old(Heard::GuiStartVirtualDisplayRequest(asked)), .. } => {
                    let is_lent = inside.shell.lends(who.program.as_str(), who.way).is_ok();
                    let first = asked.first_frame.and_then(|frame| frame.data.try_into().ok());
                    if let Some(first) = first.filter(|_| is_lent) {
                        inside.shell.draws(first);
                    }
                    let status = if is_lent { Status::Ok } else { Status::ErrorBusy };
                    self.answers.push_back((ticket, Answer::Old(status)));
                }
                Order::Draw(frame) => {
                    if let Ok(picture) = frame.data.try_into() {
                        inside.shell.draws(picture);
                    }
                }
                Order::EndDisplay => inside.shell.lent_is_over(),
                Order::Do { ticket, who, asked: Asked::Old(_), has_more } => {
                    inside.is_asked_by(who.program.as_str());
                    if Messages::<SESSIONS>::takes(link.heard().number()) {
                        orders.keep(ticket, has_more);
                    } else {
                        self.answers.push_back((ticket, Answer::Old(Status::ErrorNotImplemented)));
                    }
                }
                Order::Do { ticket, asked: Asked::Ours(Request::ScreenImage), .. } => {
                    let image = self.image();
                    self.answers.push_back((ticket, image));
                }
                Order::Do { ticket, asked: Asked::Ours(Request::ScriptOutput), .. } => {
                    let output = script.as_ref().map(|(path, end)| {
                        let printed = "Nothing runs in a simulated Flipper.\n";
                        ScriptOutputResult { path, end: *end, printed, ..ScriptOutputResult::default() }
                    });
                    let output = written(&Reply::ScriptOutput(output.unwrap_or_default()));
                    self.answers.push_back((ticket, Answer::Reply(output)));
                }
                Order::Do { ticket, who, asked: Asked::Ours(asked), .. } => {
                    inside.is_asked_by(who.program.as_str());
                    let open = running.as_ref().filter(|job| matches!(job.kind, Kind::App { .. }));
                    self.closes |= asked == Request::AppExit && open.is_some();
                    let answer = match of_apps(inside, open, &asked) {
                        Some(answer) => answer,
                        None => {
                            let then = inside.answer(&asked);
                            inside.complete(then, self.link.get_mut())
                        }
                    };
                    self.answers.push_back((ticket, answer));
                    // First of all, because a program that locked the device is shut out by that.
                    self.answer();
                    self.inside.settle(self.link.get_mut());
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
                        Request::AppInstall(asked) => {
                            let (path, group) = (asked.path.into(), asked.group.into());
                            (Kind::Install { path, group, may_be_unsigned: asked.may_be_unsigned }, 0)
                        }
                        Request::AppDelete(asked) => {
                            let (for_good, keep_files) = (asked.for_good, asked.keep_files);
                            (Kind::Delete { id: asked.id.into(), for_good, keep_files }, 0)
                        }
                        Request::AppStart(asked) => {
                            let is_it = |app: &Listed| app.id == asked.name || app.name == asked.name;
                            let apps = inside.files(async |files| apps::list(files, "").await);
                            let kind = match apps.map(|apps| apps.into_iter().find(is_it)) {
                                Ok(Some(_)) if !asked.may_be_unsigned => Kind::Not(ProblemCode::Unsupported),
                                Ok(Some(Listed { id, name, refusal, .. })) => Kind::App { id, name, refusal },
                                Ok(None) => Kind::Not(ProblemCode::NotFound),
                                Err(code) => Kind::Not(code),
                            };
                            (kind, 0)
                        }
                        Request::UpdateInstall(asked) => {
                            let program = who.program.as_str();
                            let name = inside.files(async |files| update::name(files, asked.path).await);
                            let question = name.and_then(|name| {
                                let arrival = Arrival::new(&INSTALLS).from(program).and_then(|it| it.about(&name));
                                Ok((name, inside.shell.come(arrival.ok_or(ProblemCode::Invalid)?)?))
                            });
                            let kind = match question {
                                Ok((name, question)) => {
                                    let (program, path) = (program.into(), asked.path.into());
                                    inside.notices.push(Notice::AsksToInstall { program, name: name.clone() });
                                    Kind::Update { path, name, question, answer: None, presses_at: now + READS }
                                }
                                Err(code) => Kind::Not(code),
                            };
                            (kind, 0)
                        }
                        Request::UpdateLast => (Kind::LastUpdate, 0),
                        Request::ScriptRun(asked) => match script {
                            Some((_, ScriptEnd::Paused)) => (Kind::ScriptWaits, 0),
                            _ => match inside.files(async |files| apps::read(files, asked.path).await) {
                                Err(error) => (Kind::Not(card_code(error)), 0),
                                Ok(_) => {
                                    *script = Some((asked.path.into(), ScriptEnd::Runs));
                                    (Kind::Script, PARTS)
                                }
                            },
                        },
                        Request::ScriptEnd => (Kind::EndScript, 0),
                        Request::ScriptList(_) => (Kind::Scripts, 0),
                        Request::TagRead(_) => (Kind::Tag, PARTS),
                        _ => {
                            let started = inside.start(job, &asked);
                            inside.has_started(job, started, self.link.get_mut());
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
                // The messages ask the link whether somebody still waits.
                Order::Abandon(ticket) => self.answers.retain(|(of, _)| *of != ticket),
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
                // A program taps a key here, and never keeps it down, and no app of a program runs.
                Order::Release(_) | Order::LeaveApp => {}
            }
        }
    }

    /// Whether the answers to the messages of every Flipper go on.
    fn say_messages(&mut self) -> bool {
        let Self { link, messages, inside, .. } = self;
        let mut went_on = false;
        loop {
            let round = inside.with_doors(async |device, card| messages.work(link, device, card).await);
            went_on |= round.has_moved;
            if !round.goes_on {
                return went_on;
            }
        }
    }

    fn ask(&mut self, job: u32, who: &str, asks: Asks) {
        let operation = Request::ConnectionForget(asks.request()).operation().map_or("", |operation| operation.name());
        self.inside.notices.push(Notice::Started { job, operation });
        let arrival = connection::question(&asks.request(), who, &People::new(self.link.get_mut(), self.inside.now()));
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
                        let order = shell.whole(order).expect("the memory of a computer has all of its screens");
                        let permit = order.permit.as_ref().map(|permit| permit as &dyn Permit);
                        let Work::Connection(work) = &order.work else { unreachable!("it asked for that") };
                        let ending = People::new(self.link.get_mut(), now).work(work, permit);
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
            // Only a guest with a third answer has Right, and this question has two.
            Some((_, Answered::No | Answered::Right)) => End::Failed(ProblemCode::Refused),
            Some((_, Answered::NotAnswered)) => End::Failed(ProblemCode::NotAnswered),
            Some((_, Answered::Locked)) => End::Failed(ProblemCode::Locked),
            Some((_, Answered::NotDone(code))) => End::Failed(code),
        };
        self.has_asked(asks.job, end);
    }

    fn has_asked(&mut self, job: u32, end: End) {
        self.link.get_mut().end(job, end, &JobFound::ConnectionForget.by::<Everyone>());
        self.inside.notices.push(Notice::Ended { job });
    }

    fn answer(&mut self) {
        while let Some((ticket, answer)) = self.answers.front() {
            if answer.say(self.link.get_mut(), *ticket, self.inside.now()) == Err(NotSaid::Full) {
                return;
            }
            self.answers.pop_front();
        }
    }

    /// Goes on with a job that is only made up.
    fn make_up(&mut self) {
        let now = self.inside.now();
        let Some(job) = &mut self.job else { return };
        match &job.kind {
            Kind::App { refusal: "", .. } if std::mem::take(&mut self.closes) => return self.end_job(End::Done),
            Kind::App { refusal: "", .. } => return,
            Kind::Update { .. } => return self.ask_to_install(),
            _ => {}
        }
        let done = u32::try_from((now - job.began) / PART_TAKES).unwrap_or(u32::MAX).min(job.parts);
        if done > job.told {
            job.told = done;
            self.link.get_mut().progress(job.number, done, job.parts);
        }
        if done == job.parts {
            self.end_job(End::Done);
        }
    }

    /// Waits for the person, and then installs what they said yes to.
    fn ask_to_install(&mut self) {
        let Some(Job { kind: Kind::Update { path, name, question, answer, presses_at }, .. }) = &mut self.job else {
            return;
        };
        let inside = &mut self.inside;
        let now = inside.now();
        if let Some(is_yes) = *answer
            && now >= *presses_at
        {
            // One key at a time, as the shell takes no yes from who taps in a hurry.
            *presses_at = now + READS;
            let frame = inside.shell.draw();
            let key = match is_yes {
                false => Some(Key::Back),
                true if !frame.commits(Key::Ok) => Some(Key::Down),
                // A long name goes by first, and until then OK does nothing.
                true => frame.meaning(Key::Ok).map(|_| Key::Ok),
            };
            if let Some(key) = key {
                inside.press(key);
            }
        }
        let end = match inside.shell.reply(|number| number == *question) {
            None => return,
            Some((_, Answered::Yes(_))) => match inside.files(async |files| update::install(files, path).await) {
                Ok(version) => {
                    let from = std::mem::replace(&mut inside.version, version);
                    self.last_update = Some(Last { to: name.clone(), from });
                    // Its job is gone with it.
                    inside.ends = Some(Ends::Restart);
                    return;
                }
                Err(Refused::Problem(problem)) => {
                    let file = problem.part.map_or("", |part| part.name());
                    let (step, reason) = (problem.step.name(), problem.reason.name());
                    let problem = Some(UpdateProblem { step, reason, file, code: "" });
                    let Some(job) = self.job.take() else { return };
                    let found =
                        JobFound::UpdateInstall(UpdateInstallResult { problem, ..UpdateInstallResult::default() });
                    self.link.get_mut().end(job.number, End::Done, &found.by::<Everyone>());
                    return self.inside.notices.push(Notice::Ended { job: job.number });
                }
                Err(Refused::Failed(code)) => End::Failed(code),
            },
            // Only a guest with a third answer has Right, and this question has two.
            Some((_, Answered::No | Answered::Right)) => End::Failed(ProblemCode::Refused),
            Some((_, Answered::NotAnswered)) => End::Failed(ProblemCode::NotAnswered),
            Some((_, Answered::Locked)) => End::Failed(ProblemCode::Locked),
            Some((_, Answered::NotDone(code))) => End::Failed(code),
        };
        self.end_job(end);
    }

    fn end_job(&mut self, end: End) {
        let Some(job) = self.job.take() else { return };
        let number = job.number;
        self.inside.notices.push(Notice::Ended { job: number });
        let (link, inside) = (self.link.get_mut(), &mut self.inside);
        let mut over = |end, found: JobFound<'_>| {
            link.end(number, end, &found.by::<Everyone>());
        };
        let found = match job.kind {
            Kind::Install { path, group, may_be_unsigned } if end == End::Done => {
                let trash = inside.trash();
                let installed =
                    inside.files(async |files| apps::install(files, &path, &group, may_be_unsigned, &trash).await);
                inside.room.body.files_changed();
                return match installed {
                    Ok(apps::Installed { id, version, replaced }) => {
                        let found = AppInstallResult { id: &id, version: &version, replaced_version: &replaced };
                        over(end, JobFound::AppInstall(found));
                    }
                    Err(code) => over(End::Failed(code), JobFound::Unknown),
                };
            }
            Kind::Delete { id, for_good, keep_files } if end == End::Done => {
                let trash = inside.trash();
                let gone = inside.files(async |files| apps::delete(files, &id, for_good, keep_files, &trash).await);
                inside.room.body.files_changed();
                return match gone {
                    Ok(trash) => over(end, JobFound::AppDelete(AppDeleteResult { trash })),
                    Err(code) => over(End::Failed(code), JobFound::Unknown),
                };
            }
            Kind::App { refusal, .. } => JobFound::AppStart(AppStartResult { refusal }),
            Kind::LastUpdate => {
                let last = self.last_update.as_ref();
                let last = last.map(|Last { to, from }| UpdateLastResult {
                    result: "done",
                    to,
                    from,
                    by_program: true,
                    ..UpdateLastResult::default()
                });
                return over(end, JobFound::UpdateLast(last.unwrap_or_default()));
            }
            Kind::Update { question, .. } => {
                inside.shell.withdraw(question);
                JobFound::Unknown
            }
            Kind::Script => {
                let is = if end == End::Done { ScriptEnd::Done } else { ScriptEnd::Paused };
                self.script = self.script.take().map(|(path, _)| (path, is));
                JobFound::ScriptRun(ScriptRunResult { end: is, ..ScriptRunResult::default() })
            }
            Kind::ScriptWaits => {
                let about = self.script.as_ref().map_or("", |(path, _)| path);
                return over(end, JobFound::ScriptRun(ScriptRunResult { end: ScriptEnd::Another, line: 0, about }));
            }
            Kind::EndScript => {
                self.script = self.script.take().map(|(path, _)| (path, ScriptEnd::Ended));
                JobFound::ScriptEnd(ScriptRunResult { end: ScriptEnd::Ended, ..ScriptRunResult::default() })
            }
            Kind::Scripts => {
                let paused = self.script.as_ref().filter(|(_, is)| *is == ScriptEnd::Paused);
                let paused = paused.map_or("", |(path, _)| path);
                return over(end, JobFound::ScriptList(ScriptListResult { paused, ..ScriptListResult::default() }));
            }
            Kind::Not(code) => return over(End::Failed(code), JobFound::Unknown),
            Kind::Install { .. } | Kind::Delete { .. } => JobFound::Unknown,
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
        over(end, found);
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

    fn look(&mut self) {
        self.inside.knows(self.link.get_mut());
        // It tells the shell what the person sees, by which it knows what a key is for.
        self.inside.shell.show_on(&mut Frame::new());
        let picture = self.inside.picture();
        if picture != self.picture {
            self.picture = picture;
            self.link.get_mut().drawn();
        }
        if let Some(revision) = self.inside.new_revision() {
            self.link.get_mut().screen_changed(revision);
        }
        if self.link.get_mut().wants_picture() {
            let orientation = match self.picture.turn {
                Turn::Landscape => ScreenOrientation::Horizontal,
                Turn::LeftHanded => ScreenOrientation::HorizontalFlip,
                Turn::Portrait => ScreenOrientation::Vertical,
            };
            let colors = tv_colors(self.inside.shell.app(), &self.inside.shell.settings.look);
            self.link.get_mut().show_picture(&ScreenFrame {
                data: &self.picture.dots,
                orientation,
                bg_color: colors.background,
                fg_color: colors.drawing,
            });
        }
    }
}

/// What a program hears of the apps. None runs here, and `open` is the job of the one that would.
/// It plays all the parts of a device, so it reads the fields of every request. Of one that is broken it says what it does
/// of one that it does not know.
fn all_read(order: Order<'_>) -> Order<'_> {
    fn read(request: Request<'_>) -> Request<'_> {
        request.read_for::<Everyone>().unwrap_or(request)
    }
    match order {
        Order::Do { ticket, who, asked: Asked::Ours(asked), has_more } => {
            Order::Do { ticket, who, asked: Asked::Ours(read(asked)), has_more }
        }
        Order::Start { job, who, asked } => Order::Start { job, who, asked: read(asked) },
        order => order,
    }
}

fn of_apps(inside: &mut Inside<'_, '_>, open: Option<&Job>, asked: &Request<'_>) -> Option<Answer> {
    let reply = match asked {
        Request::AppList(asked) => {
            let apps = match inside.files(async |files| apps::list(files, asked.query).await) {
                Ok(apps) => apps,
                Err(code) => return Some(Answer::Problem(code, KeptDetail::default())),
            };
            let after = asked.after as usize;
            let next = if apps.len() > after + APPS { asked.after + APPS as u32 } else { 0 };
            let page = apps.iter().skip(after).take(APPS).map(|app| {
                let Listed { id, name, version, path, is_game, refusal } = app;
                App { id, name, version, path, kind: if *is_game { AppKind::Game } else { AppKind::Tool }, refusal }
            });
            written(&Reply::AppList(AppListResult { apps: &page.collect::<Vec<_>>(), next }))
        }
        Request::AppStatus => written(&Reply::AppStatus(match open {
            Some(Job { kind: Kind::App { id, name, .. }, began, .. }) => AppStatusResult {
                state: AppStatusResultState::Running,
                id,
                name,
                since_ms: (inside.now() - *began) as u32,
                asks_for: "",
            },
            _ => AppStatusResult::default(),
        })),
        Request::AppExit => written(&Reply::AppExit(AppExitResult { is_ended: false })),
        _ => return None,
    };
    Some(Answer::Reply(reply))
}

/// An old app never says its name.
fn name_of(who: Who) -> String {
    let name = who.program.as_str();
    if name.is_empty() { "A program".into() } else { name.into() }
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
    const PLANNED: [Area; 10] = [
        Area::Power,
        Area::Tags,
        Area::Signals,
        Area::Connection,
        Area::Files,
        Area::Find,
        Area::Login,
        Area::Apps,
        Area::Update,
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
    fn say(&self, link: &mut Link<'static, SESSIONS>, ticket: Ticket, now: u64) -> Result<(), NotSaid> {
        match self {
            Self::Reply(reply) => link.reply_kept(ticket, KeptReply(reply)),
            Self::Status(version, status) => {
                typed::reply(link, ticket, Reply::Status(StatusResult { version, ..*status }).by::<Everyone>())
            }
            Self::Problem(code, detail) => {
                link.reply(ticket, &Reply::Problem(problem(*code).with(detail.get())).by::<Everyone>())
            }
            Self::People(first) => People::new(link, now).list(ticket, *first),
            Self::Old(status) => link.say_status(ticket, *status),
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
