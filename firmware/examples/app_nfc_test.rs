// SPDX-License-Identifier: GPL-3.0-only

//! Apps from their packages that work with cards of 13.56 MHz, over the driver of the chip. `cargo apps --example
//! app_nfc_test` builds it, and scripts/app-nfc-test/run.py runs it in the emulator with one card after the other.
//!
//! Nothing is open until a key is pressed. Up opens the app that reads every card and can be it, Right the one that is its
//! own reader, and Down the one that asks for what no app may have, which then is on trial here. OK is for the app, and Back
//! first ends what it sends and then the app.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    cell::RefCell,
    convert::Infallible,
    pin::pin,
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
use oxiflipper_app_nfc::{Desk, Held, LONGEST_NEWS, Port, Worker};
use oxiflipper_calls::{Event, LONGEST_CARD};
use oxiflipper_design::{Content, Key, Touch, Turn};
use oxiflipper_kit::{
    self as kit, Battery, Clock, DateTime, Deed, Entry, Glow, Hours, Language, Leaves, NoRandom, Note, Order, Over,
    Rgb, Right, Rights, Sound, Trouble, Units, bluetooth::Name,
};
use oxiflipper_modules::Bytes;
use oxiflipper_parts::keys::Contacts;
use oxiflipper_ports::{Permit, Pool};
use oxiflipper_sandbox::{Checked, End, Files, Guest, Now, Piece, Pieces, Screen, load};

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
#[path = "../src/ports"]
mod ports {
    pub mod app_nfc;
    pub mod clock;
    pub mod near;
    pub mod random;
}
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

mod made {
    include!(concat!(env!("OUT_DIR"), "/packages.rs"));
}

use arena::Arena;
use bench::Bench;
use board::Board;
use cage::{Cage, Seat};
use keys::Keys;
use ports::clock::Ticking;
use shared::Shared;
use turns::Turns;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How many apps were open and are not any more.
    closed: AtomicU32,
    /// The longest that a task waited for its turn while an app was open, in microseconds.
    waited: AtomicU32,
    /// How large what serves an app is, without its place for a card, and that place.
    serves: AtomicU32,
    holds: AtomicU32,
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
    holds: AtomicU32::new(0),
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

struct Parts {
    shared: &'static Shared,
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
    let Board { shared, keys, services, mut memory_protection, .. } = Board::take();
    let mut core = services.core;
    crash::protect(&mut memory_protection);
    crash::look_back();
    let seat = cage::start(&mut core, memory_protection);
    calendar::start(services.clock, services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(Parts { shared, keys, seat })));
    core
}

#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task of the executor, which never goes.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, keys, seat } = parts;
    let pool: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    tasks.spawn(defmt::unwrap!(ports::random::run(pool, &shared.random)));
    tasks.spawn(defmt::unwrap!(press(keys)));
    tasks.spawn(defmt::unwrap!(wait()));
    tasks.spawn(defmt::unwrap!(run(seat, &shared.bench, pool)));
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
async fn run(seat: Seat, bench: &'static Turns<Bench>, pool: &'static Pool) {
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let held = defmt::unwrap!(cortex_m::singleton!(: Held = Held::new()));
    let screen: &Screen = defmt::unwrap!(cortex_m::singleton!(: Screen = Screen::new()));
    REPORT.holds.store(size_of::<Held>() as u32, Relaxed);
    let layout = core::alloc::Layout::new::<[u32; FILE / 4]>();
    let block = defmt::unwrap!(cortex_m::singleton!(: arena::Block<'static> = defmt::unwrap!(arena.block(layout))));
    let files: &OneFile = defmt::unwrap!(cortex_m::singleton!(: OneFile = OneFile::new(block.bytes())));
    let mut stage = Stage { arena, seat, screen, bench, pool, held, files };
    loop {
        match PRESSED.wait().await {
            Key::Up => stage.play("nfc_reads", person).await,
            Key::Right => stage.play("nfc_own_reader", person).await,
            Key::Down if REPORT.is_over.load(Relaxed) == 0 => stage.attack().await,
            _ => continue,
        }
        REPORT.closed.fetch_add(1, Relaxed);
    }
}

/// The key was pressed for it.
struct Asked;

impl Permit for Asked {}

const CARD: Rights = Rights::NONE.with(Right::Card);
const OK: Event<'static> = Event::Touch { touch: Touch::Release(Key::Ok), is_ok: true };

/// What every app here needs.
struct Stage {
    arena: &'static Arena,
    seat: Seat,
    screen: &'static Screen,
    bench: &'static Turns<Bench>,
    pool: &'static Pool,
    held: &'static mut Held,
    files: &'static OneFile,
}

/// An app that is open, with all that it reaches of the outside.
struct Opened<'a> {
    guest: Guest<'a, Cage<'a>, &'static OneFile, Mute, Mute, Port<'a>>,
    desk: &'a Desk,
    screen: &'static Screen,
    bench: &'static Turns<Bench>,
}

impl Stage {
    /// Opens an app and lends it the radio until `play` is over, and what a reader changed is in the file.
    async fn play<T>(&mut self, name: &str, play: impl AsyncFnOnce(Opened<'_>) -> T) -> T {
        let desk = Desk::new();
        let worker = Worker::new(&desk, self.held, self.files, &Ticking, self.pool);
        let serving = pin!(ports::app_nfc::serve(&desk, worker, self.bench, self.pool));
        REPORT.serves.store((size_of_val(&*serving) + size_of::<Desk>()) as u32, Relaxed);
        let (screen, bench) = (self.screen, self.bench);
        let app = async {
            let mut room = [0; LONGEST_CARD];
            let checked = defmt::unwrap!(Checked::new(&mut Stored::new(name), &mut room).await.ok());
            let mut block = defmt::unwrap!(self.arena.block(checked.package().memory()));
            let base = block.start().addr().get() as u32;
            let rights = checked.package().card.rights;
            let allowed = checked.allow(rights);
            let placed = defmt::unwrap!(load(&mut Stored::new(name), &allowed, block.bytes(), base).await.ok());
            let cage = defmt::unwrap!(Cage::new(&mut self.seat, block, &placed));
            let guest = Guest::new(cage, self.files, Mute, Mute, screen).with_nfc(desk.port(), rights, CARD);
            WAITED.store(0, Relaxed);
            let value = play(Opened { guest, desk: &desk, screen, bench }).await;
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
        let mut sends = false;
        self.screen.show(&mut |view| sends = view.action.is_some_and(|action| action.sends));
        let _key = sends.then(|| self.desk.key(&Asked));
        self.tell(OK).await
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

/// The app is there for whoever has the keys, until they leave it.
async fn person(mut app: Opened<'_>) {
    let mut room = [0; LONGEST_NEWS];
    let mut end = app.tell(Event::Open { file: None, random: 1 }).await;
    PRESSED.reset();
    BACK.reset();
    while end.is_ok() {
        REPORT.say(app.screen);
        let wakes = app.screen.wakes();
        let wake = async {
            match wakes {
                Some(then) => Timer::after_millis(then.wrapping_sub(now().time).cast_signed().max(0) as u64).await,
                None => core::future::pending().await,
            }
        };
        let desk = app.desk;
        end = match select4(BACK.wait(), PRESSED.wait(), desk.news(&mut room), wake).await {
            Either4::First(()) if desk.is_sending() => {
                desk.leave(Leaves::Back);
                Ok(())
            }
            Either4::First(()) => break,
            Either4::Second(Key::Ok) => app.ok().await,
            Either4::Second(_) => Ok(()),
            Either4::Third(news) => app.tell(Event::Nfc(news)).await,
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
            ("refused from a key that does not send", "/no key", 13),
            ("too much, too late or not begun, and refused", "/too much", 10),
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
        let (desk, bench) = (self.desk, self.bench);
        let leave = async {
            Timer::after_millis(after).await;
            // It has the radio by then, or this would prove nothing.
            let is_busy = bench.try_take().is_none();
            desk.leave(Leaves::Back);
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
    }
}

/// A package that is there at once.
struct Stored(&'static [u8]);

impl Stored {
    fn new(name: &str) -> Self {
        Self(made::FILES.iter().find(|(other, _)| *other == name).map_or(&[][..], |(_, file)| file))
    }
}

impl Bytes for Stored {
    type Error = Infallible;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Infallible> {
        let (now, later) = self.0.split_at(into.len().min(self.0.len()));
        into[..now.len()].copy_from_slice(now);
        self.0 = later;
        Ok(now.len())
    }
}

const FILE: usize = 32 * 1024;

/// All the files that there are, in the arena: a mark for run.py, how long it is, and what is in it.
struct OneFile(RefCell<&'static mut [u8]>);

impl OneFile {
    const NAME: &str = "Card.nfc";
    const START: usize = 20;

    fn new(bytes: &'static mut [u8]) -> Self {
        bytes[..16].copy_from_slice(b"oxi app nfc file");
        bytes[16..Self::START].fill(0);
        Self(RefCell::new(bytes))
    }

    fn length(&self, name: &str) -> Result<usize, Trouble> {
        let bytes = self.0.borrow();
        let length = bytes[16..Self::START].iter().rev().fold(0, |length, byte| length << 8 | usize::from(*byte));
        if name == Self::NAME && length > 0 { Ok(length) } else { Err(Trouble::Gone) }
    }
}

impl Files for &'static OneFile {
    async fn list(&mut self, _: &str, _: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        Ok(())
    }

    async fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        let length = self.length(name)?;
        let bytes = self.0.borrow();
        let left = bytes[OneFile::START..][..length].get(from as usize..).unwrap_or_default();
        let count = left.len().min(into.len());
        into[..count].copy_from_slice(&left[..count]);
        Ok(count)
    }

    async fn save(&mut self, name: &str, _: Over, pieces: &mut impl Pieces) -> Result<(), Trouble> {
        if name != OneFile::NAME {
            return Err(Trouble::BadName);
        }
        let mut at = OneFile::START;
        loop {
            match pieces.next().await {
                Piece::Bytes(piece) => {
                    let mut bytes = self.0.borrow_mut();
                    bytes.get_mut(at..at + piece.len()).ok_or(Trouble::Full)?.copy_from_slice(piece);
                    at += piece.len();
                }
                Piece::End => break,
                Piece::Nobody => return Err(Trouble::Gone),
            }
        }
        let length = (at - OneFile::START) as u32;
        self.0.borrow_mut()[16..OneFile::START].copy_from_slice(&length.to_le_bytes());
        Ok(())
    }

    async fn size(&mut self, name: &str) -> Result<u32, Trouble> {
        self.length(name).map(|length| length as u32)
    }

    async fn write(&mut self, _: &str, _: u32, _: &[u8]) -> Result<usize, Trouble> {
        Err(Trouble::Protected)
    }

    async fn add(&mut self, _: &str, _: &[u8]) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    async fn make(&mut self, _: &str, _: u32) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    async fn replace(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    async fn rename(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    async fn delete(&mut self, _: &str) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }
}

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
}
