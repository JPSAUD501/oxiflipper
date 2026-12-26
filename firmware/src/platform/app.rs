// SPDX-License-Identifier: GPL-3.0-only

//! Runs the app from the card that is open: its memory, its cage, and what it has of the device. What it may do and when
//! it hears of what is decided in `oxiflipper_sandbox`, and the shell comes to it through [`Door`].
//!
//! An app has no radio and no pin yet. What brings them gives them to the app beside [`Body`]. They go back when [`Host`]
//! drops what the app had, however it ended.

use core::{
    alloc::Layout,
    cell::Cell,
    convert::Infallible,
    future::Future,
    mem::MaybeUninit,
    ops::{Deref, DerefMut},
    pin::Pin,
    ptr::NonNull,
    sync::atomic::AtomicU16,
};

use embassy_executor::Spawner;
use embassy_futures::select::{Either, Either4, select, select4};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_calls::LONGEST_NAME;
use oxiflipper_design::{Line, Turn};
use oxiflipper_kit::{
    BEATS, Battery, BatteryDetails, DateTime, Deed, Device, Fact, Glow, Hours, Language, LogLevel, Modules, Naming,
    NoRandom, Order, Rgb, Rights, Units, bluetooth::Name,
};
use oxiflipper_parts::identity::Serial;
use oxiflipper_ports::{
    Clock, Store,
    mods::{Next, Refusal, Trouble},
};
use oxiflipper_sandbox::{
    Bell, Counters, Door, Facts, Guest, Keeper, Machine, Numbers, Opening, Screen, Sorter, Vault, Visit, World, apart,
    run,
};
use oxiflipper_services::{battery::Reading, colors, glow, log::Level};

use crate::{
    arena::{Arena, Block},
    cage::{Cage, Seat},
    calendar, feedback,
    held::Held,
    light::{self, NO_GUEST},
    log,
    ports::{
        files::OwnDesk,
        mods::{Shelves, shelves},
    },
    power,
    shared::{Motor, Shared},
    turns::Turns,
    voice::{PLACES, Voice},
};

/// What others know, and an app hears.
pub struct Around {
    pub likes: &'static dyn Fn() -> Likes,
    pub battery: &'static dyn Fn() -> Battery,
    /// Tells the dolphin what the person did in the app.
    pub did: &'static dyn Fn(Deed),
    pub serial: Serial,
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
    visit: Cell<Option<NonNull<Visit<'static>>>>,
    bell: Bell,
}

impl Host {
    pub const fn new(arena: &'static Arena, shared: &'static Shared, seat: Seat, around: Around) -> Self {
        Self { arena, shared, seat: Mutex::new(seat), around, visit: Cell::new(None), bell: Bell::new() }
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

/// Answers all who ask for mods from here on, with the desk of what is open. What the person allowed is only believed as far
/// as `store` knows of it.
pub fn start(
    tasks: Spawner,
    host: &'static Host,
    desk: OwnDesk,
    clock: &'static dyn Clock,
    store: &'static dyn Store,
) -> Shelves {
    let (shelves, counters) = shelves();
    tasks.spawn(defmt::unwrap!(keep(counters, host, desk, clock, store)));
    shelves
}

#[embassy_executor::task]
async fn keep(
    counters: &'static Counters,
    host: &'static Host,
    desk: OwnDesk,
    clock: &'static dyn Clock,
    store: &'static dyn Store,
) {
    let mut desk = desk;
    let vault = match Vault::open(store) {
        Some(vault) => vault,
        None => Vault::new(store, secret(host).await),
    };
    let mut keeper = Keeper::new(counters, desk.card(), clock, vault, host);
    loop {
        counters.wanted().await;
        match Kept::new(host.arena, || keeper.serve()) {
            Some(mut work) => work.pinned().await,
            None => counters.refuse(),
        }
    }
}

/// Until there is a real one nobody can be told what they may, so whoever asks for mods waits.
async fn secret(host: &Host) -> [u8; 32] {
    let mut secret = [0; 32];
    while host.shared.random.fill(&mut secret).await.is_err() {
        Timer::after_secs(1).await;
    }
    secret
}

impl Door for &'static Host {
    fn with<T>(&self, act: impl FnOnce(&Visit<'_>) -> T) -> Option<T> {
        // SAFETY: `Opened` takes it away before the visit ends, and that is in a task, which cannot go on during this.
        self.visit.get().map(|visit| act(unsafe { visit.as_ref() }))
    }
}

/// The app can be seen until this is dropped, which it is before anything that the app had.
struct Opened(&'static Host);

impl Opened {
    fn new(host: &'static Host, visit: &Kept<Visit<'static>>) -> Self {
        host.visit.set(Some(visit.place));
        Self(host)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.0.visit.set(None);
        self.0.bell.ring();
        light::lend(NO_GUEST);
    }
}

/// Something in a block of the arena. It is made there, because the stack has no room for it, and never moves.
pub struct Kept<T> {
    place: NonNull<T>,
    _block: Block<'static>,
}

impl<T> Kept<T> {
    /// In a call of its own, so what it takes of the stack meanwhile is free again after it.
    #[inline(never)]
    fn new(arena: &'static Arena, make: impl FnOnce() -> T) -> Option<Self> {
        let block = arena.block(Layout::new::<T>())?;
        let mut place = block.start().cast::<MaybeUninit<T>>();
        // SAFETY: the block has the size of one, begins where one can, and is only ours.
        unsafe { place.as_mut() }.write(make());
        Some(Self { place: place.cast(), _block: block })
    }

    fn pinned(&mut self) -> Pin<&mut T> {
        // SAFETY: it stays where it is until the drop, and nobody else gets it: `DerefMut` is for what may be moved.
        unsafe { Pin::new_unchecked(self.place.as_mut()) }
    }
}

impl<T> Deref for Kept<T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: `new` made it there, and it stays until the drop.
        unsafe { self.place.as_ref() }
    }
}

impl<T: Unpin> DerefMut for Kept<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as above, and only this has it.
        unsafe { self.place.as_mut() }
    }
}

impl<T> Drop for Kept<T> {
    fn drop(&mut self) {
        // SAFETY: as above, and the block is only given back after this.
        unsafe { self.place.drop_in_place() };
    }
}

const TOO_BIG: Trouble = Trouble::Refused(Refusal::TooBig);

struct Sounds {
    voice: Voice,
    samples: [AtomicU16; PLACES],
}

impl Machine for &'static Host {
    type Room<'a> = Kept<Sorter>;

    fn room(&self) -> Option<Kept<Sorter>> {
        Kept::new(self.arena, || Sorter::EMPTY)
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
        let (mut start, mut seed) = ([0; 4], [0; 32]);
        for bytes in [&mut start[..], &mut seed] {
            host.shared.random.fill(bytes).await.map_err(|_| Trouble::Failed)?;
        }
        let Likes { language, turn, .. } = (host.around.likes)();
        let visit = Kept::new(host.arena, || Visit::new(&host.bell, language, turn)).ok_or(TOO_BIG)?;
        let sounds =
            Kept::new(host.arena, || Sounds { voice: Voice::new(), samples: [const { AtomicU16::new(0) }; PLACES] })
                .ok_or(TOO_BIG)?;
        let Sounds { voice, samples } = &*sounds;
        let body = Body::new(host);
        let (id, rights) = (opening.id(), opening.rights());
        let hands = Hands { around: &host.around, body: &body, numbers: Numbers::new(seed), id, rights };
        let home = opening.home()?;
        let mut guest =
            Kept::new(host.arena, || Guest::new(cage, home, voice, hands, visit.screen())).ok_or(TOO_BIG)?;
        let _opened = Opened::new(host, &visit);
        let world = Outside { around: &host.around, voice, body: &body };
        let app = apart(|| run(&mut guest, &visit, &world, opening.file(), u32::from_le_bytes(start)));
        let app = select(app, calendar::when_set(|| visit.clock_set()));
        match select4(app, voice.run(&host.shared.speaker, samples), body.blink(), body.vibrate()).await {
            Either4::First(Either::First(Ok(next))) => {
                Ok(next.map(|next| Next { file: next.file, comes_back: next.comes_back }))
            }
            Either4::First(Either::First(Err(end))) => {
                log::say!(Level::Warning, "mods", "{id} ended by itself: {end:?}");
                Err(Trouble::Refused(Refusal::Broke))
            }
            Either4::First(Either::Second(never)) => match never {},
            Either4::Second(never) | Either4::Third(never) | Either4::Fourth(never) => match never {},
        }
    }

    /// Nobody plays, shines or shakes for it, because none of that is started here.
    async fn explain(&self, opening: Opening<'_>, facts: &mut Facts) -> Result<(), Trouble> {
        let host = *self;
        let Some(file) = opening.file() else { return Ok(()) };
        let mut seat = host.seat.lock().await;
        let cage = host.cage(&mut seat, &opening).await?;
        let mut seed = [0; 32];
        host.shared.random.fill(&mut seed).await.map_err(|_| Trouble::Failed)?;
        let screen = Kept::new(host.arena, Screen::new).ok_or(TOO_BIG)?;
        let (voice, body) = (Kept::new(host.arena, Voice::new).ok_or(TOO_BIG)?, Body::new(host));
        let (id, rights) = (opening.id(), opening.rights());
        let hands = Hands { around: &host.around, body: &body, numbers: Numbers::new(seed), id, rights };
        let home = opening.home()?;
        let mut guest = Kept::new(host.arena, || Guest::new(cage, home, &*voice, hands, &screen)).ok_or(TOO_BIG)?;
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
            color: color.map(|Rgb { red, green, blue }| colors::Rgb { red, green, blue }),
            display: self.backlight.get().filter(|_| is_on).map(|percent| (u16::from(percent) * 255 / 100) as u8),
            is_alone: false,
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
    numbers: Numbers,
    /// Who says what it writes in the log.
    id: &'a str,
    rights: Rights,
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
        self.numbers.fill(into);
        Ok(())
    }

    fn did(&mut self, deed: Deed) {
        (self.body.did)(deed);
    }

    fn fact(&mut self, fact: Fact) -> Option<Line> {
        if fact.right().is_some_and(|right| !self.rights.has(right)) {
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
        log::push_of_app(level(most), self.id, format_args!("{text}"));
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
