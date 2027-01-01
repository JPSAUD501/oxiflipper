// SPDX-License-Identifier: GPL-3.0-only

//! Three apps from the card, in their cages, with the antenna, the contact and the wires of the device. One reads, writes
//! and is a card, and one a key and a chip. The last one wants more than it may. scripts/app-cards-test/run.py puts them there, plays
//! the other side, and says whether all of it held.
//!
//! Nothing goes out before OK is pressed for it. Right is the next thing that the app does, and Back ends what is going on,
//! or the app. Left is the lock, and with Up somebody else needs the antenna.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    alloc::Layout,
    cell::Cell,
    fmt::{self, Write},
    mem::{self, MaybeUninit},
    pin::{Pin, pin},
    sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
};

use cortex_m::peripheral::SCB;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::{interrupt, interrupt::InterruptExt, pac};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, signal::Signal};
use embassy_time::{Instant, Timer};
use oxiflipper_app_cards::{AppCards, Memory, Room as Heard};
use oxiflipper_calls::{Did, Event, LONGEST_CARD};
use oxiflipper_design::{Canvas, Content, Frame, Key, Line, Moment, Touch, Turn};
use oxiflipper_kit::{
    self as kit, Battery, Clock, DateTime, Deed, Glow, Hours, Language, Leaves, LogLevel, Naming, NoRandom, Note,
    Order, Rgb, Sound, Units, bluetooth::Name,
};
use oxiflipper_modules::Bytes;
use oxiflipper_parts::{identity::Panel, keys::Contacts};
use oxiflipper_ports::{Files, Folder};
use oxiflipper_sandbox::{Checked, End, Guest, Home, Now, Screen, Slots, load};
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
    pub mod app_cards;
    pub mod clock;
    pub mod coil;
    pub mod contact;
    pub mod files;
}
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/power.rs"]
mod power;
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
use ports::app_cards::Device;
use shared::Shared;
use turns::Turns;

const SAID: usize = 2048;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    millis: AtomicU32,
    /// How many letters were written to `said` since the start.
    said_length: AtomicU32,
    said: [AtomicU8; SAID],
}

static REPORT: Report = Report {
    mark: *b"oxi cards test1\0",
    millis: AtomicU32::new(0),
    said_length: AtomicU32::new(0),
    said: [const { AtomicU8::new(0) }; SAID],
};

macro_rules! say {
    ($($what:tt)*) => { say(format_args!($($what)*)) };
}

/// One line for run.py.
fn say(line: fmt::Arguments<'_>) {
    struct Said;
    impl Write for Said {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            let at = REPORT.said_length.load(Relaxed);
            for (place, byte) in (at as usize..).zip(text.bytes()) {
                REPORT.said[place % SAID].store(byte, Relaxed);
            }
            REPORT.said_length.store(at + text.len() as u32, Relaxed);
            Ok(())
        }
    }
    let _ = writeln!(Said, "{line}");
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// Each key, as it goes down and as it comes up.
static KEYS: Channel<CriticalSectionRawMutex, (Key, bool), 8> = Channel::new();
/// Somebody else needs the antenna.
static NEEDED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// What the app shows is something else, and then it is on the display.
static CHANGED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static SHOWN: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// The longest that a task waited for its turn, and how much of that was a picture, in microseconds.
static LONGEST: AtomicU32 = AtomicU32::new(0);
static DREW: AtomicU32 = AtomicU32::new(0);

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = start();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}

/// The arena, for the tasks.
struct Theirs(&'static Arena);

// SAFETY: `start` does not touch it any more once the first task has it, and all tasks have one executor.
unsafe impl Send for Theirs {}

struct Parts {
    arena: Theirs,
    shared: &'static Shared,
    card: board::Card,
    display: display::Wires,
    panel: Panel,
    keys: keys::Wires,
    seat: Seat,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() -> SCB {
    let Board { shared, identity, display, keys, card, services, mut memory_protection, .. } = Board::take();
    let mut core = services.core;
    crash::protect(&mut memory_protection);
    crash::look_back();
    let seat = cage::start(&mut core, memory_protection);
    calendar::start(services.clock, services.saved);
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let shared: &Shared = room(arena).write(shared);
    let parts = Parts { arena: Theirs(arena), shared, card, display, panel: identity.panel, keys, seat };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
    core
}

/// Made in the first task, because only what shares its executor may share this.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    room(arena).write(card::keeper(card.detect, shared))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { arena: Theirs(arena), shared, card, display, panel, keys, seat } = parts;
    let keeper = keeper(card, shared, arena);
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { front, .. } = platform::card::start(tasks, keeper, &ports::clock::Ticking);
    tasks.spawn(defmt::unwrap!(press(keys)));
    tasks.spawn(defmt::unwrap!(tick()));
    tasks.spawn(defmt::unwrap!(need(&shared.bench)));
    // SAFETY: any bits are good numbers, and both have nothing but numbers.
    let (rings, memory) =
        unsafe { (room::<ports::app_cards::Memory>(arena).assume_init_mut(), room::<Memory>(arena).assume_init_mut()) };
    let screen = room(arena).write(Screen::new());
    let device = Device::new("Cards", shared, rings);
    display::start(display, &shared.display_and_card, panel);
    tasks.spawn(defmt::unwrap!(show(screen)));
    let place = Place { arena, seat, screen, desk: front };
    tasks.spawn(defmt::unwrap!(run(place, device, memory)));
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

#[embassy_executor::task]
async fn press(wires: keys::Wires) {
    let mut keys = keys::Keys::new(wires);
    let mut contacts = Contacts::default();
    loop {
        if contacts.is_at_rest() {
            keys.close().await;
        } else {
            Timer::after_millis(5).await;
        }
        if let Some(moved) = contacts.read(keys.closed()) {
            KEYS.send(moved).await;
        }
    }
}

/// Asks for its turn every millisecond, and keeps how late that was.
#[embassy_executor::task]
async fn tick() {
    loop {
        let (before, drew) = (Instant::now(), DREW.load(Relaxed));
        Timer::after_millis(1).await;
        let late = before.elapsed().as_micros() as u32 - 1000;
        LONGEST.fetch_max(late.saturating_sub(DREW.load(Relaxed) - drew), Relaxed);
        REPORT.millis.store(Instant::now().as_millis() as u32, Relaxed);
    }
}

#[embassy_executor::task]
async fn need(bench: &'static Turns<Bench>) {
    loop {
        NEEDED.wait().await;
        let asked = Instant::now();
        let turn = bench.take().await;
        say!("somebody else has it, after {} us", asked.elapsed().as_micros());
        say_what_is_not_at_rest();
        Timer::after_millis(100).await;
        drop(turn);
        say!("nobody else has it");
    }
}

/// What an app needs to run, and where it is seen.
struct Place {
    arena: &'static Arena,
    seat: Seat,
    screen: &'static Screen,
    desk: ports::files::OwnDesk,
}

#[embassy_executor::task]
async fn run(mut place: Place, device: Device, memory: &'static mut Memory) {
    let arena = place.arena;
    let cards = AppCards::new(device, memory);
    let keep = pin!(cards.keep());
    say!("{} bytes for all that an app has, and {} for what keeps it", size_of_val(&cards), size_of_val(&*keep));
    let apps = async {
        for name in ["cards", "contacts", "hostile_cards"].into_iter().cycle() {
            while let Some(end) = open(&mut place, &cards, name).await {
                say!("{name} is over: {end:?}");
                Timer::after_millis(20).await;
                say_what_is_not_at_rest();
            }
            say!("{name} closed");
            Timer::after_millis(20).await;
            say_what_is_not_at_rest();
        }
    };
    // SAFETY: it stays in its room for good.
    select(keep, unsafe { Pin::new_unchecked(room(arena).write(apps)) }).await;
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

/// What the stack has where the app never wrote.
const PAINT: u8 = 0xa5;

/// Runs an app until it closes, or says why it is over.
async fn open(place: &mut Place, cards: &AppCards<'static, Device>, name: &str) -> Option<End> {
    let Place { arena, seat, screen, desk } = place;
    let card = desk.card();
    let mut room = [0; LONGEST_CARD];
    // The trial is where it can go wrong, so it says why and does not go on.
    let checked = Checked::new(&mut Package::open(Files::new(card), name).await, &mut room).await;
    let checked = defmt::unwrap!(checked.ok());
    let (layout, rights) = (checked.package().memory(), checked.package().card.rights);
    let mut block = defmt::unwrap!(arena.block(layout));
    let base = block.start().addr().get() as u32;
    let file = &mut Package::open(Files::new(card), name).await;
    let placed = defmt::unwrap!(load(file, &checked.allow(rights, None), block.bytes(), base).await.ok());
    let stack = placed.stack.start as usize..placed.stack.end as usize;
    block.bytes()[stack.clone()].fill(PAINT);
    let files = defmt::unwrap!(Home::new(Files::new(card), name, rights, None));
    let cage = defmt::unwrap!(Cage::new(seat, block, &placed));
    let guest = Guest::new(cage, files, Mute, Mute, screen).with_drivers(cards.hand(), rights, rights);
    LONGEST.store(0, Relaxed);
    say!("{name} opens");
    let end = play(guest, screen, cards).await;
    // The same memory again, which nobody wrote since.
    let used = arena.block(layout).map(|mut block| {
        let stack = &block.bytes()[stack];
        stack.len() - stack.iter().take_while(|byte| **byte == PAINT).count()
    });
    say!("others waited for {} us at most, and {} bytes of its stack were used", LONGEST.load(Relaxed), used?);
    end
}

type Open<'a> = Guest<'a, Cage<'a>, Home<'a>, Mute, Mute, oxiflipper_app_cards::Hand<'a, 'static, Device>>;

async fn play(mut guest: Open<'_>, screen: &Screen, cards: &AppCards<'static, Device>) -> Option<End> {
    // What the person does while the app is busy waits for it, and Back ends what it sends without it.
    let touches: Channel<CriticalSectionRawMutex, Touch, 8> = Channel::new();
    // The guest is busy with the app, so it hears of these before the next thing that it does.
    let (is_locked, left) = (Cell::new(false), Cell::new(None));
    let hands = async {
        let mut has_ended = false;
        loop {
            let touch = match KEYS.receive().await {
                (Key::Left, true) => {
                    is_locked.set(!is_locked.get());
                    cards.lock(is_locked.get());
                    say!("{}", if is_locked.get() { "locked" } else { "unlocked" });
                    Timer::after_millis(20).await;
                    if is_locked.get() {
                        say_what_is_not_at_rest();
                    }
                    continue;
                }
                (Key::Up, true) => {
                    NEEDED.signal(());
                    continue;
                }
                (Key::Back, true) => {
                    has_ended = cards.sending().is_some();
                    if has_ended {
                        cards.leave(Leaves::Back);
                        left.set(Some(Leaves::Back));
                        say!("Back ended what was sent");
                        Timer::after_millis(20).await;
                        say_what_is_not_at_rest();
                    }
                    continue;
                }
                (Key::Back, false) if has_ended => continue,
                (Key::Right | Key::Down, false) | (Key::Ok, true) => continue,
                (Key::Ok, false) => {
                    cards.key_up();
                    Touch::Press(Key::Ok)
                }
                (Key::Back, false) => Touch::Release(Key::Back),
                (key, _) => Touch::Press(key),
            };
            touches.send(touch).await;
        }
    };
    let app = pin!(async {
        let mut room = Heard::new();
        let has_changed = Cell::new(true);
        let hear = |did: Did<'_>| {
            has_changed.set(did != Did::Stay);
            did == Did::Closed
        };
        let mut event = Event::Open { file: None, random: 1 };
        while !guest.tell(event, now(), hear).await? {
            event = loop {
                if has_changed.take() {
                    CHANGED.signal(());
                    SHOWN.wait().await;
                }
                let wakes = async {
                    match screen.wakes() {
                        Some(at) => Timer::at(Instant::from_millis(at.into())).await,
                        None => core::future::pending().await,
                    }
                };
                let next = select3(touches.receive(), wakes, cards.next(&mut room)).await;
                guest.lock(is_locked.get());
                if let Some(how) = left.take() {
                    guest.leaves(how);
                }
                match next {
                    Either3::First(Touch::Release(Key::Back)) => break Event::Back,
                    Either3::First(touch) => break Event::Touch { touch, is_ok: touch == Touch::Press(Key::Ok) },
                    Either3::Second(()) => break Event::Wake,
                    Either3::Third(news) => _ = guest.news(&news, now(), hear).await?,
                };
            };
        }
        Ok(())
    });
    match select(app, hands).await {
        Either::First(result) => result.err(),
        Either::Second(never) => never,
    }
}

/// Shows the app, and tells run.py what it says when that is something else. It is a task, so that what a picture takes of
/// the stack does not come on top of what a call of the app takes.
#[embassy_executor::task]
async fn show(screen: &'static Screen) {
    let mut last = Line::default();
    loop {
        CHANGED.wait().await;
        display::is_free().await;
        let before = Instant::now();
        let mut frame = Frame::new();
        screen.show(&mut |view| {
            view.draw(&mut Canvas::new(&mut frame, Turn::Landscape, Moment::default()));
            if let Content::Message(message) = &view.content
                && message.body != last.as_str()
            {
                last = Line::from_format(format_args!("{}", message.body));
                say!("> {}", message.body);
            }
        });
        display::show(&frame).await;
        DREW.fetch_add(before.elapsed().as_micros() as u32, Relaxed);
        SHOWN.signal(());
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

/// None of the two plays anything, or does more with the device.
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

/// All that signals share has to be as it was before, whatever ended them.
fn say_what_is_not_at_rest() {
    use pac::gpio::{Gpio, vals};
    let (dma, rcc) = (pac::DMA2, pac::RCC);
    let is_held = |port: Gpio, pin: usize, is_high: bool| {
        port.moder().read().moder(pin) == vals::Moder::Output
            && (port.odr().read().odr(pin) == vals::Odr::High) == is_high
    };
    let is_let_go = |port: Gpio, pin: usize| port.moder().read().moder(pin) == vals::Moder::Analog;
    let lines = pac::EXTI.cpu(0).imr(0).read();
    let wrong = [
        ((0..7).any(|channel| dma.ch(channel).cr().read().en()), "DMA"),
        (rcc.apb2enr().read().tim1en() || rcc.apb1enr1().read().tim2en(), "a timer"),
        (pac::COMP1.csr().read().en(), "the comparator"),
        (!is_held(pac::GPIOB, 13, false), "the field"),
        (!is_held(pac::GPIOA, 2, true), "the pull of the antenna"),
        (!is_let_go(pac::GPIOB, 14), "the contact"),
        (!is_let_go(pac::GPIOA, 4), "A4"),
        (lines.line(14) || lines.line(4), "a line"),
    ];
    let mut names = wrong.into_iter().filter_map(|(is_wrong, name)| is_wrong.then_some(name)).peekable();
    if names.peek().is_none() {
        say!("all is at rest");
    }
    names.for_each(|name| say!("{name} is not at rest"));
}
