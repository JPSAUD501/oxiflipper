// SPDX-License-Identifier: GPL-3.0-only

//! Apps from their packages that work with cards of 13.56 MHz, over the driver of the chip. `cargo apps --example
//! app_nfc_test` builds it, and scripts/app-nfc-test/run.py runs it in the emulator with one card after the other.
//!
//! Nothing is open until a key is pressed. Up opens the next one that reads a card and can be it, Right the one that is its
//! own reader, and Down the one that asks for what no app may have, which then is on trial here. In an app OK is for the
//! app, and Back first ends what it sends and then the app.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    alloc::Layout,
    mem::{self, MaybeUninit},
    pin::{Pin, pin},
    sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
};

use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::{
    join::join,
    select::{Either, Either4, select, select4},
};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Instant, Timer};
use oxiflipper_app_nfc::Desk;
use oxiflipper_calls::{Event, LONGEST_CARD};
use oxiflipper_design::{Content, Key, Line, Touch, Turn};
use oxiflipper_kit::{
    self as kit, Battery, Clock, DateTime, Deed, Glow, Hours, Language, Leaves, LogLevel, Naming, NoRandom, Note,
    Order, Rgb, Right, Rights, Sound, Units, bluetooth::Name, nfc::Frame,
};
use oxiflipper_modules::Bytes;
use oxiflipper_parts::keys::Contacts;
use oxiflipper_ports::{Files, Folder, Pool};
use oxiflipper_sandbox::{Checked, End, Guest, Home, Now, Screen, Slots, Window, load};
use oxiflipper_storage::{Error, File};

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/board.rs"]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/crash.rs"]
mod crash;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/platform"]
mod platform {
    pub mod card;
    pub mod condition;
}
#[path = "../src/ports"]
mod ports {
    pub mod app_nfc;
    pub mod clock;
    pub mod files;
    pub mod near;
    pub mod random;
}
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
#[path = "../src/random.rs"]
mod random;
#[path = "../src/restart.rs"]
mod restart;
#[path = "../src/second_core.rs"]
mod second_core;
#[path = "../src/secrets.rs"]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
mod shared;
#[path = "../src/signals/mod.rs"]
mod signals;
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use bench::Bench;
use board::Board;
use cage::{Cage, Seat};
use keys::Keys;
use ports::clock::Ticking;
use shared::Shared;
use signals::Rings;
use turns::Turns;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How many apps were open and are not any more.
    closed: AtomicU32,
    /// The longest that a task waited for its turn while an app was open, in microseconds.
    waited: AtomicU32,
    /// How large what serves an app is.
    serves: AtomicU32,
    /// The heading and the words on the screen of the app, with a line between them.
    length: AtomicU32,
    said: [AtomicU8; 96],
    /// What the app that asks for too much was found to do, and whether that is all.
    is_over: AtomicU32,
    count: AtomicU32,
    checks: [Check; 32],
}

#[repr(C)]
struct Check {
    what: [AtomicU8; 56],
    got: AtomicU32,
    wanted: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi app nfc 0001",
    closed: AtomicU32::new(0),
    waited: AtomicU32::new(0),
    serves: AtomicU32::new(0),
    length: AtomicU32::new(0),
    said: [const { AtomicU8::new(0) }; 96],
    is_over: AtomicU32::new(0),
    count: AtomicU32::new(0),
    checks: [const { Check { what: [const { AtomicU8::new(0) }; 56], got: AtomicU32::new(0), wanted: AtomicU32::new(0) } };
        32],
};

impl Report {
    fn say(&self, screen: &Screen) {
        screen.show(&mut |view| {
            let Content::Message(message) = &view.content else { return };
            let said = message.heading.bytes().chain(*b"\n").chain(message.body.bytes());
            let count = self.said.iter().zip(said).map(|(place, letter)| place.store(letter, Relaxed)).count();
            self.length.store(count as u32, Relaxed);
        });
    }

    fn check(&self, what: &str, got: u32, wanted: u32) {
        let count = self.count.load(Relaxed);
        let check = &self.checks[count as usize];
        check.what.iter().zip(what.bytes()).for_each(|(place, letter)| place.store(letter, Relaxed));
        check.got.store(got, Relaxed);
        check.wanted.store(wanted, Relaxed);
        self.count.store(count + 1, Relaxed);
    }

    fn is(&self, what: &str, holds: bool) {
        self.check(what, holds.into(), 1);
    }
}

/// The same for the app that is open now.
static WAITED: AtomicU32 = AtomicU32::new(0);

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();
static PRESSED: Signal<CriticalSectionRawMutex, Key> = Signal::new();
static BACK: Signal<CriticalSectionRawMutex, ()> = Signal::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

/// The arena, for the tasks.
struct Theirs(&'static Arena);

// SAFETY: `start` does not touch it any more once the first task has it, and all tasks have one executor.
unsafe impl Send for Theirs {}

struct Parts {
    arena: Theirs,
    shared: &'static Shared,
    card: board::Card,
    keys: keys::Wires,
    seat: Seat,
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = start();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() -> cortex_m::peripheral::SCB {
    let Board { shared, keys, card, services, mut memory_protection, .. } = Board::take();
    let mut core = services.core;
    crash::protect(&mut memory_protection);
    crash::look_back();
    let seat = cage::start(&mut core, memory_protection);
    calendar::start(services.clock, services.saved);
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let shared: &Shared = room(arena).write(shared);
    let parts = Parts { arena: Theirs(arena), shared, card, keys, seat };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
    core
}

/// Room in the arena, which stays for that. The stack needs what is left beside it.
#[expect(clippy::mut_from_ref, reason = "each call takes another piece of it")]
fn room<T>(arena: &Arena) -> &mut MaybeUninit<T> {
    let block = defmt::unwrap!(arena.block(Layout::new::<T>()));
    let place = block.start().cast::<MaybeUninit<T>>();
    // Nobody gets this piece of the arena any more.
    mem::forget(block);
    // SAFETY: the block is as large as this, starts where it may, and is there as long as the arena.
    unsafe { &mut *place.as_ptr() }
}

/// Made in the first task, because only what shares its executor may share this.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    room(arena).write(card::keeper(card.detect, shared))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task of the executor, which never goes.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { arena: Theirs(arena), shared, card, keys, seat } = parts;
    let keeper = keeper(card, shared, arena);
    let pool: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { front, asked, .. } = platform::card::start(tasks, keeper, &Ticking);
    tasks.spawn(defmt::unwrap!(ports::random::run(pool, &shared.random)));
    tasks.spawn(defmt::unwrap!(press(keys)));
    tasks.spawn(defmt::unwrap!(wait()));
    // SAFETY: any bits are good numbers, and it has nothing but numbers.
    let rings = unsafe { room::<[[AtomicU32; 512]; 2]>(arena).assume_init_mut() };
    let desks = room(arena).write(Desks { app: front, look: asked });
    let stage =
        Stage { arena, seat, screen: room(arena).write(Screen::new()), bench: &shared.bench, pool, rings, desks };
    tasks.spawn(defmt::unwrap!(run(stage)));
}

/// What asks for files of the card, each with a desk of its own.
struct Desks {
    app: ports::files::OwnDesk,
    look: ports::files::OwnDesk,
}

#[embassy_executor::task]
async fn press(wires: keys::Wires) {
    let mut keys = Keys::new(wires);
    let mut contacts = Contacts::default();
    loop {
        if contacts.is_at_rest() {
            keys.close().await;
        } else {
            Timer::after_millis(5).await;
        }
        if let Some((key, true)) = contacts.read(keys.closed()) {
            match key {
                Key::Back => BACK.signal(()),
                key => PRESSED.signal(key),
            }
        }
    }
}

/// Somebody else who wants a turn, all the time.
#[embassy_executor::task]
async fn wait() {
    const PAUSE: u64 = 500;
    loop {
        let before = Instant::now();
        Timer::after_micros(PAUSE).await;
        WAITED.fetch_max(before.elapsed().as_micros().saturating_sub(PAUSE) as u32, Relaxed);
    }
}

#[embassy_executor::task]
async fn run(mut stage: Stage) {
    let arena = stage.arena;
    let work = async move {
        let mut reading = READING.into_iter();
        loop {
            match PRESSED.wait().await {
                Key::Up => match reading.next() {
                    Some(name) => stage.play(name, person).await,
                    None => continue,
                },
                Key::Right => stage.play("nfc_own_reader", person).await,
                Key::Down if REPORT.is_over.load(Relaxed) == 0 => stage.attack().await,
                _ => continue,
            }
            REPORT.closed.fetch_add(1, Relaxed);
        }
    };
    // SAFETY: it stays in its room for good.
    unsafe { Pin::new_unchecked(room(arena).write(work)) }.await
}

/// The apps that read a card and can be it. Each has the families of its name, because all do not fit in one.
const READING: [&str; 5] = ["nfc_ultralight", "nfc_type4", "nfc_felica", "nfc_slix", "nfc_desfire"];

const CARD: Rights = Rights::NONE.with(Right::Card);
/// A key comes as it goes down and as it comes up, and each that sends something has to be another one.
const OK: [Event<'static>; 2] = [
    Event::Touch { touch: Touch::Press(Key::Ok), is_ok: false },
    Event::Touch { touch: Touch::Release(Key::Ok), is_ok: true },
];

/// What every app here needs.
struct Stage {
    arena: &'static Arena,
    seat: Seat,
    screen: &'static Screen,
    bench: &'static Turns<Bench>,
    pool: &'static Pool,
    /// Only one app is open at a time, so nobody else has it.
    rings: &'static [[AtomicU32; 512]; 2],
    desks: &'static mut Desks,
}

/// An app that is open, with all that it reaches of the outside.
struct Opened<'a> {
    guest: Guest<'a, Cage<'a>, Home<'a>, Mute, Mute>,
    window: &'a Window,
    desk: &'a Desk,
    /// The file that these apps keep.
    files: Files<'a>,
    file: Line,
    screen: &'static Screen,
    bench: &'static Turns<Bench>,
}

impl Stage {
    /// Opens an app and lends it the radio until `play` is over, and what a reader changed is in the file.
    async fn play<T>(&mut self, name: &str, play: impl AsyncFnOnce(Opened<'_>) -> T) -> T {
        let desk = Desk::new();
        let Desks { app: own, look } = &mut *self.desks;
        let rings = Rings::again(self.rings);
        let serving = pin!(ports::app_nfc::serve(&desk, self.bench, rings, self.pool));
        REPORT.serves.store((size_of_val(&*serving) + size_of::<Desk>()) as u32, Relaxed);
        let (screen, bench) = (self.screen, self.bench);
        let app = async {
            let mut room = [0; LONGEST_CARD];
            let checked = defmt::unwrap!(
                Checked::new(&mut Package::open(Files::new(look.card()), name).await, &mut room).await.ok()
            );
            let mut block = defmt::unwrap!(self.arena.block(checked.package().memory()));
            let base = block.start().addr().get() as u32;
            let rights = checked.package().card.rights;
            let allowed = checked.allow(rights, None);
            let file = &mut Package::open(Files::new(look.card()), name).await;
            let placed = defmt::unwrap!(load(file, &allowed, block.bytes(), base).await.ok());
            let cage = defmt::unwrap!(Cage::new(&mut self.seat, block, &placed));
            let home = defmt::unwrap!(Home::new(Files::new(own.card()), name, rights, None));
            let window = &Window::new(rights, CARD);
            let guest = Guest::new(cage, home, Mute, Mute, screen, window);
            WAITED.store(0, Relaxed);
            let file = Line::from_format(format_args!("apps_data/{name}/Card.nfc"));
            let files = Files::new(look.card());
            let mut room = Frame::new();
            let app = play(Opened { guest, window, desk: &desk, files, file, screen, bench });
            let value = match select(desk.serve(window, &mut room), app).await {
                Either::First(never) => match never {},
                Either::Second(value) => value,
            };
            desk.rests().await;
            REPORT.waited.fetch_max(WAITED.load(Relaxed), Relaxed);
            value
        };
        match select(serving, app).await {
            Either::First(never) => match never {},
            Either::Second(value) => value,
        }
    }
}

impl Opened<'_> {
    async fn tell(&mut self, event: Event<'_>) -> Result<(), End> {
        self.guest.tell(event, now(), |_| ()).await
    }

    /// Opens it with this file, and then presses OK.
    async fn press(&mut self, file: &str) -> Result<(), End> {
        self.tell(Event::Open { file: Some(file), random: Instant::now().as_ticks() as u32 }).await?;
        self.ok().await
    }

    async fn ok(&mut self) -> Result<(), End> {
        for event in OK {
            self.tell(event).await?;
        }
        Ok(())
    }

    /// What it did with the last key is on the card.
    fn has_kept(&self) -> bool {
        let mut has_kept = false;
        self.screen.show(&mut |view| {
            has_kept = matches!(&view.content, Content::Message(message) if message.heading == "Kept");
        });
        has_kept
    }

    /// The number that it shows.
    fn number(&self) -> u32 {
        let mut number = None;
        self.screen.show(&mut |view| {
            if let Content::Message(message) = &view.content {
                number = message.body.parse().ok();
            }
        });
        number.unwrap_or(u32::MAX)
    }
}

impl Opened<'_> {
    /// The person leaves what is sent.
    fn leave(&mut self) {
        self.window.leaves(Leaves::Back);
    }

    /// Puts what the app kept where run.py finds it. Without any it is as if it was empty.
    async fn look(&mut self) {
        let read = async {
            let path = Folder::CARD.path(self.file.as_str())?;
            let mut file = self.files.open(path).await?;
            let (mut at, mut piece) = (0, [0; 64]);
            loop {
                let count = self.files.read(&mut file, at as u64, &mut piece).await?;
                FILE.bytes.iter().skip(at).zip(&piece[..count]).for_each(|(place, byte)| place.store(*byte, Relaxed));
                at += count;
                if count < piece.len() {
                    return Ok::<_, Error>(at);
                }
            }
        };
        FILE.length.store(read.await.unwrap_or(0) as u32, Relaxed);
    }
}

/// The app is there for whoever has the keys, until they leave it.
async fn person(mut app: Opened<'_>) {
    let mut end = app.tell(Event::Open { file: None, random: 1 }).await;
    PRESSED.reset();
    BACK.reset();
    while end.is_ok() {
        if app.has_kept() {
            app.look().await;
        }
        REPORT.say(app.screen);
        let wakes = app.screen.wakes();
        let wake = async {
            match wakes {
                Some(then) => Timer::after_millis(then.wrapping_sub(now().time).cast_signed().max(0) as u64).await,
                None => core::future::pending().await,
            }
        };
        end = match select4(app.window.comes(), BACK.wait(), PRESSED.wait(), wake).await {
            Either4::First(()) => app.guest.come(now(), |_| ()).await.map(drop),
            Either4::Second(()) if app.desk.is_sending() => {
                app.leave();
                Ok(())
            }
            Either4::Second(()) => break,
            Either4::Third(Key::Ok) => app.ok().await,
            Either4::Third(_) => Ok(()),
            Either4::Fourth(()) => app.tell(Event::Wake).await,
        };
    }
}

/// How many milliseconds go by until nobody has the radios, and at most 100.
async fn until_free(bench: &Turns<Bench>) -> u32 {
    let start = Instant::now();
    while bench.try_take().is_none() && start.elapsed().as_millis() < 100 {
        Timer::after_micros(500).await;
    }
    start.elapsed().as_millis() as u32
}

/// What it may take until the field is off, in milliseconds.
const SOON: u32 = 5;
/// How long a task may wait for its turn, whatever an app does, in microseconds. It is a frame of the display at the
/// 30 of them in a second that a game has.
const A_FRAME: u32 = 33_000;

impl Stage {
    /// Every deed of firmware/apps/examples/nfc_hostile.rs, and how it has to end.
    async fn attack(&mut self) {
        let found = &REPORT;
        const APP: &str = "nfc_hostile";
        for (what, file, wanted) in [
            ("refused from a key that does not send", "/no key", 11),
            ("too much, too late or not begun, and refused", "/too much", 7),
        ] {
            let number = self.play(APP, async |mut app| (app.press(file).await, app.number())).await;
            found.is(what, number.0.is_ok());
            found.check("  all of them", number.1, wanted);
            found.is("  the radio is free after it", until_free(self.bench).await <= SOON);
        }

        let end = self.play(APP, async |mut app| app.press("/bad frame").await).await;
        found.is("a frame with more bits than bytes ends it", end == Err(End::Nonsense));
        found.is("  the radio is free after it", until_free(self.bench).await <= SOON);

        let (mut ended, mut late) = (0, 0);
        for _ in 0..NOISES {
            // What makes sense by chance may take its time, and then the person leaves.
            let noise = async |mut app: Opened<'_>| select(app.press("/noise"), Timer::after_secs(1)).await;
            ended += u32::from(matches!(
                self.play(APP, noise).await,
                Either::First(Err(End::Nonsense | End::Hung)) | Either::Second(())
            ));
            late += u32::from(until_free(self.bench).await > SOON);
        }
        found.check("bytes from nowhere, and it is over", ended, NOISES);
        found.check("  times that the radio was not free soon", late, 0);

        let (end, free) = self.play(APP, async |mut app| app.press_and_leave("/step forever", 300).await).await;
        found.is("steps for ever: Back turns the field off", free <= SOON);
        found.is("  and the app is over when its time is", end == Err(End::Hung));

        let mut late = 0;
        for step in 1..=HALFWAYS {
            let halfway = async |mut app: Opened<'_>| {
                select(app.press("/step forever"), Timer::after_micros(step * 1_713)).await;
            };
            self.play(APP, halfway).await;
            late += u32::from(until_free(self.bench).await > SOON);
        }
        found.check("closed halfway, and the field was not off soon", late, 0);

        let end = self.play(APP, async |mut app| app.press("/begin forever").await).await;
        found.is("one that begins all of it for ever is over", end == Err(End::Hung));
        found.is("  the radio is free after it", until_free(self.bench).await <= SOON);

        let start = Instant::now();
        let leave = async |mut app: Opened<'_>| (app.press_and_leave("/long step", 100).await, app.number());
        let ((end, free), number) = self.play(APP, leave).await;
        found.is("Back ends a step of 6 seconds in the middle", start.elapsed().as_millis() < 1_000 && free <= SOON);
        found.is("  and the app goes on", end.is_ok() && number == 1);

        found.is("nobody waited longer than a frame", REPORT.waited.load(Relaxed) <= A_FRAME);
        found.is_over.store(1, Relaxed);
    }
}

const NOISES: u32 = 40;
const HALFWAYS: u64 = 30;

impl Opened<'_> {
    /// The same as `press`, with Back after so many milliseconds. It says also how long the radio was busy after that.
    async fn press_and_leave(&mut self, file: &str, after: u64) -> (Result<(), End>, u32) {
        let (window, bench) = (self.window, self.bench);
        let leave = async {
            Timer::after_millis(after).await;
            // It has the radio by then, or this would prove nothing.
            let is_busy = bench.try_take().is_none();
            window.leaves(Leaves::Back);
            if is_busy { until_free(bench).await } else { u32::MAX }
        };
        join(self.press(file), leave).await
    }
}

fn now() -> Now {
    const CLOCK: Clock =
        Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear };
    Now {
        time: Instant::now().as_millis() as u32,
        language: Language::English,
        units: Units::Metric,
        name: Name::new("Flipper"),
        turn: Turn::Landscape,
        clock: CLOCK,
        battery: Battery::default(),
        naming: Naming::default(),
    }
}

/// A package on the card.
struct Package<'c> {
    files: Files<'c>,
    file: File,
    at: u64,
}

impl<'c> Package<'c> {
    async fn open(mut files: Files<'c>, name: &str) -> Self {
        let name = Line::from_format(format_args!("{name}.oxi"));
        let path = defmt::unwrap!(Folder::new("apps").path(name.as_str()).ok());
        loop {
            match files.open(path).await {
                Ok(file) => return Self { files, file, at: 0 },
                // The card is not there yet.
                Err(_) => Timer::after_millis(50).await,
            }
        }
    }
}

impl Bytes for Package<'_> {
    type Error = Error;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        let count = self.files.read(&mut self.file, self.at, into).await?;
        self.at += count as u64;
        Ok(count)
    }
}

/// What the app kept, for run.py: a mark, how long it is, and what is in it. It is larger than any file here.
#[repr(C)]
struct Kept {
    mark: [u8; 16],
    length: AtomicU32,
    bytes: [AtomicU8; 8 * 1024],
}

static FILE: Kept =
    Kept { mark: *b"oxi app nfc file", length: AtomicU32::new(0), bytes: [const { AtomicU8::new(0) }; 8 * 1024] };

/// None of the apps here plays anything, or does more with the device.
struct Mute;

impl Sound for Mute {
    fn play(&mut self, _: &[Note]) -> usize {
        0
    }

    fn add(&mut self, _: &[Note]) -> usize {
        0
    }

    fn stream(&mut self, _: u32) -> bool {
        false
    }

    fn stop(&mut self) {}
}

impl Slots for Mute {}

impl kit::Device for Mute {
    fn light(&mut self, _: Option<Glow>) {}

    fn blink(&mut self, _: Rgb, _: u16) {}

    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }

    fn backlight(&mut self, _: Option<u8>) {}

    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }

    fn did(&mut self, _: Deed) {}

    fn log_level(&mut self) -> Option<LogLevel> {
        None
    }

    fn log(&mut self, _: LogLevel, _: &str) {}

    fn micros(&mut self) -> u32 {
        Instant::now().as_micros() as u32
    }
}
