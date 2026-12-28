// SPDX-License-Identifier: GPL-3.0-only

//! The programs that act for the person, whichever way they came.
//!
//! - Whoever has a way to connect, such as the command line on the cable, [opens](Sessions::open) a [`Line`] for each
//!   program and carries its bytes. That is all it has to know.
//! - Whoever has the shell makes a [turn](Host::turn) of the [`Host`] after every key, every tick, and whenever
//!   [`Sessions::changed`] says so.
//! - [`Sessions::run`] does the old messages that wait for the card, and keeps who was let in.
//!
//! They share the link in short pieces, and nobody has it while they wait. So neither a long answer nor a slow card holds up
//! a key.

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    future::pending,
    mem::{self, MaybeUninit},
    task::{Context, Poll},
};

use embassy_futures::{
    join::join3,
    select::{select, select3},
    yield_now,
};
use embassy_sync::{
    blocking_mutex::raw::{CriticalSectionRawMutex, NoopRawMutex},
    signal::Signal,
    waitqueue::MultiWakerRegistration,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_card::State;
use oxiflipper_design::{Text, Turn};
use oxiflipper_device::{End, Messages};
use oxiflipper_link::{Area, Areas, Link, Manners, PICTURE, Program, Room, SessionId, Ticket, Token, Who};
use oxiflipper_ports::{Deed, DeedState, LinkTrouble, Links, Peer, Which};
use oxiflipper_programs::{Known, Programs, Ringer, Taken, Typist, World, mirror};
use oxiflipper_protocol::{
    gui::InputKey,
    oxi::{ActorWay, ProblemCode, StatusResult},
    pb::HeardMainContent,
};
use oxiflipper_rescue::POINTER;
use oxiflipper_services::{battery::Use, calendar as days, log::Level};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{App, Guest, Order, Shell, Told};
use oxiflipper_whole::{self as whole, Next, Settings};

use crate::{
    arena::Arena,
    calendar, display, log,
    platform::{console::Console, ending},
    ports::{
        device::{Asked, Files, NAME, Own, VERSION},
        links,
        store::{Store, table::PROGRAMS},
    },
    power,
    random::Random,
};

/// How many programs can be connected at once: one at the cable, and one on another way.
pub const AT_ONCE: usize = 2;

/// How often to ask for a number that nobody can guess, and how long to wait before the next time: just after the start the
/// second core can have the part that makes them.
const TRIES: usize = 10;
const TRIES_AGAIN: Duration = Duration::from_millis(50);
/// How long after the store had no room for who was let in.
const KEEPS_AGAIN: Duration = Duration::from_secs(10);

/// All that is answered here, by [`Messages`], by the shell or by what is between. An area that is not in this device says so
/// itself. The lock is not here, as only the person opens it.
const AREAS: Areas = Areas::NONE
    .with(Area::Device)
    .with(Area::Clock)
    .with(Area::Power)
    .with(Area::Alert)
    .with(Area::Update)
    .with(Area::FactoryReset)
    .with(Area::Storage)
    .with(Area::Files)
    .with(Area::Format)
    .with(Area::Backup)
    .with(Area::Apps)
    .with(Area::Keys)
    .with(Area::Mirror)
    .with(Area::Display)
    .with(Area::Pins)
    .with(Area::Find)
    .with(Area::Screen)
    .with(Area::Tags)
    .with(Area::Signals)
    .with(Area::Connection)
    .with(Area::Login)
    .with(Area::Settings)
    .with(Area::Card)
    .with(Area::Typing)
    .with(Area::Diagnostics)
    .with(Area::Look)
    .with(Area::Home)
    .with(Area::Computer);

/// All that the sessions have, however many are open. It is in the arena, and is never given back: a phone or a computer can
/// come at any time, also when an app has the rest.
struct Memory {
    room: MaybeUninit<Room<AT_ONCE>>,
    messages: MaybeUninit<Messages<AT_ONCE>>,
}

/// What it takes to answer for the device.
#[derive(Clone, Copy)]
pub struct Parts {
    pub own: &'static Own,
    pub files: &'static Files,
    pub random: &'static Random,
    pub store: &'static Store,
}

pub struct Sessions {
    parts: Parts,
    link: RefCell<Link<'static, AT_ONCE>>,
    /// Until [`Sessions::run`] has it.
    messages: Cell<Option<&'static mut Messages<AT_ONCE>>>,
    known: RefCell<Known>,
    /// The next secret. It is made before anybody needs it, because whoever pairs does not wait.
    token: Cell<Option<Token>>,
    lines: [Place; AT_ONCE],
    /// For whoever has the shell.
    news: Signal<NoopRawMutex, ()>,
    /// For the old messages.
    work: Signal<NoopRawMutex, ()>,
    /// Somebody is to be kept or forgotten, or the secret was used.
    keeps: Signal<NoopRawMutex, ()>,
    is_unkept: Cell<bool>,
    /// Those who wait until a program is stopped.
    waiting: RefCell<MultiWakerRegistration<2>>,
}

/// Where one [`Line`] is.
struct Place {
    session: Cell<Option<SessionId>>,
    /// The program ended it, and has everything that was said.
    is_over: Cell<bool>,
    /// There can be room for what came, and something to send.
    has_room: Signal<CriticalSectionRawMutex, ()>,
    has_more: Signal<CriticalSectionRawMutex, ()>,
}

impl Place {
    const fn new() -> Self {
        Self { session: Cell::new(None), is_over: Cell::new(false), has_room: Signal::new(), has_more: Signal::new() }
    }

    fn stir(&self) {
        if self.session.get().is_some() {
            self.has_room.signal(());
            self.has_more.signal(());
        }
    }
}

/// One program that is connected. When it is dropped, wherever that is, the program is gone: what it had is taken back, and
/// another one can come.
pub struct Line<'s> {
    sessions: &'s Sessions,
    place: &'s Place,
    id: SessionId,
}

/// A number that nobody can guess. None when the part that makes them does not answer.
async fn chance<const SIZE: usize>(random: &Random) -> Option<[u8; SIZE]> {
    let mut chance = [0; SIZE];
    for _ in 0..TRIES {
        if random.fill(&mut chance).await.is_ok() {
            return Some(chance);
        }
        Timer::after(TRIES_AGAIN).await;
    }
    None
}

impl Sessions {
    /// With the programs that were let in before. `boot` is another number each time that the device starts. None when the
    /// arena has no room for it, so whoever starts the device makes it first.
    #[inline(never)]
    pub fn new(arena: &'static Arena, parts: Parts, boot: u32) -> Option<Self> {
        let block = arena.block(Layout::new::<Memory>())?;
        let memory = block.start().cast::<Memory>();
        // It never goes back.
        mem::forget(block);
        // SAFETY: the block is as large as this and lies as it has to, nobody else ever has it, and all of this may be
        // anything until it is written.
        let Memory { room, messages } = unsafe { &mut *memory.as_ptr() };
        // SAFETY: nothing in it is ever read before it is written, as `Link::new` says.
        let room = unsafe { room.assume_init_mut() };
        let mut kept = [0; Known::LONGEST];
        let length = parts.store.read(&PROGRAMS, &mut kept);
        let known = Known::read(length.map(|length| &kept[..length]));
        let mut link = Link::new(room, AREAS, known.pairings(), boot);
        link.card_changed(has_card(parts.files));
        Some(Self {
            parts,
            link: RefCell::new(link),
            messages: Cell::new(Some(messages.write(Messages::new()))),
            known: RefCell::new(known),
            token: Cell::new(None),
            lines: [const { Place::new() }; AT_ONCE],
            news: Signal::new(),
            work: Signal::new(),
            keeps: Signal::new(),
            is_unkept: Cell::new(false),
            waiting: RefCell::new(MultiWakerRegistration::new()),
        })
    }

    /// Somebody connected. None when there is no room for one more, or when the device is locked.
    pub fn open(&self, way: ActorWay) -> Option<Line<'_>> {
        let id = self.link.borrow_mut().open(way, Manners { asks: true, works_locked: false })?;
        let Some(place) = self.lines.iter().find(|place| place.session.get().is_none()) else {
            self.link.borrow_mut().close(id);
            return None;
        };
        place.is_over.set(false);
        place.session.set(Some(id));
        self.news.signal(());
        Some(Line { sessions: self, place, id })
    }

    /// Somebody else can be at the other end, such as when the cable was out.
    pub fn ask_again(&self, way: ActorWay) {
        self.link.borrow_mut().ask_again(way);
        self.news.signal(());
    }

    /// Whoever has the shell looks at what else is new, such as a question of the command line.
    pub fn is_new(&self) {
        self.news.signal(());
    }

    /// The program that Back would stop.
    pub fn acting(&self) -> Option<Who> {
        self.link.borrow().acting()
    }

    /// Waits until there is something for [`Host::turn`].
    pub async fn changed(&self) {
        let (at, wants_picture) = {
            let link = self.link.borrow();
            (link.wakes_at(), link.wants_picture())
        };
        let time = async {
            match at {
                // A tick is no whole part of a millisecond.
                Some(at) => Timer::at(Instant::from_millis(at) + Duration::from_ticks(1)).await,
                None => pending().await,
            }
        };
        // Nobody can look at a picture while it goes out.
        let picture = async {
            match wants_picture {
                true => display::is_free().await,
                false => pending().await,
            }
        };
        select3(self.news.wait(), time, picture).await;
    }

    /// Turns off or starts again, when a program asked for that. Whoever carries the bytes of a [`Line`] calls it once the
    /// other side has all of them.
    pub async fn end(&self) {
        let Some(end) = self.parts.own.take_end() else { return };
        let next = match end {
            End::Off => Next::Off,
            End::Dfu => Next::Bootloader,
            // Without a package on the card there is nothing to install, and it starts as always.
            End::Update if self.parts.files.keeper().files().await.stat(POINTER).await.is_ok() => Next::Updater,
            End::Restart | End::Update | End::FactoryReset => Next::Again,
        };
        // The card stays as it is, as with upstream.
        let settings = if end == End::FactoryReset { Settings::Erased(None) } else { Settings::Kept };
        ending::ask(whole::End { next, settings });
    }

    /// Does what waits for the card or for the flash, for as long as the device is on. Only once.
    pub async fn run(&self) -> ! {
        let messages = defmt::unwrap!(self.messages.take());
        join3(self.answer(messages), self.follow_the_card(), self.keep()).await.0
    }

    /// The old messages. Between two pieces of a long one the others have their turn.
    async fn answer(&self, messages: &mut Messages<AT_ONCE>) -> ! {
        let Parts { own, files, .. } = self.parts;
        let (mut own, mut files) = (Asked(own), files);
        loop {
            yield_now().await;
            let round = messages.work(&self.link, &mut own, &mut files).await;
            if round.has_moved || own.0.is_ending() {
                self.lines.iter().for_each(Place::stir);
                self.news.signal(());
            }
            if !round.goes_on {
                self.work.wait().await;
            }
        }
    }

    async fn follow_the_card(&self) -> ! {
        let mut listener = defmt::unwrap!(self.parts.files.keeper().listen());
        loop {
            listener.next().await;
            self.parts.files.touch();
            self.link.borrow_mut().card_changed(has_card(self.parts.files));
            self.news.signal(());
        }
    }

    /// Keeps who was let in, and always has a secret for the next one.
    async fn keep(&self) -> ! {
        loop {
            let token = self.token.take();
            let has_none = token.is_none();
            self.token.set(token);
            if has_none {
                // Without chance nobody is let in: a secret that somebody can guess is worse than none.
                match chance(self.parts.random).await {
                    Some(token) => {
                        self.token.set(Some(token));
                        self.news.signal(());
                    }
                    None => log::say!(Level::Error, "link", "there is no chance, so nobody is let in"),
                }
                continue;
            }
            if self.is_unkept.replace(false) {
                let bytes = self.known.borrow_mut().write();
                if let Err(why) = self.parts.store.keep(&PROGRAMS, &bytes) {
                    log::say!(Level::Error, "link", "who was let in is not kept: {why:?}");
                    self.is_unkept.set(true);
                    select(self.keeps.wait(), Timer::after(KEEPS_AGAIN)).await;
                }
                continue;
            }
            self.keeps.wait().await;
        }
    }

    /// After anything that whoever has the shell did with the link.
    fn went_on(&self) {
        {
            let link = self.link.borrow();
            if self.known.borrow_mut().follow(&link, calendar::now()) {
                self.is_unkept.set(true);
                self.keeps.signal(());
            }
        }
        self.waiting.borrow_mut().wake();
        self.lines.iter().for_each(Place::stir);
        self.work.signal(());
    }
}

fn has_card(files: &Files) -> bool {
    matches!(files.keeper().state(), State::Ready { .. })
}

impl Line<'_> {
    /// Takes some of the bytes that came, and says how many, at least one of them. It waits while the program asks for more
    /// than the device can do. One that is dropped here took nothing.
    pub async fn feed(&self, bytes: &[u8]) -> usize {
        loop {
            let count = self.sessions.link.borrow_mut().feed(self.id, bytes);
            if count > 0 {
                self.sessions.news.signal(());
            }
            if count > 0 || bytes.is_empty() {
                return count;
            }
            self.place.has_room.wait().await;
        }
    }

    /// Gives what is to be sent, and waits for it. None when nothing more comes: the program ended this, or the device turns
    /// off or starts again. One that is dropped here gave nothing.
    pub async fn take(&self, room: &mut [u8]) -> Option<usize> {
        loop {
            let count = self.sessions.link.borrow_mut().take(self.id, room);
            if count > 0 {
                // There is room for more now.
                self.sessions.news.signal(());
                self.sessions.work.signal(());
                return Some(count);
            }
            if self.place.is_over.get() || self.sessions.parts.own.is_ending() {
                return None;
            }
            self.place.has_more.wait().await;
        }
    }

    /// Who it is, once it said so and was let in.
    pub fn program(&self) -> Option<Program> {
        self.sessions.link.borrow().program(self.id)
    }
}

impl Drop for Line<'_> {
    fn drop(&mut self) {
        self.sessions.link.borrow_mut().close(self.id);
        self.place.session.set(None);
        self.sessions.news.signal(());
        self.sessions.work.signal(());
    }
}

/// The programs, for whoever has the shell. All that goes to the shell or comes from it goes through here, as it says what
/// the programs hear of it.
pub struct Host<A: App> {
    programs: Programs<A>,
    here: Here,
}

struct Here {
    sessions: &'static Sessions,
    console: &'static Console,
    links: &'static dyn Links,
    ringer: Ringer,
    /// How the device is held.
    turn: Turn,
}

impl<A: App> Host<A> {
    /// `links` is everybody, and the programs in it are those of `sessions`. `alarm` is the screen that rings.
    pub const fn new(
        sessions: &'static Sessions,
        console: &'static Console,
        links: &'static dyn Links,
        alarm: &'static dyn Guest,
    ) -> Self {
        let ringer = Ringer::new(alarm);
        Self { programs: Programs::new(), here: Here { sessions, console, links, ringer, turn: Turn::Landscape } }
    }

    /// The only one of this device, for whoever ticks the shell: see [`Ringer::tick`].
    pub const fn ringer(&mut self) -> &mut Ringer {
        &mut self.here.ringer
    }

    /// Does what the programs want by now. `colors` are for whoever mirrors the display, as in [`mirror`].
    pub fn turn(&mut self, shell: &mut Shell<A>, colors: (u32, u32)) {
        self.here.turn = shell.settings.turn;
        let sessions = self.here.sessions;
        let goes_on = {
            let link = &mut *sessions.link.borrow_mut();
            let goes_on = self.programs.turn(millis(), link, shell, &mut self.here);
            mirror(link, &self.here, colors);
            goes_on
        };
        sessions.went_on();
        if goes_on {
            sessions.news.signal(());
        }
    }

    /// The person pressed Back. The shell hears it here, and gives the end of the press to [`Shell::up`] as for any key. It
    /// is the program that was stopped, if one was. `now` is the time that the shell hears with the next [`Shell::tick`]. With
    /// a later one here the key would be down since after that, and to the shell that is for ever, so it would count as held.
    pub fn back(&mut self, shell: &mut Shell<A>, now: Instant) -> Option<Who> {
        let sessions = self.here.sessions;
        let who = self.programs.back(now.as_millis(), &mut sessions.link.borrow_mut(), shell, &mut self.here);
        sessions.went_on();
        sessions.news.signal(());
        who
    }

    /// See [`Programs::order`].
    pub fn order(&mut self, shell: &mut Shell<A>) -> Option<Order<A::Work>> {
        self.programs.order(millis(), &mut self.here.sessions.link.borrow_mut(), shell)
    }

    /// See [`Programs::number_beside`].
    pub fn number_beside(&mut self) -> u32 {
        self.programs.number_beside()
    }

    /// See [`Programs::tell`].
    pub fn tell(&mut self, number: u32, told: Told<A::Found>, shell: &mut Shell<A>) {
        let sessions = self.here.sessions;
        self.programs.tell(number, told, millis(), &mut sessions.link.borrow_mut(), shell);
        sessions.news.signal(());
    }

    /// There is a new picture on the display.
    pub fn drawn(&mut self, shell: &mut Shell<A>) {
        let link = &mut *self.here.sessions.link.borrow_mut();
        self.programs.drawn(link, shell);
        if link.is_followed() || link.is_watched() {
            self.here.sessions.news.signal(());
        }
    }
}

impl World for Here {
    fn status(&self) -> StatusResult<'_> {
        let battery = power::known().battery;
        StatusResult {
            firmware: NAME,
            version: VERSION,
            battery_percent: battery.map_or(0, |(now, _)| now.level.into()),
            is_charging: battery.is_some_and(|(_, does)| does == Use::Charging),
            has_card: has_card(self.sessions.parts.files),
            ..StatusResult::default()
        }
    }

    fn token(&mut self) -> Option<Token> {
        let token = self.sessions.token.take();
        self.sessions.keeps.signal(());
        token
    }

    fn now(&self) -> Stamp {
        calendar::now()
    }

    fn links(&self) -> &dyn Links {
        self.links
    }

    fn old(&mut self, _: Ticket, asked: &HeardMainContent<'_>, _: bool) -> Taken {
        if Messages::<AT_ONCE>::takes(asked) { Taken::Kept } else { Taken::Not }
    }

    /// Whoever does it asks the link whether somebody still waits.
    fn abandon(&mut self, _: Ticket) {}

    fn release(&mut self, key: InputKey) {
        self.sessions.parts.own.release(key);
    }

    fn picture(&self, give: &mut dyn FnMut(&[u8; PICTURE], Turn)) {
        display::look(|picture| give(picture, self.turn));
    }

    fn reset(&mut self) {
        self.sessions.parts.own.end(End::FactoryReset);
        // Whoever carries the bytes looks whether the device ends.
        self.sessions.lines.iter().for_each(Place::stir);
    }

    fn close(&mut self, session: SessionId) {
        if let Some(place) = self.sessions.lines.iter().find(|place| place.session.get() == Some(session)) {
            place.is_over.set(true);
        }
    }

    fn ringer(&mut self) -> &mut Ringer {
        &mut self.ringer
    }

    fn typist(&self) -> Typist {
        self.console.typist()
    }

    fn allow_typist(&mut self, is_allowed: bool) {
        self.console.allow(is_allowed);
    }

    fn stop_typist(&mut self) {
        self.console.stop();
    }
}

impl links::Programs for Sessions {
    fn program(&self, at: usize) -> Option<Peer> {
        self.known.borrow().peer(at)
    }

    fn at_the_cable(&self) -> Option<Peer> {
        self.known.borrow().at_the_cable(calendar::now())
    }

    fn changes(&self, cx: &Context<'_>) -> u32 {
        self.waiting.borrow_mut().register(cx.waker());
        self.known.borrow().changes()
    }

    fn ask_again(&self) {
        for way in [ActorWay::Usb, ActorWay::Bluetooth, ActorWay::Header] {
            Self::ask_again(self, way);
        }
    }

    fn poll_deed(&self, _: &mut Context<'_>, of: Option<&str>, at: usize, show: &mut dyn FnMut(Deed)) -> Poll<usize> {
        let link = self.link.borrow();
        let deeds = || link.history(0).filter(|entry| of.is_none_or(|name| entry.who.program.as_str() == name));
        let count = deeds().count();
        // The last one is first, and a deed that was done again is as new as that.
        if let Some(entry) = count.checked_sub(at + 1).and_then(|at| deeds().nth(at)) {
            let since = millis().saturating_sub(entry.at) / 1000;
            let now = days::seconds(calendar::now()).unwrap_or_default();
            show(Deed {
                who: Text::of(entry.who.program.as_str()),
                operation: Text::of(entry.operation),
                target: Text::of(entry.target.as_str()),
                times: entry.times,
                at: days::at(now.saturating_sub(since as u32)),
                state: match entry.problem {
                    ProblemCode::None if link.goes_on(entry) => DeedState::GoesOn,
                    ProblemCode::None => DeedState::Done,
                    ProblemCode::Stopped | ProblemCode::StoppedByPerson => DeedState::Stopped,
                    _ => DeedState::Failed,
                },
            });
        }
        Poll::Ready(count)
    }

    fn poll_forget(&self, _: &mut Context<'_>, which: Which) -> Poll<Result<(), LinkTrouble>> {
        let id = if let Which::One(id) = which { Some(id) } else { None };
        let was_there = self.known.borrow().forget(&mut self.link.borrow_mut(), id);
        self.went_on();
        self.news.signal(());
        Poll::Ready(if was_there { Ok(()) } else { Err(LinkTrouble::NotFound) })
    }

    fn poll_free(&self, cx: &mut Context<'_>, who: &str) -> Poll<Result<(), LinkTrouble>> {
        let link = &mut *self.link.borrow_mut();
        let is_who = |program: Program| program.as_str() == who;
        if link.acting().is_some_and(|acting| is_who(acting.program)) && link.stop(millis()) {
            self.news.signal(());
        }
        if link.has_job(who) {
            self.waiting.borrow_mut().register(cx.waker());
            return Poll::Pending;
        }
        let is_known = link.pairings().iter().flatten().any(|pairing| is_who(pairing.program));
        Poll::Ready(if is_known { Ok(()) } else { Err(LinkTrouble::NotFound) })
    }
}

fn millis() -> u64 {
    Instant::now().as_millis()
}
