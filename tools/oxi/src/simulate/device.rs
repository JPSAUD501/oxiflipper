// SPDX-License-Identifier: GPL-3.0-only

//! A Flipper with no hardware: the crates that a real one runs, `crates/link` and `crates/ui`, joined as the firmware
//! will join them. Time and bytes come in as values, and the only one who holds its keys is whoever calls [`Flipper::act`].

use std::{
    collections::VecDeque,
    ops::ControlFlow,
    task::{Context, Poll},
};

use oxiflipper_area_connection as connection;
use oxiflipper_area_home as home;
use oxiflipper_area_settings as settings;
use oxiflipper_catalog::{Found, Work, tv_colors};
use oxiflipper_design::{Key, Text, Turn};
use oxiflipper_link::{
    Area, Areas, Asked, Decision, End, Link, MOST_PAIRINGS, Manners, NotSaid, Order, Pairing, Program, SessionId,
    Ticket, Who, problem,
};
use oxiflipper_ports::{
    Permit,
    mods::{self, Mods, Shelf},
};
use oxiflipper_pretend::Heap;
use oxiflipper_protocol::{
    Kept, LARGEST, Write as _, Writer,
    gui::{ScreenFrame, ScreenOrientation},
    oxi::{
        ActorWay, ConnectionForget, EventHomeChangedList, JobFound, ProblemCode, Reply, Request, ScreenImageResult,
        ScreenImageResultTurn, SignalSendResult, StatusResult, TagReadResult, TagReadTechnology,
    },
    pb::{CommandStatus as Status, HeardMainContent as Heard, SaidMainContent as Said},
    storage::{File, FileType, InfoResponse, ListResponse, Md5sumResponse, ReadResponse, StatResponse},
    system::DeviceInfoResponse,
};
use oxiflipper_shortcuts::{List, bring, each, edit, keep_arrows, keep_dolphin};
use oxiflipper_storage::Stamp;
use oxiflipper_trash::room;
use oxiflipper_ui::{
    Condition, Ending, Favorites, Has, Order as Ordered, Programs, Reply as Answered, SdCard, Settings, Shell, Told,
    settings::LockAfter,
};

use super::{
    card::{Card, Entry},
    people::People,
};
use crate::picture::Picture;

type System = oxiflipper_catalog::System<Heap>;

/// Whoever would have the mods. None runs here.
struct NoMods;

impl Shelf for NoMods {
    fn poll_ask(&self, _: &mut Context<'_>, _: &mut mods::Ask<'_>) -> Poll<Result<mods::Answer, mods::Trouble>> {
        Poll::Ready(Err(mods::Trouble::NotFound))
    }

    fn give_up(&self) {}
}

/// Programs that can be connected at once.
pub const SESSIONS: usize = 2;
const WAY: ActorWay = ActorWay::Simulator;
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

/// What it says of itself. The first one, by which a program knows it, comes from `crates/link`.
const INFO: [(&str, &str); 6] = [
    ("hardware_model", "Flipper Zero"),
    ("hardware_name", "Simulated"),
    ("firmware_origin_fork", FIRMWARE),
    ("firmware_version", VERSION),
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
    TurnedOff,
}

pub struct Flipper {
    link: Link<'static, SESSIONS>,
    shell: Shell<System>,
    ringer: settings::Ringer,
    rings: Option<(u8, u8)>,
    /// What the programs that follow know of the settings.
    settings: settings::News,
    card: Card,
    /// What the programs that follow know of the lists, the dolphin and the notices.
    news: home::News,
    /// The last thing that was read for a screen.
    read: u32,
    /// The number of it. A program keeps the secret of a pairing by that.
    chip: String,
    is_planned: bool,
    question: Option<u32>,
    /// What still has to go out, in its order.
    answers: VecDeque<(Ticket, Answer)>,
    /// The file that a program is sending.
    writing: Option<(Ticket, String, Vec<u8>)>,
    jobs: Vec<Job>,
    asks: Option<Asks>,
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
    },
    Image {
        revision: u32,
        picture: Picture,
    },
    /// From this one on.
    People(u32),
    /// A reply as its bytes.
    Kept(Vec<u8>),
    Problem(ProblemCode),
}

/// Its memory stays behind when the device restarts. This is a program that runs for a while on a computer.
fn link(is_planned: bool, pairings: [Option<Pairing>; MOST_PAIRINGS]) -> Link<'static, SESSIONS> {
    Link::new(Box::leak(Box::default()), areas(is_planned), pairings, number())
}

impl Flipper {
    /// Two that run at once need two chips. With `is_planned` it also pretends to do what no firmware does yet.
    pub fn new(chip: String, is_planned: bool) -> Self {
        let shell = shell(settings_of_new());
        let mut flipper = Self {
            link: link(is_planned, [None; MOST_PAIRINGS]),
            ringer: settings::Ringer::new(&home::ALARM),
            rings: None,
            settings: settings::News::new(&shell),
            news: home::News::new(&shell),
            shell,
            card: Card::new(),
            read: 0,
            chip,
            is_planned,
            question: None,
            answers: VecDeque::new(),
            writing: None,
            jobs: Vec::new(),
            asks: None,
            held: None,
            picture: Picture::default(),
            revision: 0,
            acting: String::new(),
            notices: Vec::new(),
            now: 0,
        };
        flipper.knows_card();
        flipper.news = home::News::new(&flipper.shell);
        flipper
    }

    /// Brings what the card has of the person, or forgets it when the card is out.
    fn knows_card(&mut self) {
        let Self { shell, card, .. } = self;
        if !card.is_there() {
            shell.sd_card(SdCard::Missing);
            shell.favorites.forget();
            return shell.home.menu.forget();
        }
        shell.sd_card(SdCard::Ready { serial: 1, has_trash: true });
        for list in [List::Favorites, List::Menu] {
            fill(shell, card, list);
        }
        if let Ok(brought) = card.run(async |files| bring(files).await) {
            shell.home.arrows = brought.arrows;
            shell.home.dolphin = brought.dolphin.unwrap_or(shell.home.dolphin);
        }
    }

    /// Writes what changed at home, reads what its screens want, and tells who follows it.
    fn serve_home(&mut self) {
        let Self { link, shell, card, news, read, .. } = self;
        for list in [List::Favorites, List::Menu] {
            while let Some(change) = kept(shell, list).next().cloned() {
                if card.run(async |files| edit(files, list, &change).await).is_ok() {
                    kept(shell, list).is_done();
                    if !matches!(change, oxiflipper_ui::Edit::Moved { .. }) {
                        continue;
                    }
                }
                // The file is what counts.
                fill(shell, card, list);
            }
        }
        if shell.home.arrows.take_new() {
            let _ = card.run(async |files| keep_arrows(files, &shell.home.arrows).await);
        }
        if shell.home.dolphin.take_new() {
            let _ = card.run(async |files| keep_dolphin(files, &shell.home.dolphin.write()).await);
        }
        let begin = |work: &oxiflipper_ui::Ticket| {
            let is_ours = work.part.area == 0;
            *read += u32::from(is_ours);
            is_ours.then_some(*read)
        };
        let order = shell.order(begin);
        if let Some(Ordered { number, work: Work::Home(work), .. }) = order.and_then(|order| shell.whole(order)) {
            let mut all = Vec::new();
            let tell = &mut |found| all.push(found);
            let done = card.run(async |files| {
                let mods = &mut Mods::new(&NoMods);
                home::run(files, mods, &work, &System::has_screen, tell).await
            });
            for found in all {
                shell.tell(number, Told::Found(Found::Home(found)));
            }
            shell.tell(number, Told::Over(done.map_or_else(Ending::Failed, |()| Ending::Done)));
        }
        news.look(shell, &mut |changed| match changed {
            home::Changed::List(List::Favorites, revision) => {
                link.home_changed(EventHomeChangedList::Favorites, revision);
            }
            home::Changed::List(List::Menu, revision) => link.home_changed(EventHomeChangedList::Menu, revision),
            home::Changed::Arrows(revision) => link.home_changed(EventHomeChangedList::Arrows, revision),
            home::Changed::Dolphin { level, is_ready } => link.dolphin_changed(level, is_ready),
            home::Changed::Notice { name, is_there } => link.notice_changed(name, is_there),
        });
        self.keep_lock();
    }

    pub fn connect(&mut self) -> Option<SessionId> {
        if self.is_off() {
            None
        } else {
            self.link.open(WAY, Manners { asks: true, works_locked: self.shell.settings.lock.lets(WAY) })
        }
    }

    /// Any key turns it on again.
    pub fn is_off(&self) -> bool {
        self.shell.is_off()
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
            Act::Press(_) | Act::Hold(_) if self.is_off() => self.act(Act::Restart),
            Act::Restart => self.restart(),
            _ if self.is_off() => {}
            Act::Yes | Act::No => {
                let Some(question) = self.question.take() else { return };
                let decision = if act == Act::Yes { Decision::Yes(token()) } else { Decision::No };
                self.link.decide(question, decision);
            }
            // One press of Back does one thing: it stops a program, or it is a key of the screen. For what a program asks
            // it is a no.
            Act::Press(Key::Back) if self.asks.is_none() && self.stops() => {}
            Act::Press(key) => {
                self.shell.down(key, now);
                self.shell.up(key, now);
            }
            Act::Hold(key) => {
                // A display that a program has is taken as the key goes down, and the rest is as for any held key.
                if key == Key::Back && self.link.acting().is_some() {
                    self.stops();
                }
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
                self.card.put_in(act == Act::PutCard);
                self.knows_card();
                self.link.card_changed(self.card.is_there());
            }
            Act::FillCard => self.card.fill(),
            Act::Unplug => self.link.ask_again(WAY),
        }
    }

    fn restart(&mut self) {
        let pairings: [Option<Pairing>; MOST_PAIRINGS] = *self.link.pairings();
        let card = std::mem::replace(&mut self.card, Card::new());
        let chip = std::mem::take(&mut self.chip);
        let notices = self.notices();
        let link = link(self.is_planned, pairings);
        let shell = shell(std::mem::replace(&mut self.shell.settings, settings_of_new()));
        let settings = settings::News::new(&shell);
        *self = Self { link, card, notices, shell, settings, now: self.now, ..Self::new(chip, self.is_planned) };
        self.knows_card();
        self.news = home::News::new(&self.shell);
    }

    fn stops(&mut self) -> bool {
        // An alarm, or the lock, is over the display that a program has, and Back is for that.
        if self.shell.is_over_lent() {
            return false;
        }
        let acting = self.link.acting();
        let has_stopped = self.link.stop(self.now);
        if let Some(who) = acting.filter(|_| has_stopped) {
            self.notices.push(Notice::Stopped(name_of(who)));
        }
        has_stopped
    }

    /// Does all that there is to do by now. `now` is in milliseconds, and only goes up. Gives the sessions that are over.
    pub fn go_on(&mut self, now: u64) -> Vec<SessionId> {
        let was_off = self.is_off();
        while self.now < now {
            self.now = now.min(self.now + TICK);
            self.shell.tick(self.now as u32);
            if self.is_off() {
                continue;
            }
            self.shell.condition = Some(condition(self.now));
            self.ringer.tick(&mut self.shell, date(self.now));
            if let Some((key, _)) = self.held.take_if(|(_, until)| *until <= self.now) {
                self.shell.up(key, self.now as u32);
            }
        }
        if self.is_off() {
            if !was_off {
                self.notices.push(Notice::TurnedOff);
            }
            return Vec::new();
        }
        self.serve_home();
        self.follow_settings();
        self.link.lets_work_locked(WAY, self.shell.settings.lock.lets(WAY));
        self.work();
        self.hear();
        let over = self.obey();
        self.answer();
        let Self { shell, link, .. } = self;
        shell.give_keys(|key, r#type| link.key(key, r#type) != Err(NotSaid::Full));
        self.look();
        let acting = self.link.acting().map_or(String::new(), name_of);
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

    /// Says what changed to the programs that follow it.
    fn follow_settings(&mut self) {
        let Self { link, shell, ringer, settings: news, .. } = self;
        let mut are_alarms_others = self.rings != ringer.rings();
        if let Some(kept) = shell.has_settings_to_keep() {
            news.look(shell, &mut |changed| match changed {
                settings::Changed::Setting { key, value } => link.setting_changed(key, value),
                settings::Changed::Alarms => are_alarms_others = true,
            });
            shell.settings_are_kept(kept);
        }
        if are_alarms_others {
            link.alarms_changed(ringer.rings());
        }
        if self.rings != ringer.rings() {
            self.rings = ringer.rings();
            self.notices.extend(self.rings.map(|(hour, minute)| Notice::Rings { hour, minute }));
        }
    }

    fn obey(&mut self) -> Vec<SessionId> {
        let mut over = Vec::new();
        loop {
            let Self { link, card, chip, shell, ringer, .. } = self;
            let Some(order) = link.next(self.now) else { return over };
            match order {
                Order::Do { ticket, who, asked: Asked::Old(Heard::GuiStartVirtualDisplayRequest(asked)), .. } => {
                    let is_lent = shell.lends(who.program.as_str(), who.way).is_ok();
                    let first = asked.first_frame.and_then(|frame| frame.data.try_into().ok());
                    if let Some(first) = first.filter(|_| is_lent) {
                        shell.draws(first);
                    }
                    let status = if is_lent { Status::Ok } else { Status::ErrorBusy };
                    self.answers.push_back((ticket, Answer::of(status)));
                }
                Order::Draw(frame) => {
                    if let Ok(picture) = frame.data.try_into() {
                        shell.draws(picture);
                    }
                }
                Order::EndDisplay => shell.lent_is_over(),
                Order::Do { ticket, asked: Asked::Old(asked), has_more, .. } => {
                    if let Heard::StorageWriteRequest(part) = asked {
                        let (path, data) = (part.path.to_owned(), part.file.unwrap_or_default().data.to_owned());
                        self.write(ticket, path, &data, has_more);
                    } else {
                        let answers = answers(card, chip, &asked);
                        self.answers.extend(answers.into_iter().map(|answer| (ticket, answer)));
                    }
                }
                Order::Do { ticket, who, asked: Asked::Ours(asked), .. } => {
                    let content = match asked {
                        Request::Status => Content::Status { has_card: card.is_there() },
                        Request::ScreenImage => {
                            Content::Image { revision: self.revision, picture: self.picture.clone() }
                        }
                        Request::ConnectionList(asked) => Content::People(asked.first),
                        // Home and the settings answer their own. The shell can do most of the others, and nothing here
                        // asks it to yet.
                        _ => {
                            let when = date(self.now);
                            match at_home(shell, card, &asked, who.program.as_str(), when) {
                                Content::Problem(ProblemCode::Unsupported) => in_settings(shell, ringer, &asked, when),
                                content => content,
                            }
                        }
                    };
                    self.answers.push_back((ticket, Answer::with(content)));
                    // First of all, because a program that locked the device is shut out by that.
                    self.answer();
                    self.serve_home();
                }
                Order::Start { job, who, asked: Request::ConnectionForget(ConnectionForget { thing, name, all }) } => {
                    let (who, name) = (who.program, name.to_owned());
                    self.ask(job, who.as_str(), Asks { job, guest: 0, thing, name, all });
                }
                Order::Start { job, asked, .. } => {
                    let (kind, parts) = match asked {
                        Request::SignalSend(asked) => (Kind::Signal, asked.times.max(1)),
                        _ => (Kind::Tag, PARTS),
                    };
                    let operation = asked.operation().map_or("", |operation| operation.name());
                    self.notices.push(Notice::Started { job, operation });
                    self.jobs.push(Job { number: job, kind, began: self.now, told: 0, parts });
                }
                Order::Stop { job, .. } => {
                    self.end_jobs(End::Stopped, |other| other.number == job);
                    if let Some(asks) = self.asks.take_if(|asks| asks.job == job) {
                        self.shell.withdraw(asks.guest);
                        self.has_asked(job, End::Stopped);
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
                Order::Release(_) | Order::LeaveApp => {}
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
            // Only a guest with a third answer has Right, and this question has two.
            Some((_, Answered::No | Answered::Right)) => End::Failed(ProblemCode::Refused),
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
        let status = self.card.write(&file.1, &file.2).err().unwrap_or(Status::Ok);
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

    /// Goes on with the jobs, which are only made up.
    fn work(&mut self) {
        for job in &mut self.jobs {
            let done = u32::try_from((self.now - job.began) / PART_TAKES).unwrap_or(u32::MAX).min(job.parts);
            if done > job.told {
                job.told = done;
                self.link.progress(job.number, done, job.parts);
            }
        }
        self.end_jobs(End::Done, |job| job.told == job.parts);
    }

    fn end_jobs(&mut self, end: End, ends: impl Fn(&Job) -> bool) {
        for job in self.jobs.extract_if(.., |job| ends(job)) {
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
            self.notices.push(Notice::Ended { job: job.number });
        }
    }

    fn look(&mut self) {
        if let Some(condition) = &mut self.shell.condition {
            condition.programs = Programs {
                by_cable: self.link.is_connected(ActorWay::Simulator),
                by_module: false,
                is_watching: self.link.is_watched(),
            };
        }
        let frame = self.shell.draw();
        let dots = frame.strips().flatten().copied().collect();
        let picture = Picture { dots, turn: self.shell.settings.turn };
        if picture != self.picture {
            self.picture = picture;
            self.revision += 1;
            self.link.screen_changed(self.revision);
            self.link.drawn();
        }
        if self.link.wants_picture() {
            let colors = tv_colors(self.shell.app(), &self.shell.settings.look);
            self.link.show_picture(ScreenFrame {
                data: &self.picture.dots,
                orientation: match self.picture.turn {
                    Turn::Landscape => ScreenOrientation::Horizontal,
                    Turn::LeftHanded => ScreenOrientation::HorizontalFlip,
                    Turn::Portrait => ScreenOrientation::Vertical,
                },
                bg_color: colors.background,
                fg_color: colors.drawing,
            });
        }
    }
}

fn areas(is_planned: bool) -> Areas {
    let areas = [Area::Device, Area::Storage, Area::Screen, Area::Display, Area::Mirror];
    let areas = areas.into_iter().chain([Area::Home, Area::Lock, Area::Settings]).fold(Areas::NONE, Areas::with);
    if is_planned { areas.with(Area::Tags).with(Area::Signals).with(Area::Connection) } else { areas }
}

/// An old app never says its name.
fn name_of(who: Who) -> String {
    let name = who.program.as_str();
    if name.is_empty() { "A program".into() } else { name.into() }
}

fn settings_of_new() -> Settings {
    let mut settings = Settings { sound: Some(false), ..Settings::default() };
    settings.lock.after = LockAfter::Never;
    settings
}

fn shell(settings: Settings) -> Shell<System> {
    let mut shell = Shell::new(System::default(), settings);
    shell.condition = Some(condition(0));
    shell.has = Has { turn_off: true, ..Has::default() };
    shell
}

const fn kept(shell: &mut Shell<System>, list: List) -> &mut Favorites {
    match list {
        List::Favorites => &mut shell.favorites,
        List::Menu => &mut shell.home.menu,
    }
}

fn fill(shell: &mut Shell<System>, card: &mut Card, list: List) {
    let mut all = Vec::new();
    let add = |_, target| {
        all.push(target);
        ControlFlow::Continue(())
    };
    match card.run(async |files| each(files, list, add).await) {
        Ok(is_cut) => {
            kept(shell, list).fill(all.into_iter());
            if is_cut {
                kept(shell, list).is_longer();
            }
        }
        Err(_) => kept(shell, list).forget(),
    }
}

/// As on the device: the card has the first word, and then the shell.
fn at_home(shell: &mut Shell<System>, card: &mut Card, asked: &Request<'_>, who: &str, when: Stamp) -> Content {
    let mut content = Content::Problem(ProblemCode::Unsupported);
    let give = &mut |reply: Reply<'_>| content = Content::Kept(written(&reply));
    let known = home::Known {
        lists: home::Lists::of(shell),
        language: shell.settings.language,
        has: &System::has_screen,
        who,
        when,
        room: card.space().map_or(0, |(total, _)| room(total)),
    };
    let done = match card.run(async |files| home::read(files, asked, &known, give).await) {
        Ok(true) => Ok(()),
        Ok(false) => home::answer(shell, asked, &System::has_screen, give),
        Err(why) => Err(why),
    };
    match done {
        Ok(()) => content,
        Err(why) => Content::Problem(why),
    }
}

/// It is always December of 2026 there, and each run begins on the first of it, a Tuesday, at 12:00.
fn date(now: u64) -> Stamp {
    let seconds = now / 1_000 + 12 * 60 * 60;
    let of_day = seconds % (24 * 60 * 60);
    Stamp {
        year: 2026,
        month: 12,
        day: 1 + (seconds / (24 * 60 * 60) % 31) as u8,
        hour: (of_day / 3_600) as u8,
        minute: (of_day / 60 % 60) as u8,
        second: (of_day % 60) as u8,
    }
}

fn in_settings(shell: &mut Shell<System>, ringer: &mut settings::Ringer, asked: &Request<'_>, when: Stamp) -> Content {
    let mut content = Content::Problem(ProblemCode::Unsupported);
    let give = &mut |reply: Reply<'_>| content = Content::Kept(written(&reply));
    match settings::answer((shell, ringer), asked, when, give) {
        Ok(()) => content,
        Err(why) => Content::Problem(why),
    }
}

fn condition(now: u64) -> Condition {
    let Stamp { hour, minute, .. } = date(now);
    let time = Text::from_format(format_args!("{hour:02}:{minute:02}"));
    Condition { time, battery: Some(87), ..Condition::default() }
}

fn written(reply: &Reply<'_>) -> Vec<u8> {
    let mut room = [0; LARGEST];
    let mut writer = Writer::new(&mut room);
    reply.write(&mut writer);
    let length = writer.finish().expect("no answer is longer than a message can be");
    room[..length].into()
}

fn answers(card: &mut Card, chip: &str, asked: &Heard<'_>) -> Vec<Answer> {
    let done = |done: Result<(), Status>| vec![Answer::of(done.err().unwrap_or(Status::Ok))];
    let one = |content: Result<Content, Status>| vec![content.map_or_else(Answer::of, Answer::with)];
    match asked {
        Heard::SystemDeviceInfoRequest => {
            let info = [("hardware_uid", chip)].into_iter().chain(INFO);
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
            Ok(content) if content.is_empty() => vec![Answer::with(Content::Part { data: content, size: 0 })],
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
            Content::Status { has_card } => {
                let status = StatusResult {
                    firmware: FIRMWARE,
                    version: VERSION,
                    is_simulated: true,
                    battery_percent: 87,
                    has_card: *has_card,
                    ..StatusResult::default()
                };
                return link.reply(ticket, Reply::Status(status));
            }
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
            Content::Kept(reply) => return link.reply_kept(ticket, Kept(reply)),
            Content::Problem(code) => {
                return link.reply(ticket, Reply::Problem(problem(*code)));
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
