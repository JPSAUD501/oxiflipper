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
    pin::pin,
    ptr::NonNull,
    sync::atomic::Ordering::Relaxed,
    task::{Context, Poll},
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
    mods::{Next, Refusal, Trouble},
};
use oxiflipper_sandbox::{
    Allowed, Bell, Counters, Done, Door, Drawer, End, Folder, Guest, Job, Keeper, Machine, Numbers, Opening, Passage,
    Slots, Sorter, Tally, Visit, World, run,
};
use oxiflipper_services::{battery::Reading, glow, log::Level};

use super::seldom::Seldom;
use crate::{
    arena::Arena,
    cage::{Cage, Seat},
    calendar,
    errand::Worker,
    feedback,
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
    passage: Passage,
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
            passage: Passage::new(),
        }
    }

    /// The app in memory, with nothing of it run yet. It has the start of the arena, and all that is there for it the end.
    async fn cage<'s>(&self, seat: &'s mut Seat, opening: &Opening<'_>) -> Result<Cage<'s>, Trouble> {
        let mut block = self.arena.block(opening.memory()).ok_or(TOO_BIG)?;
        let base = block.start().addr().get() as u32;
        let placed = self.around.seldom.load(opening, block.bytes(), base).await.ok_or(TOO_BIG)??;
        Cage::new(seat, block, &placed).ok_or(Trouble::Refused(Refusal::Damaged))
    }

    async fn open(&'static self, opening: &Opening<'_>) -> Result<Option<Next>, Trouble> {
        let mut seed = [0; 32];
        // Without the noise of the chip a game goes on, with numbers that somebody could guess, and a key is not made.
        let mut numbers = self.shared.random.fill(&mut seed).await.is_ok().then(|| Numbers::new(seed));
        let mut start = time().to_le_bytes();
        if let Some(numbers) = &mut numbers {
            numbers.fill(&mut start);
        }
        let mut seat = self.seat.lock().await;
        let cage = self.cage(&mut seat, opening).await?;
        let Likes { language, turn, .. } = (self.around.likes)();
        let (id, allowed) = (opening.id(), opening.allowed());
        let visit = Kept::beside(self.arena, || Visit::new(&self.bell, self, language, turn, opening.rights()));
        let visit = visit.ok_or(TOO_BIG)?;
        let voice = Kept::beside(self.arena, || Voice::new(self.arena)).ok_or(TOO_BIG)?;
        let body = Body::new(self);
        let hands = Hands { around: &self.around, body: &body, numbers, id, locks: self.locks, allowed };
        let home = opening.home()?;
        let guest = || Guest::new(cage, home, &Worker, &*voice, hands, visit.screen(), visit.window());
        let mut guest = Kept::beside(self.arena, guest).ok_or(TOO_BIG)?;
        let world = Outside { around: &self.around, voice: &voice, body: &body };
        let broke = |end: End| {
            log::say!(Level::Warning, "mods", "{id} ended by itself: {end:?}");
            Trouble::Refused(Refusal::Broke)
        };
        if let Some(file) = opening.explains() {
            // Nobody plays, shines or shakes for it, because none of that is started here.
            let facts = guest.explain(&world.now(language, turn), file).await.map_err(broke)?;
            opening.tell(facts).await;
            return Ok(None);
        }
        let _opened = Opened::new(self, &visit);
        let app = run(&mut guest, &visit, &world, opening.file(), u32::from_le_bytes(start));
        let app = select(app, calendar::when_set(|| visit.clock_set()));
        // They are there before the app says its first word.
        let drivers = select(self.around.seldom.serve(id, visit.window()), voice.run(&self.shared.speaker));
        match select4(drivers, app, body.blink(), body.vibrate()).await {
            Either4::Second(Either::First(end)) => {
                Ok(end.map_err(broke)?.map(|next| Next { file: next.file, comes_back: next.comes_back }))
            }
            Either4::Second(Either::Second(never))
            | Either4::First(Either::First(never) | Either::Second(never))
            | Either4::Third(never)
            | Either4::Fourth(never) => match never {},
        }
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
    let (shelves, counters) = shelves(host.arena);
    tasks.spawn(defmt::unwrap!(keep(counters, host, desk, clock, store, secret)));
    shelves
}

#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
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
        match Kept::beside(host.arena, || keeper.serve()) {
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

    fn passage(&self) -> Option<&Passage> {
        Some(&self.passage)
    }
}

impl Drawer for Host {
    fn open(&self) -> Option<RefMut<'_, Folder>> {
        let mut folder = self.folder.borrow_mut();
        if folder.is_none() {
            *folder = Kept::beside(self.arena, Folder::empty);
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
        Kept::beside(self.arena, || Sorter::EMPTY)
    }

    fn errand(&self, job: Job<'_>) -> impl Future<Output = Option<Result<Done, Trouble>>> {
        self.around.seldom.errand(job)
    }

    fn language(&self) -> Language {
        (self.around.likes)().language
    }

    fn time(&self) -> u32 {
        time()
    }

    async fn run(&self, opening: &Opening<'_>) -> Result<Option<Next>, Trouble> {
        // What only reads a file for the screen that is on leaves that its code.
        let lent = match opening.explains() {
            Some(_) => None,
            None => Some(self.passage.lent(&self.bell).await),
        };
        // It is only there meanwhile, or nobody else would ever have its memory.
        let end = match Kept::beside(self.arena, || self.open(opening)) {
            Some(mut work) => work.pinned().await,
            None => Err(TOO_BIG),
        };
        if let Some(lent) = lent {
            lent.back().await;
        }
        end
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

    fn poll_until(&self, cx: &mut Context<'_>, moment: u32) -> Poll<()> {
        let left = moment.wrapping_sub(time()) as i32;
        // A timer is never ready when it is asked the first time, and this one is new each time.
        if left <= 0 { Poll::Ready(()) } else { pin!(Timer::after_millis(left as u64)).poll(cx) }
    }

    fn poll_hungry(&self, cx: &mut Context<'_>) -> Poll<u32> {
        self.voice.poll_hungry(cx)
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
