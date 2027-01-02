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
    alloc::Layout,
    cell::Cell,
    fmt::{self, Write},
    mem::{self, MaybeUninit},
    ops::Deref,
    ptr,
    sync::atomic::{AtomicPtr, AtomicU8, AtomicU32, Ordering::Relaxed},
    task::{Context, Poll},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Instant, Timer, with_timeout};
use oxiflipper_app::{Job, Needs, News, Runner, Tell, Why};
use oxiflipper_area_home as home;
use oxiflipper_area_ibutton as area;
use oxiflipper_card::Seen;
use oxiflipper_design::Key;
use oxiflipper_parts::{identity::Panel, keys::Contacts};
use oxiflipper_ports::{
    Files, Listening, Pool,
    mods::{self, Mods},
};
use oxiflipper_signal::Pulse;
use oxiflipper_ui::{
    Ending, Order, SdCard, Settings, Shell, Told, Work as _,
    oxi::{ProblemCode, ScreenContent, ScreenRows},
    settings::LockAfter,
};
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/beside.rs"]
mod beside;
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
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/from_card.rs"]
mod from_card;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "trial/in_flash.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod in_flash;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/piece.rs"]
mod piece;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod card;
    pub mod condition;
    pub mod sets;
}
#[path = "../src/ports"]
mod ports {
    pub mod antenna;
    pub mod clock;
    pub mod coil;
    pub mod contact;
    pub mod ear;
    pub mod emitter;
    pub mod files;
    pub mod key_pins;
    pub mod near;
    pub mod pins;
    pub mod power;
    pub mod reader;
    pub mod serial_ear;
    pub mod wires;
}
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
#[path = "../src/random.rs"]
mod random;
#[path = "trial/rest.rs"]
mod rest;
#[path = "../src/restart.rs"]
mod restart;
#[path = "../src/rooms.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod rooms;
#[path = "../src/second_core.rs"]
mod second_core;
#[path = "../src/secrets.rs"]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod shared;
#[path = "../src/signals/mod.rs"]
mod signals;
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/slips.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod slips;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/stand.rs"]
mod stand;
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
#[path = "../src/wait_room.rs"]
mod wait_room;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use beside::beyond;
use board::Board;
use header::five_volts;
use in_flash::{InFlash, in_flash};
use keys::Keys;
use loader::Doing;
use platform::sets::{self, Lacks, Sets};
use ports::{clock::Ticking, ear::InfraredEar, files::OwnDesk};
use shared::{DisplayAndCard, Shared};
use signals::{Dma, Lane, Rings};
use turns::Turns;

/// The catalog of the device shows no area that is only begun, so this has one of its own, made by the same macro.
mod areas {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        ibutton: Ibutton = oxiflipper_area_ibutton::Ibutton;
    }
}

type System = areas::System<InFlash>;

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

/// It is too large for the memory that is always there, so it lies in the arena, as the shelf, the rings and the shell do.
struct InTheArena(AtomicPtr<Report>);

static REPORT: InTheArena = InTheArena(AtomicPtr::new(ptr::null_mut()));

impl InTheArena {
    /// The first thing that is done.
    fn lie_in(&self, arena: &'static Arena) {
        // SAFETY: a report has only atomics, so whatever the arena starts with is a value of one.
        self.0.store(unsafe { place::<Report>(arena).assume_init_mut() }, Relaxed);
    }
}

impl Deref for InTheArena {
    type Target = Report;

    fn deref(&self) -> &Report {
        // SAFETY: `begin` puts it there before anything else, for good.
        defmt::unwrap!(unsafe { self.0.load(Relaxed).as_ref() })
    }
}

/// Room for one of these in the arena, and nobody else's from then on.
#[expect(clippy::mut_from_ref, reason = "it is in a block of its own")]
fn place<T>(arena: &'static Arena) -> &'static mut MaybeUninit<T> {
    let block = defmt::unwrap!(arena.block(Layout::new::<T>()));
    let mut place = block.start().cast::<MaybeUninit<T>>();
    mem::forget(block);
    // SAFETY: the block is as large as one and lies as one has to. It is never given back, so nobody else gets it.
    unsafe { place.as_mut() }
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
    /// Each with the part of the area that wants it.
    runner: Runner<(u8, Order<slips::Work>), slips::Found, 4>,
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
    start();
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    card: board::Card,
    display: display::Wires,
    panel: Panel,
    keys: keys::Wires,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    radios::rest(&mut *defmt::unwrap!(shared.bench.try_take()));
    let (card, display, keys) = (board.card, board.display, board.keys);
    let parts = Parts { shared, card, display, panel: board.identity.panel, keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    defmt::unwrap!(beyond!(card::Keeper, arena)).write(card::keeper(card.detect, shared))
}

/// What only tasks share is made here, as in the firmware.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, display, panel, keys } = parts;
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let keeper = keeper(card, shared, arena);
    REPORT.lie_in(arena);
    REPORT.start();
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { front, asked, .. } = platform::card::start(tasks, keeper, &Ticking);
    let room: &Room =
        defmt::unwrap!(cortex_m::singleton!(: Room = Room { runner: Runner::new(), ending: Cell::new(None) }));
    let rooms = in_flash(arena);
    let random: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    tasks.spawn(defmt::unwrap!(work(Sets { shared, shelves: rooms.0, arena, keeper, random }, front, room)));
    tasks.spawn(defmt::unwrap!(take_over(shared, room)));
    tasks.spawn(defmt::unwrap!(watch_5_volts()));
    let device = Device { bus: &shared.display_and_card, panel, keeper, desk: asked, room };
    tasks.spawn(defmt::unwrap!(run(device, display, keys, arena, rooms)));
}

/// Does the works of the area, one after the other. The code of the contact comes from the card for each of them.
#[embassy_executor::task]
async fn work(sets: Sets, desk: OwnDesk, room: &'static Room) {
    let mut desk = desk;
    let arena = sets.arena;
    let shelf = place(arena).write(area::Shelf::new());
    loop {
        let (running, (part, order)) = room.runner.next().await;
        let Order { number, work: given, permit, place, .. } = order;
        let Some(work) = given.look::<area::Ibutton>() else { continue };
        let telling = given.telling::<area::Ibutton>(running.tell());
        DROP.reset();
        say!("job {number} begins: {}", work.name());
        let free = arena.free();
        {
            let tell = Tell::new(&telling);
            let (permit, stop) = (permit.as_ref(), running.stop());
            let mut lends = Some((Files::new(desk.card()), &mut *shelf, &tell));
            let does = running.run(&Ticking, async || {
                sets.ibutton(stop, &mut |sets::Ibutton { contact, .. }| {
                    let (files, shelf, tell) = lends.take()?;
                    say!("job {number} has the contact");
                    Doing::in_flash(arena, async move {
                        let mut bench = area::Bench { contact: &mut { contact }, files, clock: &Ticking, shelf };
                        bench.run_part(part, work, place.opening, permit, stop, tell).await
                    })
                })
                .await
            });
            room.ending.set(match select(does, DROP.wait()).await {
                Either::First(Some(Err(lacks))) => {
                    let why = match lacks {
                        Lacks::Room => "no room",
                        Lacks::Turn => "nobody waits",
                        Lacks::Pin => "no pin",
                        Lacks::Code(_) => "no code",
                    };
                    say!("job {number} has no contact: {why}");
                    Some(Ending::Failed(ProblemCode::NotFound))
                }
                Either::First(done) => done.and_then(Result::ok),
                Either::Second(()) => {
                    say!("job {number} is dropped");
                    None
                }
            });
        }
        rest::not_at_rest(|what| say!("{what} is not at rest"));
        if sets.shared.needs_low_rail() {
            say!("the 3.3 V of the header is not at rest");
        }
        if arena.free() != free {
            say!("its memory is not at rest");
        }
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
    /// For the first screen, whose works are done here.
    desk: OwnDesk,
    room: &'static Room,
}

/// There are no apps on this card.
struct NoMods;

impl mods::Shelf for NoMods {
    fn poll_ask(&self, _: &mut Context<'_>, _: &mut mods::Ask<'_>) -> Poll<Result<mods::Answer, mods::Trouble>> {
        Poll::Ready(Err(mods::Trouble::NotFound))
    }

    fn give_up(&self) {}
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
async fn run(device: Device, display: display::Wires, keys: keys::Wires, arena: &'static Arena, rooms: InFlash) {
    let Device { bus, panel, keeper, mut desk, room } = device;
    display::start(display, bus, panel);
    let keys = Keys::new(keys);
    let shell = shell(arena, rooms);
    // The shell hears of it only when the work is over: it draws what is new, and the stack has no room for both.
    let found = place(arena).write(heapless::Vec::<home::Found, 24>::new());
    let mut contacts = Contacts::default();
    let (mut going, mut jobs) = (None::<Going>, 0);
    let mut listener = defmt::unwrap!(keeper.listen());
    let mut shown = None;
    shell.start_up(millis());
    loop {
        if shell.is_due() {
            if let Some(picture) = shell.picture() {
                display::show(picture).await;
            }
            let look = shell.revision();
            if shown.replace(look) != Some(look) {
                say_what_is_there(shell);
            }
        }
        REPORT.millis.store(millis(), Relaxed);

        let news = match select3(room.runner.news(), listener.next(), Timer::after_millis(5)).await {
            Either3::First(news) => Some(news),
            Either3::Second(seen) => {
                shell.sd_card(match seen {
                    Seen::Missing | Seen::Bad(_) => SdCard::Missing,
                    Seen::Reading => SdCard::Reading,
                    Seen::Ready { serial } => SdCard::Ready { serial, has_trash: false },
                });
                None
            }
            Either3::Third(()) => None,
        };
        if let Some((number, news)) = news {
            let told = match news {
                News::Fact(found) => Told::Found(found),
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
        let number = jobs + 1;
        let Some(order) = shell.order(|_| Some(number)) else { continue };
        jobs = number;
        let (part, effect) = (order.work.part.part, order.work.effect());
        let Ok(order) = shell.whole(order) else {
            shell.tell(number, Told::Over(Ending::Stopped));
            continue;
        };
        match (order.work.look::<home::Home>(), order.work.look::<area::Ibutton>()) {
            // It is over in a moment, and nobody presses a key meanwhile.
            (Some(work), _) => {
                let has = |screen: &str| System::cards().any(|card| screen.split('.').next() == Some(card.name));
                let give = &mut |new| _ = found.push(new);
                let mut files = Files::new(desk.card());
                let ending = match home::run(&mut files, &mut Mods::new(&NoMods), work, &has, give).await {
                    Ok(()) => Ending::Done,
                    Err(code) => Ending::Failed(code),
                };
                for found in found.drain(..) {
                    if let Some(found) = order.work.found::<home::Home>(found) {
                        shell.tell(number, Told::Found(found));
                    }
                }
                shell.tell(number, Told::Over(ending));
            }
            (_, Some(work)) => {
                use area::Work as W;
                let is_key = matches!(work, W::Use { .. });
                let is_at_pins = is_key
                    || matches!(work, W::Read(_) | W::Look | W::Search { .. } | W::Copy { .. } | W::CopyMemory { .. });
                match room.runner.start(Job { number, effect, needs: Needs::IBUTTON, work: (part, order) }) {
                    Ok(()) => going = Some(Going { number, is_at_pins, is_key }),
                    Err(_) => _ = shell.tell(number, Told::Over(Ending::Failed(ProblemCode::Busy))),
                }
            }
            _ => defmt::unreachable!("it is of another area"),
        }
    }
}

#[inline(never)]
fn shell(arena: &'static Arena, rooms: InFlash) -> &'static mut Shell<System> {
    let mut settings = Settings { sound: Some(false), ..Settings::default() };
    // Whoever presses the keys takes time to look at what comes of them.
    settings.lock.after = LockAfter::Never;
    let shell = Shell::new_in(place(arena), || System::new(rooms), settings);
    shell.condition = Some(platform::condition::now(&shell.settings.clock));
    shell.sd_card(SdCard::Reading);
    shell
}

fn millis() -> u32 {
    Instant::now().as_millis() as u32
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

/// Apart, because a look is large, and the stack has no room for it while the shell draws.
#[inline(never)]
fn say_what_is_there(shell: &mut Shell<System>) {
    // A long list says a few rows at a time.
    let mut first = 0;
    while !say_screen(&shell.look(first)) {
        first += 5;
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
