// SPDX-License-Identifier: GPL-3.0-only

//! Runs the app from the card that is open: its memory, its cage, and what it has of the device. What it may do and when
//! it hears of what is decided in `oxiflipper_sandbox`, and the shell comes to it through [`Door`].
//!
//! An app has no radio and no pin yet. What brings them is in [`Seldom`]. They go back when [`Host`] drops what the app had,
//! however it ended.

use core::{
    cell::{Cell, RefCell, RefMut},
    convert::Infallible,
    future::Future,
    ptr::NonNull,
    sync::atomic::Ordering::Relaxed,
};

use embassy_executor::Spawner;
use embassy_futures::select::{Either, Either4, select, select4};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_calls::LONGEST_NAME;
use oxiflipper_design::{Line, Turn};
use oxiflipper_kit::{
    BEATS, Battery, BatteryDetails, Block, Crypt, DateTime, Deed, Device, Fact, Glow, Hours, Language, LogLevel,
    Modules, Naming, NoKey, NoRandom, Order, Rgb, Units, bluetooth::Name,
};
use oxiflipper_parts::identity::Serial;
use oxiflipper_ports::{
    Clock, Keys, Store,
    mods::{Answer, Next, Refusal, Trouble},
};
use oxiflipper_sandbox::{
    Allowed, Bell, Counters, Door, Drawer, Errand, Facts, Folder, Guest, Keeper, Listing, Machine, Numbers, Opening,
    Screen, Slots, Sorter, Tally, Visit, Window, World, apart, run,
};
use oxiflipper_services::{battery::Reading, glow, log::Level};

use super::seldom::Seldom;
use crate::{
    arena::Arena,
    cage::{Cage, Seat},
    calendar, feedback,
    held::Held,
    kept::Kept,
    light::{self, NO_GUEST},
    log,
    ports::{
        app_secrets::AppSecrets,
        files::OwnDesk,
        mods::{Shelves, shelves},
    },
    power,
    shared::{Motor, Shared},
    turns::Turns,
    voice::Voice,
};

/// What others know, and an app hears.
pub struct Around {
    pub likes: &'static dyn Fn() -> Likes,
    pub battery: &'static dyn Fn() -> Battery,
    /// Tells the dolphin what the person did in the app.
    pub did: &'static dyn Fn(Deed),
    pub serial: Serial,
    pub seldom: Seldom,
}

/// What an app locks with.
#[derive(Clone, Copy)]
pub struct Locks {
    pub secrets: &'static AppSecrets,
    /// Inside the chip, for files from Momentum.
    pub slots: Keys<'static>,
}

/// What the person chose, that an app needs to know.
#[derive(Clone, Copy)]
pub struct Likes {
    pub language: Language,
    pub turn: Turn,
    pub hours: Hours,
    pub order: Order,
    pub units: Units,
    /// What the device is called.
    pub name: Name<LONGEST_NAME>,
    pub naming: Naming,
    /// Where the boards on the header are.
    pub modules: Modules,
}

/// Where the one app is that can be open. A reference to it is the [`Door`] for the shell, too.
///
/// With `pub`, the compiler takes it for part of the interface of a crate, and all of [`Shared`] with it. Then it no longer
/// says what nobody uses.
pub(crate) struct Host {
    arena: &'static Arena,
    shared: &'static Shared,
    seat: Mutex<NoopRawMutex, Seat>,
    around: Around,
    locks: Locks,
    visit: Cell<Option<NonNull<Visit<'static>>>>,
    folder: RefCell<Option<Kept<Folder>>>,
    bell: Bell,
}

impl Host {
    pub const fn new(arena: &'static Arena, shared: &'static Shared, seat: Seat, around: Around, locks: Locks) -> Self {
        Self {
            arena,
            shared,
            seat: Mutex::new(seat),
            around,
            locks,
            visit: Cell::new(None),
            folder: RefCell::new(None),
            bell: Bell::new(),
        }
    }

    /// The app in memory, with nothing of it run yet.
    async fn cage<'s>(&self, seat: &'s mut Seat, opening: &Opening<'_>) -> Result<Cage<'s>, Trouble> {
        let mut block = self.arena.block(opening.memory()).ok_or(TOO_BIG)?;
        let base = block.start().addr().get() as u32;
        let placed = opening.load(block.bytes(), base).await?;
        Cage::new(seat, block, &placed).ok_or(Trouble::Refused(Refusal::Damaged))
    }

    /// Comes back when the app did something. [`catch_up`](oxiflipper_sandbox::catch_up) then takes it to the shell.
    pub async fn did(&self) {
        self.bell.rung().await;
    }
}

/// Answers all who ask for mods from here on, with the desk of what is open. `secret` seals the list of what they may do: it
/// is [`AppSecrets::list_key`], which is new after everything on the device was erased, so a list from before does not count.
/// Nor does one that is older than `store` knows of.
pub fn start(
    tasks: Spawner,
    host: &'static Host,
    desk: OwnDesk,
    clock: &'static dyn Clock,
    store: &'static dyn Store,
    secret: [u8; 32],
) -> Shelves {
    let (shelves, counters) = shelves();
    tasks.spawn(defmt::unwrap!(keep(counters, host, desk, clock, store, secret)));
    shelves
}

#[embassy_executor::task]
async fn keep(
    counters: &'static Counters,
    host: &'static Host,
    desk: OwnDesk,
    clock: &'static dyn Clock,
    store: &'static dyn Store,
    secret: [u8; 32],
) {
    let mut desk = desk;
    let mut keeper = Keeper::new(counters, desk.card(), clock, Tally::open(store, secret), host);
    loop {
        counters.wanted().await;
        match Kept::new(host.arena, || keeper.serve()) {
            Some(mut work) => work.pinned().await,
            None => counters.refuse(),
        }
    }
}

impl Door for &'static Host {
    fn with<T>(&self, act: impl FnOnce(&Visit<'_>) -> T) -> Option<T> {
        // SAFETY: `Opened` takes it away before the visit ends, and that is in a task, which cannot go on during this.
        self.visit.get().map(|visit| act(unsafe { visit.as_ref() }))
    }
}

impl Drawer for Host {
    fn open(&self) -> Option<RefMut<'_, Folder>> {
        let mut folder = self.folder.borrow_mut();
        if folder.is_none() {
            *folder = Kept::new(self.arena, || Folder::EMPTY);
        }
        RefMut::filter_map(folder, |folder| folder.as_deref_mut()).ok()
    }

    fn inside(&self) -> Option<RefMut<'_, Folder>> {
        RefMut::filter_map(self.folder.borrow_mut(), |folder| folder.as_deref_mut()).ok()
    }

    fn close(&self) {
        self.folder.take();
    }
}

/// The app can be seen until this is dropped, which it is before anything that the app had.
struct Opened(&'static Host);

impl Opened {
    fn new(host: &'static Host, visit: &Kept<Visit<'static>>) -> Self {
        host.shared.has_open_app.store(true, Relaxed);
        host.visit.set(Some(visit.place()));
        Self(host)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.0.visit.set(None);
        // It could still be asking.
        self.0.close();
        self.0.bell.ring();
        self.0.shared.has_open_app.store(false, Relaxed);
        light::lend(NO_GUEST);
    }
}

const TOO_BIG: Trouble = Trouble::Refused(Refusal::TooBig);

impl Machine for &'static Host {
    type Room<'a> = Kept<Sorter>;

    fn room(&self) -> Option<Kept<Sorter>> {
        Kept::new(self.arena, || Sorter::EMPTY)
    }

    async fn within<F: Future>(&self, make: impl FnOnce() -> F) -> Option<F::Output> {
        let mut work = Kept::new(self.arena, make)?;
        Some(work.pinned().await)
    }

    fn list(&self, listing: Listing<'_>) -> impl Future<Output = Option<Result<u16, Trouble>>> {
        self.around.seldom.list(listing)
    }

    fn errand(&self, errand: Errand<'_>) -> impl Future<Output = Option<Result<Answer, Trouble>>> {
        self.around.seldom.errand(errand)
    }

    fn language(&self) -> Language {
        (self.around.likes)().language
    }

    fn time(&self) -> u32 {
        time()
    }

    async fn run(&self, opening: Opening<'_>) -> Result<Option<Next>, Trouble> {
        let host = *self;
        let mut seat = host.seat.lock().await;
        let cage = host.cage(&mut seat, &opening).await?;
        let mut seed = [0; 32];
        // Without the noise of the chip a game goes on, with numbers that somebody could guess, and a key is not made.
        let mut numbers = host.shared.random.fill(&mut seed).await.is_ok().then(|| Numbers::new(seed));
        let mut start = time().to_le_bytes();
        if let Some(numbers) = &mut numbers {
            numbers.fill(&mut start);
        }
        let Likes { language, turn, .. } = (host.around.likes)();
        let (id, allowed, rights) = (opening.id(), opening.allowed(), opening.rights());
        let visit = Kept::new(host.arena, || Visit::new(&host.bell, host, language, turn, rights)).ok_or(TOO_BIG)?;
        let voice = Kept::new(host.arena, || Voice::new(host.arena)).ok_or(TOO_BIG)?;
        let body = Body::new(host);
        let hands = Hands { around: &host.around, body: &body, numbers, id, locks: host.locks, allowed };
        let home = opening.home()?;
        let mut guest =
            Kept::new(host.arena, || Guest::new(cage, home, &*voice, hands, visit.screen(), visit.window()))
                .ok_or(TOO_BIG)?;
        let _opened = Opened::new(host, &visit);
        let world = Outside { around: &host.around, voice: &voice, body: &body };
        let app = apart(|| run(&mut guest, &visit, &world, opening.file(), u32::from_le_bytes(start)));
        let app = select(app, calendar::when_set(|| visit.clock_set()));
        // They are there before the app says its first word.
        let drivers = select(host.around.seldom.serve(id, visit.window()), voice.run(&host.shared.speaker));
        match select4(drivers, app, body.blink(), body.vibrate()).await {
            Either4::Second(Either::First(Ok(next))) => {
                Ok(next.map(|next| Next { file: next.file, comes_back: next.comes_back }))
            }
            Either4::Second(Either::First(Err(end))) => {
                log::say!(Level::Warning, "mods", "{id} ended by itself: {end:?}");
                Err(Trouble::Refused(Refusal::Broke))
            }
            Either4::Second(Either::Second(never))
            | Either4::First(Either::First(never) | Either::Second(never))
            | Either4::Third(never)
            | Either4::Fourth(never) => match never {},
        }
    }

    /// Nobody plays, shines or shakes for it, because none of that is started here.
    async fn explain(&self, opening: Opening<'_>, facts: &mut Facts) -> Result<(), Trouble> {
        let host = *self;
        let Some(file) = opening.file() else { return Ok(()) };
        let mut seat = host.seat.lock().await;
        let cage = host.cage(&mut seat, &opening).await?;
        let mut seed = [0; 32];
        let numbers = host.shared.random.fill(&mut seed).await.is_ok().then(|| Numbers::new(seed));
        let screen = Kept::new(host.arena, Screen::new).ok_or(TOO_BIG)?;
        let window = Kept::new(host.arena, Window::shut).ok_or(TOO_BIG)?;
        let (voice, body) = (Kept::new(host.arena, || Voice::new(host.arena)).ok_or(TOO_BIG)?, Body::new(host));
        let (id, allowed) = (opening.id(), opening.allowed());
        let hands = Hands { around: &host.around, body: &body, numbers, id, locks: host.locks, allowed };
        let home = opening.home()?;
        // Of the same type as the one that is open, or the flash has all of it twice.
        let mut guest =
            Kept::new(host.arena, || Guest::new(cage, home, &*voice, hands, &screen, &window)).ok_or(TOO_BIG)?;
        let Likes { language, turn, .. } = (host.around.likes)();
        let now = Outside { around: &host.around, voice: &voice, body: &body }.now(language, turn);
        let mut hear = |fact: oxiflipper_design::Fact<'_>| facts.add(fact);
        let end = apart(|| guest.explain(now, file, &mut hear)).await;
        end.map_err(|end| {
            log::say!(Level::Warning, "mods", "{id} explains nothing: {end:?}");
            Trouble::Refused(Refusal::Broke)
        })
    }
}

/// The clock of the shell.
fn time() -> u32 {
    Instant::now().as_millis() as u32
}

struct Outside<'a> {
    around: &'a Around,
    voice: &'a Voice,
    body: &'a Body,
}

impl World for Outside<'_> {
    fn time(&self) -> u32 {
        time()
    }

    fn clock(&self) -> oxiflipper_kit::Clock {
        let Likes { hours, order, .. } = (self.around.likes)();
        let now = calendar::now();
        let date = [now.year, now.month.into(), now.day.into()];
        let time = DateTime::new(date, [now.hour, now.minute, now.second]);
        oxiflipper_kit::Clock { time: time.unwrap_or(DateTime::from_seconds(0)), millisecond: 0, hours, order }
    }

    fn battery(&self) -> Battery {
        (self.around.battery)()
    }

    fn units(&self) -> Units {
        (self.around.likes)().units
    }

    fn name(&self) -> Name<LONGEST_NAME> {
        (self.around.likes)().name
    }

    fn naming(&self) -> Naming {
        (self.around.likes)().naming
    }

    fn until(&self, moment: u32) -> impl Future<Output = ()> {
        let left = moment.wrapping_sub(time()) as i32;
        Timer::after_millis(left.max(0) as u64)
    }

    fn hungry(&self) -> impl Future<Output = u32> {
        self.voice.hungry()
    }

    fn feed(&self, stream: u32, samples: &[i16]) {
        self.voice.feed(stream, samples);
    }

    fn lend(&self, is_on: bool) {
        self.voice.set_on(is_on);
        self.body.set_on(is_on);
    }

    fn felt(&self) {
        self.body.shake(&[FELT]);
    }
}

/// How long a key is felt that did something, in milliseconds.
const FELT: u16 = 50;

/// The light, the motor and the light of the display, as an app has them. What it did for a moment is over when something
/// covers it, and what it set is there again after that.
struct Body {
    motor: &'static Turns<Motor>,
    did: &'static dyn Fn(Deed),
    is_on: Cell<bool>,
    glow: Cell<Option<Glow>>,
    /// In percent.
    backlight: Cell<Option<u8>>,
    /// A color over the glow, and until when.
    flash: Cell<Option<(Rgb, Instant)>>,
    flashes: Signal<NoopRawMutex, ()>,
    beats: Cell<([u16; BEATS], usize)>,
    shakes: Signal<NoopRawMutex, ()>,
    no_charging: Cell<Option<Held>>,
}

impl Body {
    fn new(host: &'static Host) -> Self {
        Self {
            motor: &host.shared.motor,
            did: host.around.did,
            is_on: Cell::new(false),
            glow: Cell::new(None),
            backlight: Cell::new(None),
            flash: Cell::new(None),
            flashes: Signal::new(),
            beats: Cell::new(([0; BEATS], 0)),
            shakes: Signal::new(),
            no_charging: Cell::new(None),
        }
    }

    fn set_on(&self, is_on: bool) {
        self.is_on.set(is_on);
        if !is_on {
            self.flash.set(None);
            self.shake(&[]);
        }
        self.show();
    }

    fn show(&self) {
        let is_on = self.is_on.get();
        let glow = self.glow.get().filter(|_| is_on);
        let holds_charge = glow.is_some_and(|glow| glow.holds_charge);
        let held = self.no_charging.take().filter(|_| holds_charge);
        self.no_charging.set(held.or_else(|| holds_charge.then(power::pause_charging)));
        let flash = self.flash.get().map(|(color, _)| color);
        let color = flash.or(glow.map(|glow| glow.color));
        light::lend(glow::Guest {
            color: color.map(|Rgb { red, green, blue }| [red, green, blue].into()),
            display: self.backlight.get().filter(|_| is_on).map(|percent| (u16::from(percent) * 255 / 100) as u8),
            is_alone: false,
            blinks: false,
        });
    }

    fn shake(&self, beats: &[u16]) -> usize {
        let count = beats.len().min(BEATS);
        let mut all = [0; BEATS];
        all[..count].copy_from_slice(&beats[..count]);
        self.beats.set((all, count));
        self.shakes.signal(());
        count
    }

    /// Ends what the light shows for a moment.
    async fn blink(&self) -> Infallible {
        loop {
            match self.flash.get() {
                Some((_, end)) if end <= Instant::now() => {
                    self.flash.set(None);
                    self.show();
                }
                Some((_, end)) => _ = select(self.flashes.wait(), Timer::at(end)).await,
                None => self.flashes.wait().await,
            }
        }
    }

    async fn vibrate(&self) -> Infallible {
        loop {
            self.shakes.wait().await;
            let (beats, count) = self.beats.get();
            // What comes meanwhile takes the place of this one.
            let other = async {
                self.shakes.wait().await;
                self.shakes.signal(());
            };
            if feedback::can_vibrate() {
                select(other, feedback::vibrate(self.motor, &beats[..count])).await;
            }
        }
    }
}

struct Hands<'a> {
    around: &'a Around,
    body: &'a Body,
    /// None when the chip gave none.
    numbers: Option<Numbers>,
    /// Who says what it writes in the log.
    id: &'a str,
    locks: Locks,
    /// Which app it is, for its key, and what it may do.
    allowed: Allowed,
}

impl Slots for Hands<'_> {
    async fn work(&mut self, slot: u8, crypt: Crypt, start: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        self.locks.slots.work(slot, crypt, start, blocks).await
    }
}

impl Device for Hands<'_> {
    fn light(&mut self, glow: Option<Glow>) {
        self.body.glow.set(glow);
        self.body.show();
    }

    fn blink(&mut self, color: Rgb, milliseconds: u16) {
        if self.body.is_on.get() {
            self.body.flash.set(Some((color, Instant::now() + Duration::from_millis(milliseconds.into()))));
            self.body.flashes.signal(());
            self.body.show();
        }
    }

    fn vibrate(&mut self, beats: &[u16]) -> usize {
        if self.body.is_on.get() { self.body.shake(beats) } else { 0 }
    }

    fn backlight(&mut self, percent: Option<u8>) {
        self.body.backlight.set(percent.map(|percent| percent.min(100)));
        self.body.show();
    }

    fn random_bytes(&mut self, into: &mut [u8]) -> Result<(), NoRandom> {
        self.numbers.as_mut().ok_or(NoRandom)?.fill(into);
        Ok(())
    }

    fn did(&mut self, deed: Deed) {
        (self.body.did)(deed);
    }

    fn own_key(&mut self) -> Result<[u8; 32], NoKey> {
        self.locks.secrets.own_key(&self.allowed)
    }

    fn fact(&mut self, fact: Fact) -> Option<Line> {
        if fact.right().is_some_and(|right| !self.allowed.rights().has(right)) {
            return None;
        }
        Some(match fact {
            Fact::Firmware => Line::of("Oxiflipper"),
            Fact::Version => Line::of(env!("CARGO_PKG_VERSION")),
            Fact::Chip => Line::from_format(format_args!("{}", self.around.serial)),
        })
    }

    fn battery_details(&mut self) -> Option<BatteryDetails> {
        let (reading, _) = power::known().battery?;
        let Reading { millivolts, milliamperes, temperature, left, fits, health, .. } = reading;
        Some(BatteryDetails { millivolts, milliamperes, temperature, left, fits, health })
    }

    fn modules(&mut self) -> Modules {
        (self.around.likes)().modules
    }

    fn log_level(&mut self) -> Option<LogLevel> {
        const ALL: [LogLevel; 5] =
            [LogLevel::Trace, LogLevel::Debug, LogLevel::Info, LogLevel::Warning, LogLevel::Error];
        ALL.into_iter().find(|most| log::takes(level(*most)))
    }

    fn log(&mut self, most: LogLevel, text: &str) {
        log::push(level(most), self.id, format_args!("{text}"));
    }

    fn micros(&mut self) -> u32 {
        Instant::now().as_micros() as u32
    }
}

fn level(level: LogLevel) -> Level {
    match level {
        LogLevel::Error => Level::Error,
        LogLevel::Warning => Level::Warning,
        LogLevel::Info => Level::Info,
        LogLevel::Debug => Level::Debug,
        LogLevel::Trace => Level::Trace,
    }
}
