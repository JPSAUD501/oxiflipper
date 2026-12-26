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
    sync::atomic::{AtomicU16, Ordering::Relaxed},
};

use embassy_executor::Spawner;
use embassy_futures::select::{Either4, select, select4};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_calls::LONGEST_NAME;
use oxiflipper_design::Turn;
use oxiflipper_kit::{
    BEATS, Battery, DateTime, Deed, Device, Glow, Hours, Language, LogLevel, Naming, NoRandom, Order, Rgb, Units,
    bluetooth::Name,
};
use oxiflipper_ports::{
    Clock,
    mods::{Refusal, Trouble},
};
use oxiflipper_sandbox::{
    Bell, Counters, Door, Guest, Keeper, Machine, Numbers, Opening, Slots, Sorter, Visit, World, apart, run,
};
use oxiflipper_services::{glow, log::Level};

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
        store::{Store, table::MODS},
    },
    power,
    random::Random,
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

    /// Comes back when the app did something. [`catch_up`](oxiflipper_sandbox::catch_up) then takes it to the shell.
    pub async fn did(&self) {
        self.bell.rung().await;
    }
}

/// What seals the list of what the mods may do. It is made once, and is new after everything on the device was erased, so
/// that a list from before does not count. None while the chip gives no random numbers. When it cannot be kept, the next
/// start has another one, and the person is asked again.
pub async fn secret(store: &Store, random: &Random) -> Option<[u8; 32]> {
    let mut secret = [0; 32];
    if store.read(&MODS, &mut secret) != Some(secret.len()) {
        random.fill(&mut secret).await.ok()?;
        _ = store.keep(&MODS, &secret);
    }
    Some(secret)
}

/// Answers all who ask for mods from here on, with the desk of what is open. `secret` is what [`Keeper::new`] says.
pub fn start(
    tasks: Spawner,
    host: &'static Host,
    desk: OwnDesk,
    clock: &'static dyn Clock,
    secret: [u8; 32],
) -> Shelves {
    let (shelves, counters) = shelves();
    tasks.spawn(defmt::unwrap!(keep(counters, host, desk, clock, secret)));
    shelves
}

#[embassy_executor::task]
async fn keep(
    counters: &'static Counters,
    host: &'static Host,
    desk: OwnDesk,
    clock: &'static dyn Clock,
    secret: [u8; 32],
) {
    let mut desk = desk;
    let mut keeper = Keeper::new(counters, desk.card(), clock, secret, host);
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

/// The app can be seen until this is dropped, which it is before anything that the app had.
struct Opened(&'static Host);

impl Opened {
    fn new(host: &'static Host, visit: &Kept<Visit<'static>>) -> Self {
        host.shared.has_open_app.store(true, Relaxed);
        host.visit.set(Some(visit.place));
        Self(host)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.0.visit.set(None);
        self.0.bell.ring();
        self.0.shared.has_open_app.store(false, Relaxed);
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

    async fn run(&self, opening: Opening<'_>) -> Result<(), Trouble> {
        const TOO_BIG: Trouble = Trouble::Refused(Refusal::TooBig);
        let host = *self;
        let mut seat = host.seat.lock().await;
        let mut block = host.arena.block(opening.memory()).ok_or(TOO_BIG)?;
        let base = block.start().addr().get() as u32;
        let placed = opening.load(block.bytes(), base).await?;
        let cage = Cage::new(&mut seat, block, &placed).ok_or(Trouble::Refused(Refusal::Damaged))?;

        let mut seed = [0; 32];
        // Without the noise of the chip a game goes on, with numbers that somebody could guess, and a key is not made.
        let mut numbers = host.shared.random.fill(&mut seed).await.is_ok().then(|| Numbers::new(seed));
        let mut start = time().to_le_bytes();
        if let Some(numbers) = &mut numbers {
            numbers.fill(&mut start);
        }
        let Likes { language, turn, .. } = (host.around.likes)();
        let visit = Kept::new(host.arena, || Visit::new(&host.bell, language, turn)).ok_or(TOO_BIG)?;
        let sounds =
            Kept::new(host.arena, || Sounds { voice: Voice::new(), samples: [const { AtomicU16::new(0) }; PLACES] })
                .ok_or(TOO_BIG)?;
        let Sounds { voice, samples } = &*sounds;
        let body = Body::new(host);
        let hands = Hands { body: &body, numbers, folder: opening.folder() };
        let home = opening.home()?;
        let mut guest =
            Kept::new(host.arena, || Guest::new(cage, home, voice, hands, visit.screen())).ok_or(TOO_BIG)?;
        let _opened = Opened::new(host, &visit);
        let world = Outside { around: &host.around, voice, body: &body };
        let app = apart(|| run(&mut guest, &visit, &world, None, u32::from_le_bytes(start)));
        match select4(app, voice.run(&host.shared.speaker, samples), body.blink(), body.vibrate()).await {
            // Nobody opens yet what the app asks for as it closes.
            Either4::First(Ok(_)) => Ok(()),
            Either4::First(Err(end)) => {
                log::say!(Level::Warning, "mods", "one ended by itself: {end:?}");
                Err(Trouble::Refused(Refusal::Broke))
            }
            Either4::Second(never) | Either4::Third(never) | Either4::Fourth(never) => match never {},
        }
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
    body: &'a Body,
    /// None when the chip gave none.
    numbers: Option<Numbers>,
    /// Who says what it writes in the log.
    folder: &'a str,
}

impl Slots for Hands<'_> {}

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

    fn log_level(&mut self) -> Option<LogLevel> {
        const ALL: [LogLevel; 5] =
            [LogLevel::Trace, LogLevel::Debug, LogLevel::Info, LogLevel::Warning, LogLevel::Error];
        ALL.into_iter().find(|most| log::takes(level(*most)))
    }

    fn log(&mut self, most: LogLevel, text: &str) {
        log::push(level(most), self.folder, format_args!("{text}"));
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
