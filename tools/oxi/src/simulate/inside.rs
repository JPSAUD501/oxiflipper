// SPDX-License-Identifier: GPL-3.0-only

//! All of the simulated device but its link: the screens, and between them and whoever does the jobs, what the firmware
//! does each time that something may have changed.

use std::{
    ops::ControlFlow,
    task::{Context, Poll, Waker},
};

use oxiflipper_app::Why;
use oxiflipper_area_find as find;
use oxiflipper_area_home as home;
use oxiflipper_area_login as login;
use oxiflipper_area_settings as settings;
use oxiflipper_catalog::{Found, Options};
use oxiflipper_design::{Key, Text};
use oxiflipper_device::End as Ends;
use oxiflipper_foreman::{BESIDE, Numbers, Side};
use oxiflipper_link::{End, Link};
use oxiflipper_ports::{Battery as _, Files, Path, Slot, bench::Level, finding::Finding as _};
use oxiflipper_protocol::{
    Everyone, LARGEST, Write as _, Writer, Written,
    oxi::{
        ActorWay, Effect, EventHomeChangedList, FindSave, LoginResult, ProblemCode, Reply, Request, ScreenChoose,
        ScreenLook, ScreenPress, ScreenPressKey, StatusResult,
    },
};
use oxiflipper_shortcuts::{List, bring, each, edit, keep_arrows, keep_dolphin};
use oxiflipper_storage::{Error, Space, Stamp};
use oxiflipper_trash::{Who, room as trash_room};
use oxiflipper_ui::{
    Beside, Change, Condition, Edit, Ending, Favorites, Has, Lets, Order, Programs, SdCard, Settings, Shell, Ticket,
    Told, settings::LogLevel,
};
use tokio::sync::MutexGuard;

use super::{
    apps::Trash,
    device::{Answer, FIRMWARE, Notice, SESSIONS},
    doors::{CardDoor, DeviceDoor},
    room::{Room, System},
};
use crate::picture::Picture;
use oxiflipper_pretend::{Device, Tasks};

/// How often the screens hear of the time, in milliseconds.
const TICK: u64 = 10;
/// How long a key is down when the person holds it.
const HELD: u64 = 700;
/// How often the finder tag is looked after.
const TENDED: u64 = 60_000;
/// What is left of the room when somebody fills the card.
const FULL: &str = "/ext/Holidays.mp4";

pub struct Inside<'r, 'b> {
    pub room: &'r Room<'b>,
    tasks: Tasks<'r>,
    pub shell: Shell<System>,
    /// Another one after an update.
    pub version: String,
    ringer: settings::Ringer,
    rings: Option<(u8, u8)>,
    /// What the programs that follow know of the settings.
    settings: settings::News,
    /// The same of the lists, the dolphin and the notices.
    home: home::News,
    orders: Orders,
    held: Option<(Key, u64)>,
    revision: u32,
    pub notices: Vec<Notice>,
    /// What it does once its answers are out.
    pub ends: Option<Ends>,
    is_planned: bool,
    since: u64,
    tended: u64,
}

/// What is to be done and what is being done.
#[derive(Default)]
struct Orders {
    /// The jobs that a program started.
    asked: Vec<Asked>,
    /// Those that did not begin yet.
    waits: Vec<Order<Ticket>>,
    front: Option<u32>,
    last: u32,
    last_beside: u32,
    /// Something was given or is over since somebody asked.
    has_moved: bool,
    /// How the last work of a job ended that has another one to come: see [`Shell::is_unfinished`].
    unfinished: Option<(u32, Ending)>,
    /// The last job that is over, and how it ended.
    over: Option<(u32, Ending)>,
}

impl Orders {
    const fn number(&mut self) -> u32 {
        self.last = self.last % (BESIDE - 1) + 1;
        self.last
    }
}

/// Numbers the jobs, and tells the programs what becomes of theirs.
struct Teller<'t, 'r, 'b> {
    room: &'r Room<'b>,
    orders: &'t mut Orders,
    notices: &'t mut Vec<Notice>,
    link: &'t mut Link<'static, SESSIONS>,
}

impl Teller<'_, '_, '_> {
    /// All works of a job are over.
    fn end(&mut self, number: u32, ending: Ending, shell: &mut Shell<System>) {
        let Self { room, orders, notices, link } = self;
        room.body.parts.bench.log(Level::Debug, "device", format_args!("Work {number} ended: {ending:?}"));
        orders.over = Some((number, ending));
        room.body.files_changed();
        let Some(at) = orders.asked.iter().position(|asked| asked.number == number) else { return };
        let Asked { job, is_beside, is_stopped, .. } = orders.asked.swap_remove(at);
        let end = match ending {
            Ending::Done => End::Done,
            Ending::Failed(code) if !is_stopped => End::Failed(code),
            Ending::Failed(_) | Ending::Stopped => End::Stopped,
        };
        if let Some(detail) = shell.take_detail().get() {
            link.explain(job, detail);
        }
        link.end(job, end, &if is_beside { shell.found_by(number) } else { shell.found() });
        notices.push(Notice::Ended { job });
    }
}

impl Numbers<System> for Teller<'_, '_, '_> {
    fn order(&mut self, shell: &mut Shell<System>) -> Option<Order<Ticket>> {
        // The person may have left its screen.
        if let Some((number, ending)) = self.orders.unfinished.take_if(|(number, _)| !shell.is_unfinished(*number)) {
            self.orders.has_moved = true;
            self.end(number, ending, shell);
        }
        let orders = &mut *self.orders;
        let is_free = orders.front.is_none() && orders.unfinished.is_none();
        let order = match orders.waits.iter().position(|order| order.beside.is_some() || is_free) {
            Some(at) => orders.waits.remove(at),
            None => shell.order(|_| is_free.then(|| orders.number()))?,
        };
        if order.beside.is_none() {
            orders.front = Some(order.number);
            self.room.part.set(order.work.part.part);
        }
        orders.has_moved = true;
        Some(order)
    }

    fn number_beside(&mut self) -> u32 {
        self.orders.last_beside = (self.orders.last_beside + 1) % BESIDE;
        BESIDE | self.orders.last_beside
    }

    fn tell(&mut self, number: u32, told: Told<Found>, shell: &mut Shell<System>) {
        if let Told::Progress { done, total } = told
            && let Some(asked) = self.orders.asked.iter().find(|asked| asked.number == number)
        {
            self.link.progress(asked.job, done, total);
        }
        let ending = if let Told::Over(ending) = told { Some(ending) } else { None };
        let is_question = matches!(told, Told::Found(Found::Login(login::Found::Asks(_))));
        shell.tell(number, told);
        if is_question {
            self.room.asking.seen();
        }
        let Some(ending) = ending else { return };
        self.orders.has_moved = true;
        self.orders.front.take_if(|front| *front == number);
        self.orders.unfinished.take_if(|(unfinished, _)| *unfinished == number);
        if shell.is_unfinished(number) {
            self.orders.unfinished = Some((number, ending));
        } else {
            self.end(number, ending, shell);
        }
    }

    fn back(&mut self, shell: &mut Shell<System>, now: u64) {
        shell.down(Key::Back, now as u32);
    }
}

/// A job, by the number that the link gave it and by the one that it has here.
struct Asked {
    job: u32,
    number: u32,
    is_beside: bool,
    is_stopped: bool,
}

/// How an operation is answered.
pub enum Then {
    Now(Answer),
    /// As it is once what it asked for was done, which is the work with this number if it has one.
    After(Request<'static>, Option<u32>),
}

impl<'r, 'b> Inside<'r, 'b> {
    pub fn new(
        room: &'r Room<'b>,
        link: &mut Link<'static, SESSIONS>,
        (kept, options): (Settings, Options),
        version: String,
        is_planned: bool,
    ) -> Self {
        let mut system = System::default();
        system.options = options;
        let mut shell = Shell::new(system, kept);
        shell.has = Has { turn_off: true, ..Has::default() };
        let since = room.body.parts.clock.time();
        let mut inside = Self {
            room,
            tasks: room.tasks(),
            ringer: settings::Ringer::new(&home::ALARM),
            rings: None,
            settings: settings::News::new(&shell),
            home: home::News::new(&shell),
            shell,
            version,
            orders: Orders::default(),
            held: None,
            revision: 0,
            notices: Vec::new(),
            ends: None,
            is_planned,
            since,
            tended: since,
        };
        inside.shell.tick(since as u32);
        inside.knows(link);
        inside.set_log_level();
        inside.log(Level::Info, format_args!("The device started"));
        inside.finds_card();
        inside.home = home::News::new(&inside.shell);
        inside.settle(link);
        inside
    }

    pub fn take_settings(&mut self) -> (Settings, Options) {
        let mut options = Options::default();
        self.shell.went_on(|app| {
            std::mem::swap(&mut app.options, &mut options);
            Change::Stay
        });
        (std::mem::take(&mut self.shell.settings), options)
    }

    /// In milliseconds.
    pub fn now(&self) -> u64 {
        self.room.body.parts.clock.time()
    }

    /// The name of the program that acts, for what it turns on.
    pub fn is_asked_by(&self, who: &str) {
        self.room.who.replace(who.into());
    }

    fn log(&self, level: Level, text: std::fmt::Arguments<'_>) {
        self.room.body.parts.bench.log(level, "device", text);
    }

    fn set_log_level(&self) {
        self.room.body.parts.bench.set_level(match self.shell.settings.log.level {
            // None at all is not one of the levels, and what went wrong is the least that there is.
            LogLevel::None | LogLevel::Error => Level::Error,
            LogLevel::Warning => Level::Warning,
            LogLevel::Default | LogLevel::Info => Level::Info,
            LogLevel::Debug => Level::Debug,
            LogLevel::Trace => Level::Trace,
        });
    }

    /// What the bar at the top says of the device.
    pub fn knows(&mut self, link: &Link<'static, SESSIONS>) {
        let Stamp { hour, minute, .. } = self.room.body.date();
        let time = Text::from_format(format_args!("{hour:02}:{minute:02}"));
        let programs = Programs {
            by_cable: link.is_connected(ActorWay::Simulator),
            by_module: false,
            is_watching: link.is_watched(),
        };
        let battery = Some(self.room.body.power().percent);
        self.shell.condition = Some(Condition { time, battery, programs, ..Condition::default() });
    }

    pub fn picture(&self) -> Picture {
        let frame = self.shell.draw();
        Picture { dots: frame.strips().flatten().copied().collect(), turn: self.shell.settings.turn }
    }

    pub const fn revision(&self) -> u32 {
        self.revision
    }

    /// The number of what the screen says, when it says something else than the last time.
    pub fn new_revision(&mut self) -> Option<u32> {
        let revision = self.shell.revision();
        (std::mem::replace(&mut self.revision, revision) != revision).then_some(revision)
    }

    pub fn press(&mut self, key: Key) {
        let now = self.now() as u32;
        self.shell.down(key, now);
        self.shell.up(key, now);
    }

    pub fn hold(&mut self, key: Key) {
        let now = self.now();
        self.shell.down(key, now as u32);
        self.held = Some((key, now + HELD));
    }

    // The card.

    pub fn has_card(&self) -> bool {
        self.room.body.parts.card.is_in()
    }

    pub fn put_card(&mut self, is_in: bool) {
        let card = &self.room.body.parts.card;
        if is_in {
            card.put_in()
        } else {
            card.pull_out()
        }
        self.finds_card();
    }

    /// Brings what the card has of the person, or forgets it when the card is out.
    fn finds_card(&mut self) {
        let slot = &mut Slot::new(self.room.desk());
        if !self.has_card() {
            // It is gone already, and there is nothing to complete.
            let _ = self.tasks.finish(slot.unmount());
            self.shell.sd_card(SdCard::Missing);
            self.shell.favorites.forget();
            return self.shell.home.menu.forget();
        }
        self.tasks.finish(slot.mount()).expect("the card has its files");
        self.room.body.files_changed();
        self.shell.sd_card(SdCard::Ready { serial: 1, has_trash: true });
        for list in [List::Favorites, List::Menu] {
            self.fill(list);
        }
        if let Ok(brought) = self.files(async |files| bring(files).await) {
            self.shell.home.arrows = brought.arrows;
            self.shell.home.dolphin = brought.dolphin.unwrap_or(self.shell.home.dolphin);
        }
        self.tend();
    }

    /// Does something with the files, whole and at once. The time stands still for as long as it takes.
    pub fn files<T>(&mut self, work: impl AsyncFnOnce(&mut Files<'_>) -> T) -> T {
        let files = &mut Files::new(self.room.desk());
        self.tasks.finish(work(files))
    }

    /// For what a program throws away now.
    pub fn trash(&mut self) -> Trash {
        let room = self.space().map_or(0, |space| trash_room(space.total));
        let who = Who::Program(Text::of(&self.room.who.borrow()));
        Trash { who, when: self.room.body.date(), room }
    }

    fn space(&mut self) -> Option<Space> {
        let slot = &mut Slot::new(self.room.desk());
        self.tasks.finish(slot.space()).ok()
    }

    /// From now on there is no room for more.
    pub fn fill_card(&mut self) {
        let Some(Space { free, .. }) = self.space() else { return };
        // What stays free is less than anything needs.
        let _ = self.files(async |files| {
            let mut file = files.create(Path::named(FULL)?).await?;
            let nothing = [0; 4096];
            let mut at = 0;
            while at < free {
                let length = (free - at).min(nothing.len() as u64);
                files.write(&mut file, at, &nothing[..length as usize]).await?;
                at += length;
            }
            Ok::<_, Error>(())
        });
        self.room.body.files_changed();
    }

    /// Does it with the device and the card as the messages of every Flipper know them.
    pub fn with_doors<T>(
        &mut self,
        does: impl for<'d, 'x, 'y> AsyncFnOnce(&'d mut DeviceDoor<'x>, &'d mut CardDoor<'y, 'b>) -> T,
    ) -> T {
        let Self { room, tasks, shell, version, notices, ends, since, .. } = self;
        let device = &mut DeviceDoor { body: room.body, shell, version, notices, ends, since: *since };
        tasks.finish(does(device, &mut CardDoor { room }))
    }

    // Home.

    const fn list(&mut self, list: List) -> &mut Favorites {
        match list {
            List::Favorites => &mut self.shell.favorites,
            List::Menu => &mut self.shell.home.menu,
        }
    }

    fn fill(&mut self, list: List) {
        let mut all = Vec::new();
        let add = |_, target| {
            all.push(target);
            ControlFlow::Continue(())
        };
        match self.files(async |files| each(files, list, add).await) {
            Ok(is_cut) => {
                self.list(list).fill(all.into_iter());
                if is_cut {
                    self.list(list).is_longer();
                }
            }
            Err(_) => self.list(list).forget(),
        }
    }

    /// Writes what changed at home. The file is what counts, so a list that could not be written is read again.
    fn keep_home(&mut self) {
        for list in [List::Favorites, List::Menu] {
            while let Some(change) = self.list(list).next().cloned() {
                if self.files(async |files| edit(files, list, &change).await).is_ok() {
                    self.list(list).is_done();
                    if !matches!(change, Edit::Moved { .. }) {
                        continue;
                    }
                }
                self.fill(list);
            }
        }
        if self.shell.home.arrows.take_new() {
            let arrows = self.shell.home.arrows.clone();
            let _ = self.files(async |files| keep_arrows(files, &arrows).await);
        }
        if self.shell.home.dolphin.take_new() {
            let dolphin = self.shell.home.dolphin.write();
            let _ = self.files(async |files| keep_dolphin(files, &dolphin).await);
        }
    }

    // The finder tag.

    fn keeper(&mut self) -> MutexGuard<'r, find::Keeper<'b>> {
        self.tasks.finish(self.room.keeper.lock())
    }

    /// Looks after it, and brings what the card has of it once that was read.
    fn tend(&mut self) {
        self.tended = self.now();
        let (room, beacons) = (self.room, &self.room.body.parts.beacons);
        let keeper = &mut *self.keeper();
        // They have one desk, so one comes after the other.
        self.tasks.finish(beacons.round(&mut Files::new(&room.desks[super::room::KEEPER])));
        let Some(how) = self.tasks.finish(keeper.tend()) else { return };
        self.shell.went_on(|app| {
            app.options.find = how.into();
            Change::Stay
        });
        if beacons.finds().is_on {
            self.shell.was_on(Beside::Beacon);
        }
    }

    // The jobs.

    /// Starts what a program asked for. [`Self::has_started`] tells the link when it could not.
    pub fn start(&mut self, job: u32, asked: &Request<'_>) -> Result<(), ProblemCode> {
        let number = self.orders.number();
        let is_beside = self.begin(number, asked)?;
        self.orders.asked.push(Asked { job, number, is_beside, is_stopped: false });
        Ok(())
    }

    /// Begins the work of an operation, and says whether that is beside the screen.
    fn begin(&mut self, number: u32, asked: &Request<'_>) -> Result<bool, ProblemCode> {
        let order = self.shell.ask(number, asked, None)?;
        let is_beside = order.beside.is_some();
        self.orders.waits.push(order);
        Ok(is_beside)
    }

    pub fn has_started(&mut self, job: u32, started: Result<(), ProblemCode>, link: &mut Link<'static, SESSIONS>) {
        let Err(code) = started else { return };
        if let Some(detail) = self.shell.take_detail().get() {
            link.explain(job, detail);
        }
        link.end(job, End::Failed(code), &Written::default());
        self.notices.push(Notice::Ended { job });
    }

    pub fn stop(&mut self, job: u32, code: ProblemCode) {
        let Some(asked) = self.orders.asked.iter_mut().find(|asked| asked.job == job) else { return };
        asked.is_stopped = true;
        if let Some((_, ending)) = self.orders.unfinished.as_mut().filter(|(number, _)| *number == asked.number) {
            *ending = Ending::Stopped;
        }
        self.shell.stop(asked.number);
        self.room.jobs.stop(asked.number, Why::Link(code));
    }

    /// Passes on what the jobs say, and says whether any said something.
    fn hear_news(&mut self, link: &mut Link<'static, SESSIONS>) -> bool {
        let mut went_on = false;
        loop {
            let beacon = self.room.jobs.beside(Side::Beacon);
            let Poll::Ready(heard) = self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) else {
                return went_on;
            };
            went_on = true;
            if beacon == Some(heard.number) && matches!(heard.told, Told::Over(Ending::Stopped)) {
                let goes_on = self.shell.goes_on(Beside::Beacon);
                self.room.body.parts.beacons.end(goes_on);
                self.room.has_moved.set(true);
            }
            let Self { room, shell, orders, notices, .. } = self;
            room.jobs.hear(heard, shell, &mut Teller { room, orders, notices, link });
        }
    }

    /// Passes the answer of the person on to a job that waits for it, and says whether there was one.
    fn hear_answer(&mut self) -> bool {
        let Room { jobs, asking, .. } = self.room;
        let Some(number) = jobs.front().filter(|_| asking.is_open()) else { return false };
        match self.shell.lets(number, Effect::Changes) {
            Lets::NotYet => false,
            answer => {
                asking.give(matches!(answer, Lets::Yes(_)));
                true
            }
        }
    }

    /// Goes on until nobody has anything to do at this moment.
    fn work(&mut self, link: &mut Link<'static, SESSIONS>) {
        loop {
            self.keep_home();
            let Self { room, shell, orders, notices, .. } = self;
            room.jobs.round_with(shell, &mut Teller { room, orders, notices, link });
            self.tasks.settle();
            let went_on = self.hear_news(link) | self.hear_answer();
            if self.room.has_moved.take() {
                self.tend();
            } else if !(went_on | std::mem::take(&mut self.orders.has_moved)) {
                break;
            }
        }
    }

    // The time.

    /// Lets the time go by until `now`, in milliseconds.
    pub fn pass(&mut self, link: &mut Link<'static, SESSIONS>, now: u64) {
        while self.now() < now {
            let body = self.room.body;
            self.tasks.run_for(&body.parts.clock, TICK.min(now - self.now()));
            body.parts.clock.set_date(body.date());
            let time = self.now();
            self.shell.tick(time as u32);
            if self.shell.is_off() {
                continue;
            }
            self.knows(link);
            self.ringer.tick(&mut self.shell, body.date());
            if let Some((key, _)) = self.held.take_if(|(_, until)| *until <= time) {
                self.shell.up(key, time as u32);
            }
            if time >= self.tended + TENDED {
                self.tend();
            }
            self.work(link);
        }
    }

    /// Does all that there is to do now, and tells who follows it.
    pub fn settle(&mut self, link: &mut Link<'static, SESSIONS>) {
        self.work(link);
        self.home.look(&self.shell, &mut |changed| match changed {
            home::Changed::List(List::Favorites, revision) => {
                link.home_changed(EventHomeChangedList::Favorites, revision);
            }
            home::Changed::List(List::Menu, revision) => link.home_changed(EventHomeChangedList::Menu, revision),
            home::Changed::Arrows(revision) => link.home_changed(EventHomeChangedList::Arrows, revision),
            home::Changed::Dolphin { level, is_ready } => link.dolphin_changed(level, is_ready),
            home::Changed::Notice { name, is_there } => link.notice_changed(name, is_there),
        });
        self.keep_lock(link);
        self.follow_settings(link);
    }

    /// What it keeps is gone with the program, and it has no way to erase anything.
    fn keep_lock(&mut self, link: &mut Link<'static, SESSIONS>) {
        if let Some(record) = self.shell.lock_to_keep() {
            self.shell.lock_is_kept(&record, true);
        }
        if self.shell.is_erasing() {
            self.shell.did_not_erase();
        }
        if let Some(is_locked) = self.shell.lock_news() {
            link.set_locked(is_locked);
        }
    }

    fn follow_settings(&mut self, link: &mut Link<'static, SESSIONS>) {
        let mut are_alarms_others = self.rings != self.ringer.rings();
        if let Some(kept) = self.shell.has_settings_to_keep() {
            self.settings.look(&self.shell, &mut |changed| match changed {
                settings::Changed::Setting { key, value } => link.setting_changed(key, value),
                settings::Changed::Alarms => are_alarms_others = true,
            });
            self.shell.settings_are_kept(kept);
            self.set_log_level();
            find::set(&self.room.body.parts.beacons, &self.shell.app().options.find);
        }
        if are_alarms_others {
            link.alarms_changed(self.ringer.rings());
        }
        if self.rings != self.ringer.rings() {
            self.rings = self.ringer.rings();
            self.notices.extend(self.rings.map(|(hour, minute)| Notice::Rings { hour, minute }));
        }
    }

    // The answers to programs.

    /// Does what an operation asks for that has its answer at once.
    pub fn answer(&mut self, asked: &Request<'_>) -> Then {
        self.does(asked).unwrap_or_else(|code| self.refused(code))
    }

    fn refused(&mut self, code: ProblemCode) -> Then {
        Then::Now(Answer::Problem(code, self.shell.take_detail()))
    }

    /// The answer, after what it waits for.
    pub fn complete(&mut self, then: Then, link: &mut Link<'static, SESSIONS>) -> Answer {
        let (request, number) = match then {
            Then::Now(answer) => return answer,
            Then::After(request, number) => (request, number),
        };
        self.settle(link);
        let ending = self.orders.over.filter(|(over, _)| Some(*over) == number);
        let answer = match ending {
            Some((_, Ending::Failed(code))) => Err(code),
            Some((_, Ending::Stopped)) => Err(ProblemCode::Failed),
            _ => self.read(&request),
        };
        answer.unwrap_or_else(|code| Answer::Problem(code, self.shell.take_detail()))
    }

    fn does(&mut self, asked: &Request<'_>) -> Result<Then, ProblemCode> {
        Ok(match asked {
            Request::Status => {
                let (is_there, battery) = (self.has_card(), self.room.body.power().percent);
                Then::Now(Answer::Status(
                    self.version.clone(),
                    StatusResult {
                        firmware: FIRMWARE,
                        is_simulated: true,
                        battery_percent: battery.into(),
                        has_card: is_there,
                        ..StatusResult::default()
                    },
                ))
            }
            Request::ConnectionList(asked) => Then::Now(Answer::People(asked.first)),
            // They have the area of the picture of the screen, which every firmware does.
            Request::ScreenLook(_) | Request::ScreenChoose(_) | Request::ScreenPress(_) if !self.is_planned => {
                return Err(ProblemCode::Unsupported);
            }
            Request::ScreenChoose(ScreenChoose { revision, node }) => {
                self.shell.choose(*revision, *node)?;
                Then::After(Request::ScreenChoose(ScreenChoose::default()), None)
            }
            Request::ScreenPress(ScreenPress { revision, key, is_held }) => {
                self.shell.press_key(*revision, key_of(*key), *is_held)?;
                Then::After(Request::ScreenPress(ScreenPress::default()), None)
            }
            Request::FindStart | Request::FindStop => {
                let is_on = *asked == Request::FindStart;
                let who = self.room.who.borrow().clone();
                find::turn(&mut self.shell, &self.room.body.parts.beacons, is_on, &who)?;
                Then::After(if is_on { Request::FindStart } else { Request::FindStop }, None)
            }
            Request::FindSave(_) => {
                let number = self.orders.number();
                self.begin(number, asked)?;
                Then::After(Request::FindSave(FindSave::default()), Some(number))
            }
            Request::LoginOpen => {
                let number = self.orders.number();
                self.begin(number, asked)?;
                Then::After(Request::LoginOpen, None)
            }
            Request::ScreenLook(_) | Request::FindRead | Request::LoginRead => Then::Now(self.read(asked)?),
            _ => Then::Now(self.answer_of_home(asked)?),
        })
    }

    /// Says how it is.
    fn read(&mut self, asked: &Request<'_>) -> Result<Answer, ProblemCode> {
        let mut answer = None;
        let give = &mut |reply: Reply<'_>| answer = Some(Answer::Reply(written(&reply)));
        match asked {
            Request::ScreenLook(ScreenLook { first }) => {
                self.shell.look(*first as usize).lend(|screen| give(Reply::ScreenLook(*screen)));
            }
            Request::ScreenChoose(_) => self.shell.look(0).lend(|screen| give(Reply::ScreenChoose(*screen))),
            Request::ScreenPress(_) => self.shell.look(0).lend(|screen| give(Reply::ScreenPress(*screen))),
            Request::LoginRead | Request::LoginOpen => {
                // Without its screen nothing of it goes on.
                if !self.shell.answer(asked, &mut |reply| give(reply.message)) {
                    give(match asked {
                        Request::LoginOpen => Reply::LoginOpen(LoginResult::default()),
                        _ => Reply::LoginRead(LoginResult::default()),
                    });
                }
            }
            _ => {
                let Device { beacons, battery, .. } = &self.room.body.parts;
                find::answer(beacons, battery.charge().percent, &self.room.replaced.borrow(), asked, give)?;
            }
        }
        answer.ok_or(ProblemCode::Failed)
    }

    /// As on the device: the card has the first word, then the shell, and then the settings.
    fn answer_of_home(&mut self, asked: &Request<'_>) -> Result<Answer, ProblemCode> {
        let when = self.room.body.date();
        let room = self.space().map_or(0, |space| trash_room(space.total));
        let who = self.room.who.borrow().clone();
        let mut answer = None;
        let give = &mut |reply: Reply<'_>| answer = Some(Answer::Reply(written(&reply)));
        let Self { shell, ringer, tasks, .. } = self;
        let known = home::Known {
            lists: home::Lists::of(shell),
            language: shell.settings.language,
            has: &System::has_screen,
            who: &who,
            when,
            room,
        };
        let files = &mut Files::new(self.room.desk());
        if !tasks.finish(home::read(files, asked, &known, give))? {
            match home::answer(shell, asked, &System::has_screen, give) {
                Err(ProblemCode::Unsupported) if asked.operation().is_some_and(settings::is_for_counter) => {
                    settings::answer(shell, asked, when, &mut |reply| give(reply.message))?;
                }
                Err(ProblemCode::Unsupported) => settings::answer_at_once((shell, ringer), asked, when, give)?,
                answered => answered?,
            }
        }
        answer.ok_or(ProblemCode::Failed)
    }
}

const fn key_of(key: ScreenPressKey) -> Key {
    match key {
        ScreenPressKey::Up => Key::Up,
        ScreenPressKey::Down => Key::Down,
        ScreenPressKey::Right => Key::Right,
        ScreenPressKey::Left => Key::Left,
        ScreenPressKey::Ok => Key::Ok,
        ScreenPressKey::Back => Key::Back,
    }
}

pub fn written(reply: &Reply<'_>) -> Vec<u8> {
    let mut room = [0; LARGEST];
    let mut writer = Writer::new(&mut room);
    reply.by::<Everyone>().write(&mut writer);
    let length = writer.finish().expect("no answer is longer than a message can be");
    room[..length].into()
}
