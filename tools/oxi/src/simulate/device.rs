// SPDX-License-Identifier: GPL-3.0-only

//! A Flipper with no hardware: the crates that a real one runs, `crates/link` and `crates/ui`, joined as the firmware
//! will join them. Time and bytes come in as values, and the only one who holds its keys is whoever calls [`Flipper::act`].

use std::collections::VecDeque;

use oxiflipper_area_connection as connection;
use oxiflipper_area_update::INSTALLS;
use oxiflipper_catalog::Work;
use oxiflipper_design::{Key, Text, Turn};
use oxiflipper_link::{
    Area, Areas, Asked, Decision, End, Link, MOST_PAIRINGS, Manners, NotSaid, Order, Pairing, Program, SessionId,
    Ticket,
};
use oxiflipper_ports::Permit;
use oxiflipper_pretend::Heap;

use oxiflipper_protocol::{
    oxi::{
        ActorWay, App, AppDeleteResult, AppExitResult, AppInstallResult, AppKind, AppListResult, AppStartResult,
        AppStatusResult, AppStatusResultState, ConnectionForget, JobFound, Problem, ProblemCode, ProblemRetry, Reply,
        Request, ScreenImageResult, ScreenImageResultTurn, ScriptListResult, ScriptOutputResult, ScriptRunResult,
        ScriptRunResultEnd as ScriptEnd, SignalSendResult, StatusResult, TagReadResult, TagReadTechnology,
        UpdateInstallResult, UpdateLastResult, UpdateProblem,
    },
    pb::{CommandStatus as Status, HeardMainContent as Heard, SaidMainContent as Said},
    storage::{File, FileType, InfoResponse, ListResponse, Md5sumResponse, ReadResponse, StatResponse},
    system::DeviceInfoResponse,
};
use oxiflipper_ui::{Arrival, Condition, Ending, Reply as Answered, Settings, Shell, Told, settings::LockAfter};

use super::{
    apps::{self, Listed},
    card::{Card, Entry},
    people::People,
    update::{self, Last, Refused},
};
use crate::picture::Picture;

type System = oxiflipper_catalog::System<Heap>;

/// Programs that can be connected at once.
pub const SESSIONS: usize = 2;
const MANNERS: Manners = Manners { asks: true, works_locked: false };
/// As upstream cuts a file and a list.
const PART: usize = 512;
const FILES: usize = 8;
/// How often the screens hear of the time, in milliseconds.
const TICK: u64 = 10;
/// How long a key is down when the person holds it, in milliseconds.
const HELD: u64 = 700;
/// What the tag that is not there has, and how long each part of a job takes, in milliseconds.
const PARTS: u32 = 16;
const PART_TAKES: u64 = 100;
/// The most apps in one answer. The definitions say the same.
const APPS: usize = 4;
/// Before that nobody read a question, and the keys do nothing on it. In milliseconds.
const READS: u64 = 1_000;

/// What it says of itself. The first one, by which a program knows it, comes from `crates/link`.
const INFO: [(&str, &str); 5] = [
    ("hardware_model", "Flipper Zero"),
    ("hardware_name", "Simulated"),
    ("firmware_origin_fork", FIRMWARE),
    ("protobuf_version_major", "0"),
    ("protobuf_version_minor", "25"),
];
const FIRMWARE: &str = "Oxiflipper";
const VERSION: &str = env!("CARGO_PKG_VERSION");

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
}

pub struct Flipper {
    link: Link<'static, SESSIONS>,
    shell: Shell<System>,
    card: Card,
    /// The number of it. A program keeps the secret of a pairing by that.
    chip: String,
    is_planned: bool,
    version: String,
    last_update: Option<Last>,
    /// It installs something, and is gone until it starts again.
    restarts: bool,
    question: Option<u32>,
    /// What still has to go out, in its order.
    answers: VecDeque<(Ticket, Answer)>,
    /// The file that a program is sending.
    writing: Option<(Ticket, String, Vec<u8>)>,
    job: Option<Job>,
    /// A program closes the app that is open.
    closes: bool,
    asks: Option<Asks>,
    /// The script that ran last, and how it ended. Only one that is paused is still there.
    script: Option<(String, ScriptEnd)>,
    held: Option<(Key, u64)>,
    picture: Picture,
    revision: u32,
    acting: String,
    notices: Vec<Notice>,
    now: u64,
}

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

/// What an answer carries. The last four are in our words, which have no status and no parts.
struct Answer {
    status: Status,
    content: Content,
    has_more: bool,
}

enum Content {
    Nothing,
    Info(&'static str, String),
    Files(Vec<Entry>),
    Found(Entry),
    Part {
        data: Vec<u8>,
        size: u32,
    },
    Md5(String),
    Space {
        total: u64,
        free: u64,
    },
    Status {
        has_card: bool,
        version: String,
    },
    Apps {
        apps: Vec<Listed>,
        next: u32,
    },
    /// Its id, its name and since when.
    Open(Option<(String, String, u32)>),
    Closed,
    Script(Option<(String, ScriptEnd)>),
    Image {
        revision: u32,
        picture: Picture,
    },
    /// From this one on.
    People(u32),
    Unsupported,
}

/// Its memory stays behind when the device restarts. This is a program that runs for a while on a computer.
fn link(is_planned: bool, pairings: [Option<Pairing>; MOST_PAIRINGS]) -> Link<'static, SESSIONS> {
    Link::new(Box::leak(Box::default()), areas(is_planned), pairings, number())
}

impl Flipper {
    /// Two that run at once need two chips. With `is_planned` it also pretends to do what no firmware does yet.
    pub fn new(chip: String, is_planned: bool) -> Self {
        Self {
            link: link(is_planned, [None; MOST_PAIRINGS]),
            shell: shell(),
            card: Card::new(),
            chip,
            is_planned,
            version: VERSION.into(),
            last_update: None,
            restarts: false,
            question: None,
            answers: VecDeque::new(),
            writing: None,
            job: None,
            closes: false,
            asks: None,
            script: None,
            held: None,
            picture: Picture::default(),
            revision: 0,
            acting: String::new(),
            notices: Vec::new(),
            now: 0,
        }
    }

    pub fn connect(&mut self) -> Option<SessionId> {
        self.link.open(ActorWay::Simulator, MANNERS)
    }

    pub fn disconnect(&mut self, session: SessionId) {
        self.link.close(session);
    }

    /// Takes bytes that came, and says how many. The rest comes again after [`Flipper::go_on`].
    pub fn feed(&mut self, session: SessionId, bytes: &[u8]) -> usize {
        self.link.feed(session, bytes)
    }

    pub fn take(&mut self, session: SessionId, room: &mut [u8]) -> usize {
        self.link.take(session, room)
    }

    pub fn notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    pub const fn picture(&self) -> &Picture {
        &self.picture
    }

    /// What the person does with the device in their hand.
    pub fn act(&mut self, act: Act) {
        let now = self.now as u32;
        match act {
            Act::Yes | Act::No => {
                if let Some(Job { kind: Kind::Update { answer, .. }, .. }) = &mut self.job {
                    *answer = Some(act == Act::Yes);
                    return;
                }
                let Some(question) = self.question.take() else { return };
                let decision = if act == Act::Yes { Decision::Yes(token()) } else { Decision::No };
                self.link.decide(question, decision);
            }
            // One press of Back does one thing: it stops a program, or it is a key of the screen. For what a program asks
            // it is a no.
            Act::Press(Key::Back) if self.asks.is_none() && self.stops() => {}
            Act::Press(key) => tap(&mut self.shell, key, now),
            Act::Hold(key) => {
                self.shell.down(key, now);
                self.held = Some((key, self.now + HELD));
            }
            Act::Forget => {
                let programs: Vec<Program> =
                    self.link.pairings().iter().flatten().map(|pairing| pairing.program).collect();
                programs.iter().for_each(|program| self.link.forget(program));
            }
            Act::Lock => self.shell.lock(),
            Act::TakeCard | Act::PutCard => {
                self.card.is_there = act == Act::PutCard;
                self.link.card_changed(self.card.is_there);
            }
            Act::FillCard => self.card.fill(),
            Act::Unplug => self.link.ask_again(ActorWay::Simulator),
            Act::Restart => {
                let pairings: [Option<Pairing>; MOST_PAIRINGS] = *self.link.pairings();
                let card = std::mem::replace(&mut self.card, Card::new());
                let chip = std::mem::take(&mut self.chip);
                let notices = self.notices();
                let link = link(self.is_planned, pairings);
                let (version, last_update) = (std::mem::take(&mut self.version), self.last_update.take());
                let new = Self::new(chip, self.is_planned);
                *self = Self { link, card, version, last_update, notices, now: self.now, ..new };
            }
        }
    }

    fn stops(&mut self) -> bool {
        let acting = self.link.acting();
        let has_stopped = self.link.stop(self.now);
        if let Some(who) = acting.filter(|_| has_stopped) {
            self.notices.push(Notice::Stopped(who.program.as_str().into()));
        }
        has_stopped
    }

    /// Whether it installs something now, and has to start again. It says so once.
    pub fn restarts(&mut self) -> bool {
        std::mem::take(&mut self.restarts)
    }

    /// Does all that there is to do by now. `now` is in milliseconds, and only goes up. Gives the sessions that are over.
    pub fn go_on(&mut self, now: u64) -> Vec<SessionId> {
        while self.now < now {
            self.now = now.min(self.now + TICK);
            self.shell.tick(self.now as u32);
            if let Some((key, _)) = self.held.take_if(|(_, until)| *until <= self.now) {
                self.shell.up(key, self.now as u32);
            }
        }
        self.keep_lock();
        self.work();
        self.hear();
        let over = self.obey();
        self.answer();
        self.look();
        let acting = self.link.acting().map_or(String::new(), |who| who.program.as_str().into());
        if acting != self.acting {
            self.acting = acting;
            self.notices.push(Notice::Acts(self.acting.clone()));
        }
        over
    }

    /// What it keeps is gone with the program, and it has no way to erase anything.
    fn keep_lock(&mut self) {
        if let Some(record) = self.shell.lock_to_keep() {
            self.shell.lock_is_kept(&record, true);
        }
        if self.shell.is_erasing() {
            self.shell.erase_is_over(None);
        }
        if let Some(is_locked) = self.shell.lock_news() {
            self.link.set_locked(is_locked);
        }
    }

    fn obey(&mut self) -> Vec<SessionId> {
        let mut over = Vec::new();
        loop {
            let Self { link, card, chip, shell, script, job: running, .. } = self;
            let Some(order) = link.next(self.now) else { return over };
            match order {
                Order::Do { ticket, asked: Asked::Old(asked), has_more, .. } => {
                    if let Heard::StorageWriteRequest(part) = asked {
                        let (path, data) = (part.path.to_owned(), part.file.unwrap_or_default().data.to_owned());
                        self.write(ticket, path, &data, has_more);
                    } else {
                        let answers = answers(card, chip, &self.version, &asked);
                        self.answers.extend(answers.into_iter().map(|answer| (ticket, answer)));
                    }
                }
                Order::Do { ticket, asked: Asked::Ours(asked), .. } => {
                    let content = match asked {
                        Request::Status => Content::Status { has_card: card.is_there, version: self.version.clone() },
                        Request::AppList(asked) => {
                            let after = asked.after as usize;
                            let mut apps = apps::list(card, asked.query);
                            let next = if apps.len() > after + APPS { asked.after + APPS as u32 } else { 0 };
                            Content::Apps { apps: apps.drain(..).skip(after).take(APPS).collect(), next }
                        }
                        Request::AppStatus => Content::Open(match running {
                            Some(Job { kind: Kind::App { id, name, .. }, began, .. }) => {
                                Some((id.clone(), name.clone(), (self.now - *began) as u32))
                            }
                            _ => None,
                        }),
                        Request::AppExit => {
                            if matches!(running, Some(Job { kind: Kind::App { .. }, .. })) {
                                self.closes = true;
                            }
                            Content::Closed
                        }
                        Request::ScriptOutput => Content::Script(script.clone()),
                        Request::ScreenImage => {
                            Content::Image { revision: self.revision, picture: self.picture.clone() }
                        }
                        Request::ConnectionList(asked) => Content::People(asked.first),
                        // The shell can do these, and nothing here asks it to yet.
                        _ => Content::Unsupported,
                    };
                    self.answers.push_back((ticket, Answer::with(content)));
                }
                Order::Start { job, who, asked: Request::ConnectionForget(ConnectionForget { thing, name, all }) } => {
                    let (who, name) = (who.program, name.to_owned());
                    self.ask(job, who.as_str(), Asks { job, guest: 0, thing, name, all });
                }
                Order::Start { job, asked, who } => {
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
                            let mut apps = apps::list(card, "").into_iter();
                            let is_it = |app: &Listed| [&app.id, &app.name].contains(&&asked.name.to_owned());
                            let kind = match apps.find(is_it) {
                                Some(_) if !asked.may_be_unsigned => Kind::Not(ProblemCode::Unsupported),
                                Some(Listed { id, name, refusal, .. }) => Kind::App { id, name, refusal },
                                None => Kind::Not(ProblemCode::NotFound),
                            };
                            (kind, 0)
                        }
                        Request::UpdateInstall(asked) => {
                            let program = who.program.as_str();
                            let question = update::name(card, asked.path).and_then(|name| {
                                let arrival = Arrival::new(&INSTALLS).from(program).and_then(|it| it.about(&name));
                                Ok((name, shell.come(arrival.ok_or(ProblemCode::Invalid)?)?))
                            });
                            let kind = match question {
                                Ok((name, question)) => {
                                    let (program, path) = (program.into(), asked.path.into());
                                    self.notices.push(Notice::AsksToInstall { program, name: name.clone() });
                                    Kind::Update { path, name, question, answer: None, presses_at: self.now + READS }
                                }
                                Err(code) => Kind::Not(code),
                            };
                            (kind, 0)
                        }
                        Request::UpdateLast => (Kind::LastUpdate, 0),
                        Request::ScriptRun(asked) => match script {
                            Some((_, ScriptEnd::Paused)) => (Kind::ScriptWaits, 0),
                            _ if card.read(asked.path).is_err() => (Kind::Not(ProblemCode::NotFound), 0),
                            _ => {
                                *script = Some((asked.path.into(), ScriptEnd::Runs));
                                (Kind::Script, PARTS)
                            }
                        },
                        Request::ScriptEnd => (Kind::EndScript, 0),
                        Request::ScriptList(_) => (Kind::Scripts, 0),
                        Request::TagRead(_) => (Kind::Tag, PARTS),
                        _ => (Kind::Not(ProblemCode::Unsupported), 0),
                    };
                    let operation = asked.operation().map_or("", |operation| operation.name());
                    self.notices.push(Notice::Started { job, operation });
                    self.job = Some(Job { number: job, kind, began: self.now, told: 0, parts });
                }
                Order::Stop { .. } => {
                    self.end_job(End::Stopped);
                    if let Some(asks) = self.asks.take() {
                        self.shell.withdraw(asks.guest);
                        self.has_asked(asks.job, End::Stopped);
                    }
                }
                Order::Abandon(ticket) => {
                    self.answers.retain(|(of, _)| *of != ticket);
                    self.writing.take_if(|(of, ..)| *of == ticket);
                }
                Order::Ask(question) => {
                    self.question = Some(question.number);
                    let program = question.who.program.as_str().into();
                    self.notices.push(Notice::Asks { program, code: question.code });
                }
                Order::AskNoMore => {
                    self.question = None;
                    self.notices.push(Notice::AsksNoMore);
                }
                Order::Close(session) => over.push(session),
                // They belong to areas that this device does not have.
                Order::Release(_) | Order::LeaveApp | Order::Draw(_) | Order::EndDisplay => {}
            }
        }
    }

    fn ask(&mut self, job: u32, who: &str, asks: Asks) {
        let operation = Request::ConnectionForget(asks.request()).operation().map_or("", |operation| operation.name());
        self.notices.push(Notice::Started { job, operation });
        let arrival = connection::question(&asks.request(), who, &People::new(&mut self.link, self.now));
        match arrival.and_then(|arrival| self.shell.come(arrival)) {
            Ok(guest) => self.asks = Some(Asks { guest, ..asks }),
            Err(code) => self.has_asked(job, End::Failed(code)),
        }
    }

    /// What the person said to a program that waits, and does it when that is a yes.
    fn hear(&mut self) {
        let Some(asks) = self.asks.take() else { return };
        let end = match self.shell.reply(|guest| guest == asks.guest) {
            None => return self.asks = Some(asks),
            Some((_, Answered::Yes(yes))) => {
                match self.shell.ask(asks.job, &Request::ConnectionForget(asks.request()), Some(yes)) {
                    Ok(order) => {
                        let order = self.shell.whole(order).expect("the memory of a computer has all of its screens");
                        let permit = order.permit.as_ref().map(|permit| permit as &dyn Permit);
                        let Work::Connection(work) = &order.work else { unreachable!("it asked for that") };
                        let ending = People::new(&mut self.link, self.now).work(work, permit);
                        self.shell.tell(order.number, Told::Over(ending));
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
        self.notices.push(Notice::Ended { job });
    }

    fn write(&mut self, ticket: Ticket, path: String, data: &[u8], has_more: bool) {
        let mut file = match self.writing.take() {
            Some(open) if open.0 == ticket => open,
            _ => match self.card.check_new(&path) {
                Ok(()) => (ticket, path, Vec::new()),
                Err(status) => return self.answers.push_back((ticket, Answer::of(status))),
            },
        };
        file.2.extend(data);
        if has_more && self.card.has_room_for(&file.2) {
            self.writing = Some(file);
            return self.link.go_on(ticket);
        }
        let status = self.card.write(&file.1, file.2).err().unwrap_or(Status::Ok);
        self.answers.push_back((ticket, Answer::of(status)));
    }

    fn answer(&mut self) {
        while let Some((ticket, answer)) = self.answers.front() {
            if answer.say(&mut self.link, *ticket, self.now) == Err(NotSaid::Full) {
                return;
            }
            self.answers.pop_front();
        }
    }

    /// Goes on with a job that is only made up.
    fn work(&mut self) {
        let Some(job) = &mut self.job else { return };
        match &job.kind {
            Kind::App { refusal: "", .. } if std::mem::take(&mut self.closes) => return self.end_job(End::Done),
            Kind::App { refusal: "", .. } => return,
            Kind::Update { .. } => return self.ask_to_install(),
            _ => {}
        }
        let done = u32::try_from((self.now - job.began) / PART_TAKES).unwrap_or(u32::MAX).min(job.parts);
        if done > job.told {
            job.told = done;
            self.link.progress(job.number, done, job.parts);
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
        let now = self.now as u32;
        if let Some(is_yes) = *answer
            && self.now >= *presses_at
        {
            // One key at a time, as the shell takes no yes from who taps in a hurry.
            *presses_at = self.now + READS;
            let frame = self.shell.draw();
            let key = match is_yes {
                false => Some(Key::Back),
                true if !frame.commits(Key::Ok) => Some(Key::Down),
                // A long name goes by first, and until then OK does nothing.
                true => frame.meaning(Key::Ok).map(|_| Key::Ok),
            };
            if let Some(key) = key {
                tap(&mut self.shell, key, now);
            }
        }
        let end = match self.shell.reply(|number| number == *question) {
            None => return,
            Some((_, Answered::Yes(_))) => match update::install(&self.card, path) {
                Ok(version) => {
                    let from = std::mem::replace(&mut self.version, version);
                    self.last_update = Some(Last { to: name.clone(), from });
                    // Its job is gone with it.
                    self.restarts = true;
                    return;
                }
                Err(Refused::Problem(problem)) => {
                    let file = problem.part.map_or("", |part| part.name());
                    let (step, reason) = (problem.step.name(), problem.reason.name());
                    let problem = Some(UpdateProblem { step, reason, file, code: "" });
                    let Some(job) = self.job.take() else { return };
                    let found =
                        JobFound::UpdateInstall(UpdateInstallResult { problem, ..UpdateInstallResult::default() });
                    self.link.end(job.number, End::Done, found);
                    return self.notices.push(Notice::Ended { job: job.number });
                }
                Err(Refused::OtherFirmware) => End::Failed(ProblemCode::Unsupported),
            },
            Some((_, Answered::No)) => End::Failed(ProblemCode::Refused),
            Some((_, Answered::NotAnswered)) => End::Failed(ProblemCode::NotAnswered),
            Some((_, Answered::Locked)) => End::Failed(ProblemCode::Locked),
            Some((_, Answered::NotDone(code))) => End::Failed(code),
        };
        self.end_job(end);
    }

    fn end_job(&mut self, end: End) {
        let Some(job) = self.job.take() else { return };
        let number = job.number;
        self.notices.push(Notice::Ended { job: number });
        let link = &mut self.link;
        let mut over = |end, found: JobFound<'_>| {
            link.end(number, end, found);
        };
        let found = match job.kind {
            Kind::Install { path, group, may_be_unsigned } if end == End::Done => {
                return match apps::install(&mut self.card, &path, &group, may_be_unsigned) {
                    Ok(apps::Installed { id, version, replaced }) => {
                        let found = AppInstallResult { id: &id, version: &version, replaced_version: &replaced };
                        over(end, JobFound::AppInstall(found));
                    }
                    Err(code) => over(End::Failed(code), JobFound::Unknown),
                };
            }
            Kind::Delete { id, for_good, keep_files } if end == End::Done => {
                return match apps::delete(&mut self.card, &id, for_good, keep_files) {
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
                self.shell.withdraw(question);
                JobFound::Unknown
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
            Kind::Signal => JobFound::SignalSend(SignalSendResult { sent: job.told }),
        };
        over(end, found);
    }

    fn look(&mut self) {
        let turn = self.shell.settings.turn;
        // This also tells the shell what the person sees, by which it knows what a key is for.
        let Some(frame) = self.shell.picture() else { return };
        let picture = Picture { dots: frame.strips().flatten().copied().collect(), turn };
        if picture != self.picture {
            self.picture = picture;
            self.revision += 1;
            self.link.screen_changed(self.revision);
        }
    }
}

fn areas(is_planned: bool) -> Areas {
    let areas = Areas::NONE.with(Area::Device).with(Area::Storage).with(Area::Screen);
    if is_planned {
        [Area::Tags, Area::Signals, Area::Connection, Area::Apps, Area::Update].into_iter().fold(areas, Areas::with)
    } else {
        areas
    }
}

fn tap(shell: &mut Shell<System>, key: Key, now: u32) {
    shell.down(key, now);
    shell.up(key, now);
}

fn shell() -> Shell<System> {
    let mut settings = Settings { sound: Some(false), ..Settings::default() };
    settings.lock.after = LockAfter::Never;
    let mut shell = Shell::new(System::default(), settings);
    shell.condition = Some(Condition { time: Text::of("12:00"), battery: Some(87), ..Condition::default() });
    shell
}

fn answers(card: &mut Card, chip: &str, version: &str, asked: &Heard<'_>) -> Vec<Answer> {
    let done = |done: Result<(), Status>| vec![Answer::of(done.err().unwrap_or(Status::Ok))];
    let one = |content: Result<Content, Status>| vec![content.map_or_else(Answer::of, Answer::with)];
    match asked {
        Heard::SystemDeviceInfoRequest => {
            let info = [("hardware_uid", chip), ("firmware_version", version)].into_iter().chain(INFO);
            in_parts(info.map(|(key, value)| Content::Info(key, value.into())).collect())
        }
        Heard::StorageInfoRequest(_) => one(card.space().map(|(total, free)| Content::Space { total, free })),
        Heard::StorageStatRequest(asked) => one(card.stat(asked.path).map(Content::Found)),
        Heard::StorageMd5sumRequest(asked) => one(card.md5(asked.path).map(Content::Md5)),
        Heard::StorageMkdirRequest(asked) => done(card.create_folder(asked.path)),
        Heard::StorageDeleteRequest(asked) => done(card.delete(asked.path, asked.recursive)),
        Heard::StorageRenameRequest(asked) => done(card.rename(asked.old_path, asked.new_path)),
        Heard::StorageListRequest(asked) => match card.list(asked.path) {
            Err(status) => vec![Answer::of(status)],
            Ok(mut files) => {
                let mut parts = Vec::new();
                while files.len() > FILES {
                    let rest = files.split_off(FILES);
                    parts.push(Content::Files(std::mem::replace(&mut files, rest)));
                }
                parts.push(Content::Files(files));
                in_parts(parts)
            }
        },
        Heard::StorageReadRequest(asked) => match card.read(asked.path) {
            Err(status) => vec![Answer::of(status)],
            Ok([]) => vec![Answer::with(Content::Part { data: Vec::new(), size: 0 })],
            Ok(content) => {
                let parts = content.chunks(PART);
                in_parts(parts.map(|data| Content::Part { data: data.into(), size: data.len() as u32 }).collect())
            }
        },
        _ => vec![Answer::of(Status::ErrorNotImplemented)],
    }
}

fn in_parts(parts: Vec<Content>) -> Vec<Answer> {
    let last = parts.len() - 1;
    let answer = |(index, content)| Answer { has_more: index < last, ..Answer::with(content) };
    parts.into_iter().enumerate().map(answer).collect()
}

impl Asks {
    fn request(&self) -> ConnectionForget<'_> {
        ConnectionForget { thing: self.thing, name: &self.name, all: self.all }
    }
}

impl Answer {
    const fn of(status: Status) -> Self {
        Self { status, content: Content::Nothing, has_more: false }
    }

    const fn with(content: Content) -> Self {
        Self { status: Status::Ok, content, has_more: false }
    }

    fn say(&self, link: &mut Link<'static, SESSIONS>, ticket: Ticket, now: u64) -> Result<(), NotSaid> {
        let mut files = Vec::new();
        let content = match &self.content {
            Content::Nothing => Said::Empty,
            Content::Info(key, value) => Said::SystemDeviceInfoResponse(DeviceInfoResponse { key, value }),
            Content::Files(entries) => {
                files.extend(entries.iter().map(|entry| File { name: &entry.name, ..file(entry) }));
                Said::StorageListResponse(ListResponse { file: &files })
            }
            // As upstream, without the name.
            Content::Found(entry) => Said::StorageStatResponse(StatResponse { file: Some(file(entry)) }),
            Content::Part { data, size } => {
                Said::StorageReadResponse(ReadResponse { file: Some(File { data, size: *size, ..File::default() }) })
            }
            Content::Md5(md5sum) => Said::StorageMd5sumResponse(Md5sumResponse { md5sum }),
            Content::Space { total, free } => {
                Said::StorageInfoResponse(InfoResponse { total_space: *total, free_space: *free })
            }
            Content::Status { has_card, version } => {
                let status = StatusResult {
                    firmware: FIRMWARE,
                    version,
                    is_simulated: true,
                    battery_percent: 87,
                    has_card: *has_card,
                    ..StatusResult::default()
                };
                return link.reply(ticket, Reply::Status(status));
            }
            Content::Apps { apps, next } => {
                fn app(app: &Listed) -> App<'_> {
                    let Listed { id, name, version, path, is_game, refusal } = app;
                    let kind = if *is_game { AppKind::Game } else { AppKind::Tool };
                    App { id, name, version, path, kind, refusal }
                }
                let apps: Vec<_> = apps.iter().map(app).collect();
                return link.reply(ticket, Reply::AppList(AppListResult { apps: &apps, next: *next }));
            }
            Content::Open(open) => {
                let status = open.as_ref().map(|(id, name, since_ms)| {
                    let state = AppStatusResultState::Running;
                    AppStatusResult { state, id, name, since_ms: *since_ms, asks_for: "" }
                });
                return link.reply(ticket, Reply::AppStatus(status.unwrap_or_default()));
            }
            Content::Script(script) => {
                let output = script.as_ref().map(|(path, end)| {
                    let printed = "Nothing runs in a simulated Flipper.\n";
                    ScriptOutputResult { path, end: *end, printed, ..ScriptOutputResult::default() }
                });
                return link.reply(ticket, Reply::ScriptOutput(output.unwrap_or_default()));
            }
            Content::Closed => return link.reply(ticket, Reply::AppExit(AppExitResult { is_ended: false })),
            Content::Image { revision, picture } => {
                let turn = match picture.turn {
                    Turn::Landscape => ScreenImageResultTurn::Landscape,
                    Turn::LeftHanded => ScreenImageResultTurn::LandscapeFlipped,
                    Turn::Portrait => ScreenImageResultTurn::Portrait,
                };
                let image = ScreenImageResult { revision: *revision, turn, picture: &picture.dots };
                return link.reply(ticket, Reply::ScreenImage(image));
            }
            Content::People(first) => return People::new(link, now).list(ticket, *first),
            Content::Unsupported => {
                let (code, retry) = (ProblemCode::Unsupported, ProblemRetry::Never);
                return link.reply(ticket, Reply::Problem(Problem { code, retry, ..Problem::default() }));
            }
        };
        link.say(ticket, self.status, content, self.has_more)
    }
}

fn file(entry: &Entry) -> File<'static> {
    let r#type = if entry.size.is_none() { FileType::Dir } else { FileType::File };
    File { r#type, size: entry.size.unwrap_or(0), ..File::default() }
}

fn token() -> [u8; 16] {
    let mut token = [0; 16];
    getrandom::fill(&mut token).expect("the computer has a source of chance");
    token
}

fn number() -> u32 {
    getrandom::u32().expect("the computer has a source of chance")
}
