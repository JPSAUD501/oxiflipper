// SPDX-License-Identifier: GPL-3.0-only

//! The area of the contact keys on the pins of the device: the screens in their shell, the jobs in their runner, begun
//! as the catalog begins them, the port of the contact and the SD card. scripts/ibutton-test/run.py runs it in the
//! emulator, holds keys and readers to the pins, presses the keys of the device, and reads what every screen said.
//!
//! While a job is at the pins, Left drops it wherever it is, and Right has somebody else take the hardware. While the
//! device is a key, Up holds up every task for a moment. All else is what the screens make of the keys, so nothing is
//! sent and no key is written before OK is pressed on a screen that says so.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    cell::{Cell, UnsafeCell},
    fmt::{self, Write},
    mem::MaybeUninit,
    ops::Deref,
    sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::PC10};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Instant, Timer, with_timeout};
use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_home as home;
use oxiflipper_area_ibutton as area;
use oxiflipper_card::State;
use oxiflipper_design::Key;
use oxiflipper_parts::{identity::Panel, keys::Contacts};
use oxiflipper_ports::{Desk, Files, Listening, serve};
use oxiflipper_signal::Pulse;
use oxiflipper_ui::{
    BadCard, Ending, Order, SdCard, Settings, Shell, Told, Work as _,
    oxi::{ProblemCode, ScreenContent, ScreenRows},
    settings::LockAfter,
};
use panic_probe as _;

#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/board.rs"]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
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
#[path = "../src/ports/mod.rs"]
mod ports;
#[path = "../src/power.rs"]
mod power;
#[path = "../src/random.rs"]
mod random;
#[path = "trial/rest.rs"]
mod rest;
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
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use board::Board;
use display::Display;
use header::five_volts;
use keys::Keys;
use ports::{clock::Ticking, contact::IButton, ear::InfraredEar};
use shared::{DisplayAndCard, Shared};
use signals::{Dma, Ear, Lane, Rings, ibutton::Wire};
use turns::Turns;

// The catalog of the device shows no area that is only begun, so this has one of its own, made by the same macro.
oxiflipper_ui::areas! {
    first home: Home = oxiflipper_area_home::Home;
    ibutton: Ibutton = oxiflipper_area_ibutton::Ibutton;
}

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [AtomicU8; 16],
    millis: AtomicU32,
    /// How many places of `said` were written since the start.
    said_length: AtomicU32,
    said: [AtomicU8; SAID],
}

const SAID: usize = 32 * 1024;

/// These are too large for the memory that is always there, so they lie in the arena, which no module uses here.
#[repr(C)]
struct Arena {
    report: Report,
    shelf: UnsafeCell<MaybeUninit<area::Shelf>>,
    /// As many places as an infrared signal has. A key that talks has a pulse every 62 us, so they last for 30 ms.
    rings: UnsafeCell<MaybeUninit<[[AtomicU32; 512]; 2]>>,
    shell: UnsafeCell<MaybeUninit<Shell<System>>>,
    room: UnsafeCell<MaybeUninit<Room>>,
    shared: UnsafeCell<MaybeUninit<Shared>>,
    keeper: UnsafeCell<MaybeUninit<card::Keeper>>,
}

const _: () = assert!(size_of::<Arena>() <= 136 * 1024 && align_of::<Arena>() <= 1024);

// SAFETY: a report has only atomics, and each of the others is lent once.
unsafe impl Sync for Arena {}

#[allow(improper_ctypes, reason = "nothing of C is there, only an address that memory.x gives")]
unsafe extern "C" {
    #[link_name = "_arena_start"]
    static ARENA: Arena;
}

fn arena() -> &'static Arena {
    // SAFETY: the arena has 136 KB, nothing else is in it, and whatever it starts with is a value of what this has.
    unsafe { &ARENA }
}

/// A place in the arena, and nobody else's from then on.
macro_rules! lend {
    ($place:ident) => {{
        defmt::unwrap!(cortex_m::singleton!(: () = ()));
        // SAFETY: the line above panics when somebody comes here again, and each place is lent on one line.
        unsafe { &mut *arena().$place.get() }
    }};
}

struct InTheArena;

static REPORT: InTheArena = InTheArena;

impl Deref for InTheArena {
    type Target = Report;

    fn deref(&self) -> &Report {
        &arena().report
    }
}

impl Report {
    fn start(&self) {
        [&self.millis, &self.said_length].into_iter().for_each(|count| count.store(0, Relaxed));
        self.mark.iter().zip(b"oxi ibutton test").for_each(|(place, letter)| place.store(*letter, Relaxed));
    }
}

/// Says a line, with the microsecond before it.
macro_rules! say {
    ($($text:tt)*) => {
        say_line(format_args!($($text)*))
    };
}

fn say_line(text: fmt::Arguments<'_>) {
    let _ = writeln!(Said, "{} {text}", Instant::now().as_micros());
}

struct Said;

impl Write for Said {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let at = REPORT.said_length.load(Relaxed);
        for (place, byte) in text.bytes().enumerate() {
            REPORT.said[(at as usize + place) % SAID].store(byte, Relaxed);
        }
        REPORT.said_length.store(at + text.len() as u32, Relaxed);
        Ok(())
    }
}

/// What the works of this area need of the firmware, beside the parts of the chip.
struct Room {
    runner: Runner<Order<Work>, area::Found, 4>,
    desk: Desk,
    /// How the last work ended, by itself. There is none for one that was dropped.
    ending: Cell<Option<Ending>>,
}

/// The job that is at the pins has to be dropped wherever it is.
static DROP: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// Somebody else wants the hardware.
static OTHER: Signal<CriticalSectionRawMutex, ()> = Signal::new();

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    // To make it takes 25 KB of the stack, so that comes before all else.
    start(shell());
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    contact: Peri<'static, PC10>,
    display: display::Wires,
    panel: Panel,
    keys: keys::Wires,
    shell: &'static mut Shell<System>,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start(shell: &'static mut Shell<System>) {
    REPORT.start();
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = lend!(shared).write(board.shared);
    let panel = board.identity.panel;
    let parts = Parts { shared, contact: board.card.detect, display: board.display, panel, keys: board.keys, shell };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// What only tasks share is made here, as in the firmware.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, contact, display, panel, keys, shell } = parts;
    let room: &Room = lend!(room).write(Room { runner: Runner::new(), desk: Desk::new(), ending: Cell::new(None) });
    let keeper: &card::Keeper = lend!(keeper).write(card::keeper(contact, shared));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(serve_files(keeper, &room.desk)));
    tasks.spawn(defmt::unwrap!(work(shared, room)));
    tasks.spawn(defmt::unwrap!(take_over(shared, room)));
    tasks.spawn(defmt::unwrap!(watch_5_volts()));
    let device = Device { bus: &shared.display_and_card, panel, keeper, room };
    tasks.spawn(defmt::unwrap!(run(device, display, keys, shell)));
}

#[embassy_executor::task]
async fn serve_files(keeper: &'static card::Keeper, desk: &'static Desk) {
    serve(async || keeper.files().await, &[desk], &Ticking).await
}

/// Does the works of the area, one after the other.
#[embassy_executor::task]
async fn work(shared: &'static Shared, room: &'static Room) {
    let rings = &mut Rings::new(lend!(rings).write([const { [const { AtomicU32::new(0) }; 512] }; 2]));
    let shelf = lend!(shelf).write(area::Shelf::new());
    loop {
        let (running, order) = room.runner.next().await;
        let Order { number, work, permit, place, .. } = order;
        let Work::Ibutton(work) = work else { continue };
        DROP.reset();
        say!("job {number} begins: {}", work.name());
        {
            // In the order in which it has to be made, so the 5 V go off and the bench rests before anybody hears of the end.
            let mut bench = shared.bench.take().await;
            let bench = &mut *bench;
            let wire = Wire {
                contact: bench.ibutton.reborrow(),
                line: bench.line_14.reborrow(),
                edge: &mut bench.line_14_interrupt,
                timer: bench.timer_1.reborrow(),
                alarm: &mut bench.timer_1_round,
                pull: bench.nfc_or_rfid.reborrow(),
            };
            let ear = Ear {
                timer: bench.timer_2.reborrow(),
                dma: Dma {
                    first: bench.dma2_channel_1.reborrow(),
                    second: bench.dma2_channel_2.reborrow(),
                    rings: rings.reborrow(),
                },
                comparator: bench.rfid_comparator.reborrow(),
                pin: bench.rfid_in.reborrow(),
            };
            let contact = &mut IButton::new(wire, ear);
            let mut bench = area::Bench { contact, files: Files::new(&room.desk), clock: &Ticking, shelf };
            let tell = running.tell();
            let does =
                running.run(&Ticking, || bench.run(&work, place.opening, permit.as_ref(), running.stop(), &tell));
            room.ending.set(match select(does, DROP.wait()).await {
                Either::First(ending) => ending,
                Either::Second(()) => {
                    say!("job {number} is dropped");
                    None
                }
            });
        }
        rest::not_at_rest(|what| say!("{what} is not at rest"));
        say!("job {number} is at rest");
    }
}

/// Listens for a remote, which takes the timer and the DMA that a key has.
#[embassy_executor::task]
async fn take_over(shared: &'static Shared, room: &'static Room) {
    let mut rings = Rings::new(defmt::unwrap!(cortex_m::singleton!(
        : [[AtomicU32; 64]; 2] = [const { [const { AtomicU32::new(0) }; 64] }; 2]
    )));
    loop {
        OTHER.wait().await;
        say!("somebody else wants it");
        let taking = shared.bench.take();
        if let Some(number) = room.runner.front() {
            room.runner.stop(number, Why::GaveWay);
        }
        {
            let mut bench = taking.await;
            let bench = &mut *bench;
            rest::not_at_rest(|what| say!("{what} is not at rest"));
            say!("somebody else has it");
            let lane = Lane::new(Dma {
                first: bench.dma2_channel_1.reborrow(),
                second: bench.dma2_channel_2.reborrow(),
                rings: rings.reborrow(),
            });
            let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
            let mut listening = Listening::new(&mut ear, 100_000);
            let mut pulses = [Pulse::low(0); 8];
            let _ = with_timeout(embassy_time::Duration::from_millis(300), listening.hear(&mut pulses)).await;
        }
        rest::not_at_rest(|what| say!("{what} is not at rest"));
        say!("somebody else is done");
    }
}

#[embassy_executor::task]
async fn watch_5_volts() {
    let mut last = None;
    loop {
        let now = five_volts::state();
        if last != Some(now) {
            say!("5 V: {now:?}");
            last = Some(now);
        }
        Timer::after_millis(1).await;
    }
}

struct Device {
    bus: &'static Turns<DisplayAndCard>,
    panel: Panel,
    keeper: &'static card::Keeper,
    room: &'static Room,
}

/// What the screens want done, from the order of the shell to its end.
struct Going {
    number: u32,
    is_at_pins: bool,
    /// The device is a key.
    is_key: bool,
}

/// The loop of the firmware's own interface, without what has nothing to do with this.
#[embassy_executor::task]
async fn run(device: Device, display: display::Wires, keys: keys::Wires, shell: &'static mut Shell<System>) {
    let Device { bus, panel, keeper, room } = device;
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let keys = Keys::new(keys);
    let mut contacts = Contacts::default();
    let (mut going, mut jobs) = (None::<Going>, 0);
    let (mut card, mut shown) = (SdCard::Missing, None);
    shell.start_up(millis());
    loop {
        let to = known(keeper.state());
        if to != card {
            card = to;
            shell.sd_card(card);
        }
        if shell.is_due() {
            let turn = bus.take().await;
            if let Some(picture) = shell.picture() {
                defmt::unwrap!(display.show(turn, picture));
            }
            let look = shell.revision();
            if shown.replace(look) != Some(look) {
                // A long list says a few rows at a time.
                let mut first = 0;
                while !say_screen(&shell.look(first)) {
                    first += 5;
                }
            }
        }
        let _ = shell.started();
        REPORT.millis.store(millis(), Relaxed);

        if let Either::First((number, news)) = select(room.runner.news(), Timer::after_millis(5)).await {
            let told = match news {
                News::Fact(found) => Told::Found(Found::Ibutton(found)),
                News::Progress(at) => Told::Progress { done: at.done, total: at.total },
                News::Ended(end) => {
                    going = None;
                    let ending = room.ending.take().unwrap_or(Ending::Stopped);
                    say!("job {number} is over: {ending:?}, {:?}", end.why);
                    Told::Over(ending)
                }
            };
            shell.tell(number, told);
        }

        let now = millis();
        match contacts.read(keys.closed()) {
            Some((key, true)) => {
                say!("key {}", name(key));
                let job = going.as_ref().filter(|job| job.is_at_pins);
                match key {
                    Key::Left if job.is_some() => DROP.signal(()),
                    Key::Right if job.is_some() => OTHER.signal(()),
                    // More than the pulses that are ready last for.
                    Key::Up if job.is_some_and(|job| job.is_key) => asm::delay(64_000 * 120),
                    _ => shell.down(key, now),
                }
            }
            Some((key, false)) => shell.up(key, now),
            None => shell.tick(now),
        }

        if let Some(Going { number, .. }) = going {
            if !shell.wants(number) {
                room.runner.stop(number, Why::Person);
            }
            continue;
        }
        let begin = |_: &Work| {
            jobs += 1;
            Some(jobs)
        };
        let Some(order) = shell.order(begin) else { continue };
        let number = order.number;
        match &order.work {
            // It is over in a moment, and nobody presses a key meanwhile.
            Work::Home(work) => {
                let has = |screen: &str| System::cards().any(|card| screen.split('.').next() == Some(card.name));
                let tell = &mut |found| _ = shell.tell(number, Told::Found(Found::Home(found)));
                let ending = match home::run(&mut Files::new(&room.desk), work, &has, tell).await {
                    Ok(()) => Ending::Done,
                    Err(code) => Ending::Failed(code),
                };
                shell.tell(number, Told::Over(ending));
            }
            Work::Ibutton(work) => {
                use area::Work as W;
                let is_key = matches!(work, W::Use { .. });
                let is_at_pins = is_key
                    || matches!(work, W::Read(_) | W::Look | W::Search { .. } | W::Copy { .. } | W::CopyMemory { .. });
                let effect = order.work.effect();
                match room.runner.start(Job { number, effect, needs: Needs::IBUTTON, work: order }) {
                    Ok(()) => going = Some(Going { number, is_at_pins, is_key }),
                    Err(_) => _ = shell.tell(number, Told::Over(Ending::Failed(ProblemCode::Busy))),
                }
            }
        }
    }
}

#[inline(never)]
fn shell() -> &'static mut Shell<System> {
    let mut settings = Settings { sound: Some(false), ..Settings::default() };
    // Whoever presses the keys takes time to look at what comes of them.
    settings.lock.after = LockAfter::Never;
    let shell = Shell::new_in(lend!(shell), System::default, settings);
    shell.sd_card(SdCard::Missing);
    shell
}

fn millis() -> u32 {
    Instant::now().as_millis() as u32
}

fn known(state: State) -> SdCard {
    match state {
        State::Empty | State::Released => SdCard::Missing,
        State::Starting => SdCard::Reading,
        State::Ready { identity, .. } => SdCard::Ready { serial: identity.serial(), has_trash: false },
        State::Unread { .. } => SdCard::Bad(BadCard::Read),
    }
}

const fn name(key: Key) -> &'static str {
    match key {
        Key::Up => "Up",
        Key::Down => "Down",
        Key::Left => "Left",
        Key::Right => "Right",
        Key::Ok => "OK",
        Key::Back => "Back",
    }
}

/// All that the person can read there, in one line. Only not when the selected row comes after these.
#[inline(never)]
fn say_screen(look: &oxiflipper_ui::Look) -> bool {
    struct Flat;
    impl Write for Flat {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            text.split('\n').enumerate().try_for_each(|(at, part)| {
                if at > 0 {
                    Said.write_char(' ')?;
                }
                Said.write_str(part)
            })
        }
    }
    look.lend(|screen| {
        if let ScreenContent::Rows(ScreenRows { count, first, rows }) = &screen.content
            && *first + (rows.len() as u32) < *count
            && !rows.iter().any(|row| row.is_selected)
        {
            return false;
        }
        let add = |words: fmt::Arguments<'_>| _ = Flat.write_fmt(words);
        let title = screen.title.map_or("", |title| title.text);
        add(format_args!("{} screen {}: {title}", Instant::now().as_micros(), screen.name));
        match screen.content {
            ScreenContent::Rows(rows) => {
                for row in rows.rows {
                    let mark = if row.is_selected { '>' } else { ' ' };
                    add(format_args!(" |{mark}{}={}", row.text.map_or("", |text| text.text), row.value));
                }
            }
            ScreenContent::Lines(lines) => lines.lines.iter().for_each(|line| add(format_args!(" | {}", line.text))),
            ScreenContent::Unknown => {}
        }
        let _ = Said.write_char('\n');
        true
    })
}
