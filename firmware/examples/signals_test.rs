// SPDX-License-Identifier: GPL-3.0-only

//! Puts the drivers of `signals` on trial, one after the other, while the display draws, the bus of the card is at work
//! and somebody presses keys. scripts/signals-test/run.py runs it in the emulator, plays the other side, and says how
//! far each signal was off.
//!
//! Right goes to the next trial. The ones that send do it when OK is pressed, and never by themselves.
//!
//! It is also the first test on a device: it begins with the infrared receiver, which sends nothing, and shows what came of
//! a remote. The one that copies a card is the first test of RFID, and does what a person does with a card. What both have
//! to show is in docs/architecture/signals.md. After it, the last two do the same with the jobs and screens of the area.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    cell::Cell,
    convert::Infallible,
    fmt::{self, Write},
    mem::MaybeUninit,
    ops::Deref,
    pin::Pin,
    sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_stm32::{
    interrupt,
    interrupt::InterruptExt,
    pac,
    spi::{Config, Spi},
};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use oxiflipper_design::{
    Action, Canvas, Content, Details, Fact, Frame, Key, Line, Moment, Page, Scroll, Signal as Says, Touch, Turn, View,
};
use oxiflipper_edges::{Heard, Hold, Slot};
use oxiflipper_files::Writer;
use oxiflipper_infrared::{Decoder, Found};
use oxiflipper_parts::{identity::Panel, keys::Contacts};
use oxiflipper_ports::{self as port, Blanking, Late, Listening, Loading, Permit, Reading, Sender, Stop, Unsent};
use oxiflipper_rfid::{Card, Demodulation, Progress, Protocol, Reader, Writing};
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse, Source};
use oxiflipper_subghz::{Receiver, Selection};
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
#[path = "../src/clock.rs"]
mod clock;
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
#[path = "../src/jobs/mod.rs"]
mod jobs;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/ports/mod.rs"]
mod ports;
#[path = "../src/random.rs"]
mod random;
#[path = "../src/restart.rs"]
mod restart;
#[path = "trial/rfid.rs"]
mod rfid;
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

use bench::Bench;
use board::Board;
use interrupts::Interrupts;
use keys::Keys;
use ports::{
    coil::{Parts, RfidCoil},
    ear::InfraredEar,
    emitter::{InfraredLight, Lamp},
};
use shared::{DisplayAndCard, Shared};
use signals::{Dma, Ear, Lane, Rings, ibutton, infrared, subghz};
use turns::Turns;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [AtomicU8; 16],
    trial: AtomicU32,
    /// How often a part of a trial was over.
    done: AtomicU32,
    millis: AtomicU32,
    pictures: AtomicU32,
    /// The longest that one of them kept everybody else waiting, in microseconds.
    longest: AtomicU32,
    /// Blocks that went over the bus of the card.
    blocks: AtomicU32,
    keys: AtomicU32,
    /// How many places of `heard` and `said` were written since the start.
    heard_length: AtomicU32,
    said_length: AtomicU32,
    heard: [AtomicI32; HEARD],
    said: [AtomicU8; SAID],
}

const HEARD: usize = 8192;
const SAID: usize = 8192;

/// In `heard`, beside lengths in microseconds, which are negative while the pin is low.
const SILENCE: i32 = 0;
const LOST: i32 = i32::MIN;

/// The arena, which no module uses here. The shell and the jobs of an area need more stack than there is beside the shell
/// itself, so the stack is here too, with nothing below it but the future of a job.
#[repr(C, align(8))]
struct Arena {
    report: Report,
    rings: MaybeUninit<[[AtomicU32; jobs::rfid::PLACES]; 2]>,
    work: [MaybeUninit<u64>; 4096],
    stack: [MaybeUninit<u64>; 6 * 1024],
}

const _: () = assert!(size_of::<Arena>() <= 136 * 1024, "the arena has 136 KB");

impl Arena {
    /// It has the room, at an address that suits any number, and nothing else is there.
    fn get() -> *mut Self {
        unsafe extern "C" {
            static mut _arena_start: u32;
        }
        (&raw mut _arena_start).cast()
    }
}

/// A future that lies there, as the one of a job makes the task too big to be put together on the stack.
struct Placed<'p, F>(&'p mut MaybeUninit<F>);

impl<'p, F> Placed<'p, F> {
    fn new(place: &'p mut [MaybeUninit<u64>], future: F) -> Self {
        assert!(size_of::<F>() <= size_of_val(place) && align_of::<F>() <= align_of::<u64>());
        // SAFETY: it has the room for one, which may be anything until it is written.
        let place = unsafe { &mut *place.as_mut_ptr().cast::<MaybeUninit<F>>() };
        place.write(future);
        Self(place)
    }

    fn get(&mut self) -> Pin<&mut F> {
        // SAFETY: it was written in `new`, and stays where it is until it is dropped.
        unsafe { Pin::new_unchecked(self.0.assume_init_mut()) }
    }
}

impl<F> Drop for Placed<'_, F> {
    fn drop(&mut self) {
        // SAFETY: nobody uses it after this.
        unsafe { self.0.assume_init_drop() }
    }
}

struct InTheArena;

static REPORT: InTheArena = InTheArena;

impl Deref for InTheArena {
    type Target = Report;

    fn deref(&self) -> &Report {
        // SAFETY: nobody writes to it but through this, and whatever it starts with is a value of these.
        unsafe { &(*Arena::get()).report }
    }
}

impl Report {
    fn start(&self) {
        let counts = [&self.trial, &self.done, &self.millis, &self.pictures, &self.longest, &self.blocks, &self.keys];
        counts.into_iter().chain([&self.heard_length, &self.said_length]).for_each(|count| count.store(0, Relaxed));
        self.mark.iter().zip(b"oxi signal test2").for_each(|(place, letter)| place.store(*letter, Relaxed));
    }
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// The keys that a trial waits for.
static OK: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static RIGHT: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static BACK: Signal<CriticalSectionRawMutex, ()> = Signal::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    // SAFETY: nobody else has that memory, and what is on this stack is not looked at again.
    unsafe {
        let stack = (&raw const (*Arena::get()).stack).add(1);
        asm::bootstrap(stack.cast(), start as fn() -> ! as *const u32)
    }
}

fn start() -> ! {
    REPORT.start();
    let shell =
        rfid::prepare(defmt::unwrap!(cortex_m::singleton!(: MaybeUninit<rfid::Screens> = MaybeUninit::uninit())));
    start_tasks(shell);
    loop {
        asm::wfi();
    }
}

#[inline(never)]
fn start_tasks(shell: &'static mut rfid::Screens) {
    let board = Board::take();
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    let panel = board.identity.panel;
    tasks.spawn(defmt::unwrap!(draw(board.display, panel, &shared.display_and_card)));
    tasks.spawn(defmt::unwrap!(carry(&shared.display_and_card)));
    tasks.spawn(defmt::unwrap!(press(board.keys)));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(try_all(shared, shell)));
}

/// How many letters are on the page that the display draws over and over. With none, it draws nothing.
static LETTERS: AtomicU32 = AtomicU32::new(0);

/// Letters that the display does not have, which take the longest to lay out: docs/architecture/sandbox.md has the search
/// for them. No screen has room for more than this.
static PAGE: [u8; 3780] = [b'\t'; _];

fn draw_page(frame: &mut Frame, letters: usize) {
    // As far down as anyone can ask for between two pictures.
    let scroll = Scroll::down(100);
    (0..2).for_each(|_| scroll.touch(Touch::Press(Key::Right)));
    let text = core::str::from_utf8(&PAGE[..letters]).unwrap_or_default();
    let view = View { action: Some(Action::hold("a")), ..View::new("a", Content::Page(Page::new(text, &scroll))) };
    view.draw(&mut Canvas::new(frame, Turn::ALL[0], Moment::default()));
}

/// How far the infrared of a remote gets: to the timer, over DMA to the memory, and to a decoder.
fn draw_what_came(frame: &mut Frame) {
    let timer = Line::from_format(format_args!("{:04X}", pac::TIM2.sr().read().0));
    let [rose, fell] = [0, 1].map(|channel| pac::DMA2.ch(channel).ndtr().read().ndt());
    let dma = Line::from_format(format_args!("{rose} {fell}"));
    draw_facts(frame, "Infrared", [("Timer", timer.as_str()), ("DMA", dma.as_str())]);
}

/// What OK does next with the antenna of RFID, and what the port tells.
static NEXT: Mutex<CriticalSectionRawMutex, &'static str> = Mutex::new("");
static HAS_READER: AtomicBool = AtomicBool::new(false);

fn draw_the_antenna(frame: &mut Frame) {
    let timer = pac::TIM1;
    let is_on = pac::RCC.apb2enr().read().tim1en() && timer.cr1().read().cen() && timer.bdtr().read().moe();
    let hertz = if is_on { 64_000_000 / (u32::from(timer.arr().read().arr()) + 1) } else { 0 };
    let field = Line::from_format(format_args!("{hertz} Hz"));
    let reader = if HAS_READER.load(Relaxed) { "is there" } else { "none" };
    draw_facts(
        frame,
        NEXT.lock(|next| *next),
        [("Field", if is_on { field.as_str() } else { "off" }), ("Reader", reader)],
    );
}

/// Two of a kind of trial, how many pulses came, and the last thing that was said.
fn draw_facts(frame: &mut Frame, title: &str, [one, other]: [(&str, &str); 2]) {
    let came = Line::from_format(format_args!("{}", REPORT.heard_length.load(Relaxed)));
    let mut said = [0; 40];
    let at = REPORT.said_length.load(Relaxed) as usize;
    for (back, letter) in (1..).zip(said.iter_mut().rev()).take(at) {
        *letter = REPORT.said[(at - back) % SAID].load(Relaxed);
    }
    let last = core::str::from_utf8(&said).unwrap_or_default().trim_end();
    let last = last.rsplit(['\n', '\0']).next().unwrap_or_default();
    let scroll = Scroll::default();
    let facts = [
        Fact::new("Pulses", came.as_str()),
        Fact::new(one.0, one.1),
        Fact::new(other.0, other.1),
        Fact::new("Last", last),
    ];
    let content = Content::Details(Details { facts: &facts, scroll: &scroll });
    View::new(title, content).draw(&mut Canvas::new(frame, Turn::ALL[0], Moment::default()));
}

/// To feel, to hear and to see without looking at the display.
fn show(says: Says) {
    let pattern = says.pattern();
    feedback::play(pattern);
    light::wish(light::Wish { color: Some(pattern.color), is_display_lit: true });
}

/// A picture every 20 ms, and with each as long without a turn for anybody as it takes to draw, and as the display takes on
/// the chip for one. Its bus takes no time in the emulator.
#[embassy_executor::task]
async fn draw(wires: display::Wires, panel: Panel, bus: &'static Turns<DisplayAndCard>) {
    const A_PICTURE: u32 = 64 * 3000;
    let mut display = defmt::unwrap!(display::Display::start(wires, bus, panel).await);
    loop {
        let turn = bus.take().await;
        let before = Instant::now();
        let mut frame = Frame::new();
        match LETTERS.load(Relaxed) {
            0 => match REPORT.trial.load(Relaxed) {
                1 => draw_what_came(&mut frame),
                4 | 5 | 17 => draw_the_antenna(&mut frame),
                _ => {}
            },
            letters => draw_page(&mut frame, letters as usize),
        }
        defmt::unwrap!(display.show(turn, &frame));
        asm::delay(A_PICTURE);
        REPORT.longest.fetch_max(before.elapsed().as_micros() as u32, Relaxed);
        REPORT.pictures.fetch_add(1, Relaxed);
        REPORT.millis.store(Instant::now().as_millis() as u32, Relaxed);
        Timer::after_millis(20).await;
    }
}

/// Blocks over the bus of the card, with DMA, and with nobody selected.
#[embassy_executor::task]
async fn carry(bus: &'static Turns<DisplayAndCard>) {
    let mut block = [0xff_u8; 512];
    loop {
        {
            let mut turn = bus.take().await;
            let part = &mut *turn;
            let mut spi = Spi::new(
                part.spi.reborrow(),
                part.spi_clock.reborrow(),
                part.spi_out.reborrow(),
                part.spi_in.reborrow(),
                part.out_dma.reborrow(),
                part.in_dma.reborrow(),
                Interrupts,
                Config::default(),
            );
            defmt::unwrap!(spi.transfer_in_place(&mut block).await);
        }
        REPORT.blocks.fetch_add(1, Relaxed);
        Timer::after_millis(3).await;
    }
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
            REPORT.keys.fetch_add(1, Relaxed);
            match key {
                Key::Ok => OK.signal(()),
                Key::Right => RIGHT.signal(()),
                Key::Back => BACK.signal(()),
                _ => {}
            }
        }
    }
}

macro_rules! rings {
    ($length:literal) => {{
        let memory: Option<&'static mut _> = cortex_m::singleton!(
            : [[AtomicU32; $length]; 2] = [const { [const { AtomicU32::new(0) }; $length] }; 2]
        );
        Rings::new(defmt::unwrap!(memory))
    }};
}

#[embassy_executor::task]
async fn try_all(shared: &'static Shared, shell: &'static mut rfid::Screens) {
    let mut turn = shared.bench.take().await;
    let bench = &mut *turn;
    let rings = &mut rings!(512);
    // A card that turns the phase of its field needs them the fastest.
    // SAFETY: this task is there once, and nobody else asks for them.
    let large = unsafe { &mut (*Arena::get()).rings };
    let large = &mut Rings::new(large.write([const { [const { AtomicU32::new(0) }; _] }; 2]));
    for trial in 1..=17 {
        REPORT.trial.store(trial, Relaxed);
        let work = async {
            match trial {
                1 => hear_infrared(bench, rings).await,
                2 => hear_too_late(bench, rings).await,
                3 => hear_subghz(bench, rings).await,
                4 => hear_a_card(bench, large, Demodulation::Ask).await,
                5 => hear_a_card(bench, large, Demodulation::Psk).await,
                6 => hear_a_key(bench, rings).await,
                7 => ask_a_key(bench).await,
                8 => be_a_key(bench).await,
                9 => find_a_reader(bench, large).await,
                10 => send_infrared(bench, rings).await,
                11 => send_subghz(bench, rings).await,
                12 => write_a_card(bench, large).await,
                13 => be_a_card(bench, large).await,
                14 => be_a_key_that_talks(bench, rings).await,
                15 => stop_halfway(bench, rings, large).await,
                16 => learn_and_send(bench, rings).await,
                _ => copy_a_card(bench, large).await,
            }
        };
        until_right(work).await;
    }
    // A job takes the bench by itself.
    drop(turn);
    for (trial, steps) in (18..).zip([rfid::Steps::Copy, rfid::Steps::Lock]) {
        REPORT.trial.store(trial, Relaxed);
        // SAFETY: this task is there once, and the trial before is over.
        let place = unsafe { &mut (*Arena::get()).work };
        until_right(Placed::new(place, rfid::run(steps, shell, shared, large, say)).get()).await;
    }
    REPORT.trial.fetch_add(1, Relaxed);
}

/// Whatever it is at, the next key ends it.
async fn until_right(work: impl Future) {
    select(join(work, core::future::pending::<()>()), RIGHT.wait()).await;
    say_what_is_not_at_rest();
}

// What each driver borrows.
macro_rules! dma {
    ($bench:expr, $rings:expr) => {
        Dma {
            first: $bench.dma2_channel_1.reborrow(),
            second: $bench.dma2_channel_2.reborrow(),
            rings: $rings.reborrow(),
        }
    };
}

macro_rules! ear {
    ($bench:expr, $rings:expr) => {
        Ear {
            timer: $bench.timer_2.reborrow(),
            dma: dma!($bench, $rings),
            comparator: $bench.rfid_comparator.reborrow(),
            pin: $bench.rfid_in.reborrow(),
        }
    };
}

macro_rules! coil {
    ($bench:expr, $lane:expr) => {
        RfidCoil::new(
            Parts {
                timer_1: $bench.timer_1.reborrow(),
                timer_2: $bench.timer_2.reborrow(),
                out: &mut $bench.rfid_out,
                pull: $bench.nfc_or_rfid.reborrow(),
                contact: $bench.ibutton.reborrow(),
                clock: $bench.rfid_carrier.reborrow(),
                comparator: $bench.rfid_comparator.reborrow(),
                input: $bench.rfid_in.reborrow(),
            },
            $lane,
        )
    };
}

/// Which pulses a trial sends. run.py makes the same ones.
struct Pulses {
    left: u32,
    random: u32,
    shortest: u32,
    span: u32,
    level: Level,
}

impl Pulses {
    /// One of 16 is a hundred times as long.
    const fn new(count: u32, shortest: u32, span: u32) -> Self {
        Self { left: count, random: 0x1234_5678, shortest, span, level: Level::High }
    }
}

impl Iterator for Pulses {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        self.left = self.left.checked_sub(1)?;
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        let length = self.shortest + (self.random >> 8) % self.span;
        let is_long = self.random.is_multiple_of(16);
        let pulse = Pulse::new(self.level, if is_long { length * 100 } else { length });
        self.level = !self.level;
        Some(pulse)
    }
}

/// Has some pulses, and then none for longer than the ring lasts.
struct Slow {
    pulses: Pulses,
    was_away: bool,
}

impl Source for Slow {
    type Error = Infallible;

    async fn fill(&mut self, pulses: &mut [Pulse]) -> Result<usize, Infallible> {
        if self.pulses.left < 500 && !core::mem::replace(&mut self.was_away, true) {
            Timer::after_secs(10).await;
        }
        self.pulses.fill(pulses).await
    }
}

/// In microseconds: the longest space inside of a signal, and more than any that a code has at its end.
const DARK: u32 = 150_000;

async fn hear_infrared(bench: &mut Bench, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
    let mut listening = Listening::new(&mut ear, DARK);
    loop {
        learn(&mut listening).await;
        REPORT.done.fetch_add(1, Relaxed);
    }
}

/// Says what it hears until OK is pressed. Its decoder knows nothing at the start, as the recorded answers are from.
async fn learn(listening: &mut Listening<'_>) {
    let mut decoder = Decoder::default();
    let mut pulses = [Pulse::low(0); 32];
    loop {
        let Either::First(heard) = select(listening.hear(&mut pulses), OK.wait()).await else { return };
        note_all(heard, &pulses);
        match heard {
            port::Heard::Pulses(count) => {
                pulses[..count].iter().filter_map(|pulse| decoder.feed(*pulse)).for_each(tell)
            }
            port::Heard::Silence => decoder.silence().into_iter().for_each(tell),
            port::Heard::Lost => {}
        }
    }
}

fn tell(found: Found) {
    let message = found.message;
    let (name, repeat) = (message.protocol().name(), if found.is_repeat { " repeat" } else { "" });
    say(format_args!("{name} 0x{:X} 0x{:X}{repeat}\n", message.address(), message.command()));
}

fn note_all(heard: port::Heard, pulses: &[Pulse]) {
    match heard {
        port::Heard::Pulses(count) => pulses[..count].iter().for_each(|pulse| note(Heard::Pulse(*pulse))),
        port::Heard::Silence => note(Heard::Silence),
        port::Heard::Lost => note(Heard::Lost),
    }
}

/// What it heard, or none when OK asks for a decoder that knows nothing yet, as the recorded answers are from.
async fn unless_ok(hear: impl Future<Output = Heard>) -> Option<Heard> {
    match select(hear, OK.wait()).await {
        Either::First(heard) => {
            note(heard);
            Some(heard)
        }
        Either::Second(()) => {
            REPORT.done.fetch_add(1, Relaxed);
            None
        }
    }
}

/// Is away for so long that the ring is full many times over, once after each time that OK is pressed.
async fn hear_too_late(bench: &mut Bench, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
    let mut listening = Listening::new(&mut ear, DARK);
    let mut pulses = [Pulse::low(0); 32];
    let mut was_away = false;
    loop {
        match select(listening.hear(&mut pulses), OK.wait()).await {
            Either::First(heard) => {
                note_all(heard, &pulses);
                if !was_away {
                    was_away = true;
                    Timer::after_secs(3).await;
                }
            }
            Either::Second(()) => {
                was_away = false;
                REPORT.done.fetch_add(1, Relaxed);
            }
        }
    }
}

/// Commands for the CC1101, one after the other.
fn order_the_chip(bench: &mut Bench, commands: &[&[u8]]) {
    let mut spi = Spi::new_blocking(
        bench.spi.reborrow(),
        bench.spi_clock.reborrow(),
        bench.spi_out.reborrow(),
        bench.spi_in.reborrow(),
        Config::default(),
    );
    for command in commands {
        bench.subghz_select.set_low();
        defmt::unwrap!(spi.blocking_write(command));
        bench.subghz_select.set_high();
    }
}

async fn hear_subghz(bench: &mut Bench, rings: &mut Rings<'static>) {
    // The chip gives its data to the pin as it comes, on 433.92 MHz, and listens. None of it sends.
    order_the_chip(bench, &[&[0x02, 0x0d], &[0x4d, 0x10, 0xb0, 0x71], &[0x34]]);
    let mut air = subghz::Air::new(bench.timer_2.reborrow(), dma!(bench, rings), bench.subghz_data.reborrow());
    let mut receiver = Receiver::new(Selection::ALL);
    loop {
        let Some(heard) = unless_ok(air.hear()).await else {
            receiver = Receiver::new(Selection::ALL);
            continue;
        };
        let found = match heard {
            Heard::Pulse(pulse) => receiver.feed(pulse),
            Heard::Silence => receiver.silence(),
            Heard::Lost => None,
        };
        if let Some(code) = found {
            let mut writer = Writer::new(code.lines());
            let mut piece = [0; 64];
            loop {
                let length = writer.fill(&mut piece);
                if length == 0 {
                    break;
                }
                say_bytes(&piece[..length]);
            }
            say(format_args!("\n"));
        }
    }
}

/// The field comes on with the first OK. Each other one asks for a reader that knows nothing yet, and so for the same card
/// once more.
async fn hear_a_card(bench: &mut Bench, rings: &mut Rings<'static>, demodulation: Demodulation) {
    let lane = Lane::new(dma!(bench, rings));
    let mut coil = coil!(bench, &lane);
    let next = if demodulation == Demodulation::Ask { "OK: field, ASK" } else { "OK: field, PSK" };
    NEXT.lock(|place| *place = next);
    OK.wait().await;
    let mut reading = Reading::new(&mut coil, demodulation.field());
    let mut pulses = [Pulse::low(0); 32];
    loop {
        show(Says::Working);
        let (mut reader, mut last) = (Reader::new(demodulation), None);
        while let Either::First(heard) = select(reading.hear(&mut pulses), OK.wait()).await {
            note_all(heard, &pulses);
            let port::Heard::Pulses(count) = heard else { continue };
            for card in pulses[..count].iter().filter_map(|pulse| reader.feed(*pulse)) {
                if last.replace(card) != Some(card) {
                    show(Says::Done);
                    say_card(&card, "");
                }
            }
        }
        REPORT.done.fetch_add(1, Relaxed);
    }
}

fn say_card(card: &Card, after: &str) {
    say(format_args!("{} ", card.protocol().name()));
    card.data().iter().for_each(|byte| say(format_args!("{byte:02X}")));
    say(format_args!("{after}\n"));
}

async fn hear_a_key(bench: &mut Bench, rings: &mut Rings<'static>) {
    let mut talker =
        ibutton::Talker::new(ear!(bench, rings), bench.ibutton.reborrow(), bench.nfc_or_rfid.reborrow()).await;
    loop {
        note(talker.hear().await);
    }
}

/// The times of upstream for a 1-Wire bus, in `one_wire_host.c`.
const RESET: Slot = Slot { low: 480, look: Some(70), rest: 410 };
const ONE: Slot = Slot { low: 9, look: None, rest: 64 };
const ZERO: Slot = Slot { low: 64, look: None, rest: 14 };
const READ: Slot = Slot { low: 9, look: Some(9), rest: 55 };
const READ_ROM: u8 = 0x33;
const OVERDRIVE_SKIP_ROM: u8 = 0x3c;

async fn ask_a_key(bench: &mut Bench) {
    loop {
        OK.wait().await;
        let mut host = ibutton::Host::new(bench.ibutton.reborrow());
        let is_there = !host.slot(RESET).await;
        for bit in 0..8 {
            host.slot(if READ_ROM >> bit & 1 == 1 { ONE } else { ZERO }).await;
        }
        let mut rom = [0; 8];
        for bit in 0..64 {
            rom[bit / 8] |= u8::from(host.slot(READ).await) << (bit % 8);
        }
        say(format_args!("{is_there}"));
        rom.iter().for_each(|byte| say(format_args!(" {byte:02X}")));
        say(format_args!("\n"));
        REPORT.done.fetch_add(1, Relaxed);
    }
}

/// A key that says one number, at overdrive speed too when it is told to. The protocols have the whole ones.
struct Number {
    bits: u64,
    /// How many bits of the command came, and then of the answer. None before a reset.
    at: Option<u8>,
    command: u8,
    is_fast: bool,
}

impl Number {
    const fn new(bits: u64) -> Self {
        Self { bits, at: None, command: 0, is_fast: false }
    }
}

impl oxiflipper_edges::Key for Number {
    fn answer(&self) -> Option<u32> {
        let bit = self.at?.checked_sub(8).filter(|bit| *bit < 64 && self.command == READ_ROM)?;
        (self.bits >> bit & 1 == 0).then_some(if self.is_fast { 3 } else { 30 })
    }

    fn rose(&mut self, low: u32) -> Option<Hold> {
        if low >= if self.is_fast { 48 } else { 400 } {
            self.is_fast &= low <= 80;
            self.at = None;
            return Some(if self.is_fast { Hold { after: 2, low: 10 } } else { Hold { after: 20, low: 100 } });
        }
        // The first time that the wire falls after a reset is the key itself.
        let at = self.at.map_or(0, |at| (at + 1).min(72));
        if (1..=8).contains(&at) {
            let bit = low <= if self.is_fast { 2 } else { 20 };
            self.command = self.command >> 1 | u8::from(bit) << 7;
            self.is_fast |= at == 8 && self.command == OVERDRIVE_SKIP_ROM;
        }
        self.at = Some(at);
        None
    }

    fn is_fast(&self) -> bool {
        self.is_fast
    }
}

async fn be_a_key(bench: &mut Bench) {
    let mut key = Number::new(0x8967_4523_0123_4501);
    ibutton::be_key(wire(bench), &mut key).await;
}

fn wire(bench: &mut Bench) -> ibutton::Wire<'_> {
    ibutton::Wire {
        contact: bench.ibutton.reborrow(),
        line: bench.line_14.reborrow(),
        edge: &mut bench.line_14_interrupt,
        timer: bench.timer_1.reborrow(),
        alarm: &mut bench.timer_1_round,
        pull: bench.nfc_or_rfid.reborrow(),
    }
}

async fn find_a_reader(bench: &mut Bench, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let mut coil = coil!(bench, &lane);
    loop {
        let permit = pressed().await;
        judge(with_timeout(Duration::from_millis(300), Loading::new(&mut coil, &permit).reader(false)).await.is_ok());
    }
}

/// Only a key makes one.
struct Pressed;

impl Permit for Pressed {}

async fn pressed() -> Pressed {
    OK.wait().await;
    Pressed
}

/// Notes how far ahead of the light it is when it is asked for more.
struct Watched {
    pulses: Pulses,
    /// All pulses so far, without the last one, in microseconds.
    given: u64,
    last: u64,
    asked_at: Option<Instant>,
    furthest: u64,
}

impl Watched {
    const fn new(pulses: Pulses) -> Self {
        Self { pulses, given: 0, last: 0, asked_at: None, furthest: 0 }
    }
}

impl Source for Watched {
    type Error = Infallible;

    async fn fill(&mut self, pulses: &mut [Pulse]) -> Result<usize, Infallible> {
        let since = self.asked_at.get_or_insert_with(Instant::now).elapsed().as_micros();
        self.furthest = self.furthest.max(self.given.saturating_sub(since));
        let count = self.pulses.fill(pulses).await?;
        self.given += self.last;
        self.last = pulses[..count].iter().map(|pulse| u64::from(pulse.length())).sum();
        Ok(count)
    }
}

/// Says whether all went out, how far the source was ahead at most, without the pulse that it was at, and how long a picture
/// kept it waiting at most. Both are in microseconds.
async fn send(light: &mut InfraredLight<'_>, permit: &Pressed, carrier: Carrier, pulses: Pulses) {
    let mut source = Watched::new(pulses);
    let sent = Sender::new(light, permit, &Stop::new()).play(carrier, &mut source).await;
    say(format_args!("{} {} {}\n", sent.is_ok(), source.furthest, REPORT.longest.load(Relaxed)));
    REPORT.done.fetch_add(1, Relaxed);
}

macro_rules! light {
    ($bench:expr, $lane:expr, $lamp:expr) => {
        InfraredLight::new(
            $bench.timer_1.reborrow(),
            &mut $bench.infrared_out,
            Some($bench.header.a7.reborrow()),
            $lane,
            $lamp,
        )
    };
}

const USUAL: Carrier = Carrier { frequency: 38_000, duty: 330_000 };

/// From the slowest carrier to the fastest, with pulses as short as any code has.
async fn send_infrared(bench: &mut Bench, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let lamp = Cell::new(Lamp::Inside);
    {
        let which = || lamp.get();
        let mut light = light!(bench, &lane, &which);
        for (frequency, duty) in [(10_000, 500_000), (38_000, 330_000), (56_000, 330_000), (1_000_000, 500_000)] {
            send(&mut light, &pressed().await, Carrier { frequency, duty }, Pulses::new(1000, 100, 900)).await;
        }
        let permit = pressed().await;
        lamp.set(Lamp::Module);
        send(&mut light, &permit, USUAL, Pulses::new(100, 100, 900)).await;
        // The first carrier that there is not.
        send(&mut light, &pressed().await, Carrier { frequency: 9_999, ..USUAL }, Pulses::new(100, 100, 900)).await;
    }
    OK.wait().await;
    judge(!infrared::has_module(bench.header.a7.reborrow()).await);
}

/// What a person does who teaches the device a remote and tries it: with pictures that take as long as nearly none, and
/// then with the longest that there are.
async fn learn_and_send(bench: &mut Bench, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
    let mut light = light!(bench, &lane, &|| Lamp::Inside);
    for letters in [900, PAGE.len()] {
        LETTERS.store(letters as u32, Relaxed);
        REPORT.longest.store(0, Relaxed);
        {
            let mut listening = Listening::new(&mut ear, DARK);
            learn(&mut listening).await;
            // It heard the key, and still listens, so nothing can be sent yet.
            let mut source = Pulses::new(10, 100, 900);
            let sent = Sender::new(&mut light, &Pressed, &Stop::new()).play(USUAL, &mut source).await;
            if !matches!(sent, Err(Unsent::Late)) {
                say(format_args!("the light has what the ear still uses\n"));
            }
        }
        send(&mut light, &Pressed, USUAL, Pulses::new(1000, 100, 900)).await;
    }
    LETTERS.store(0, Relaxed);
    core::future::pending().await
}

/// Stands where the chip on the air would be. This trial is about the pin, and the chip stays silent, with its own end
/// of the pin let go.
struct Silent;

impl subghz::OnAir for Silent {}

impl Silent {
    fn new(bench: &mut Bench) -> Self {
        order_the_chip(bench, &[&[0x36], &[0x02, 0x2e]]);
        Self
    }
}

macro_rules! sender {
    ($bench:expr, $rings:expr) => {{
        let silent = Silent::new($bench);
        subghz::Standby::new($bench.timer_2.reborrow(), dma!($bench, $rings), $bench.subghz_data.reborrow())
            .start(silent)
    }};
}

async fn send_subghz(bench: &mut Bench, rings: &mut Rings<'static>) {
    let mut sender = sender!(bench, rings);
    for (shortest, span) in [(100, 900), (30, 20)] {
        OK.wait().await;
        judge(sender.send(&mut Pulses::new(2000, shortest, span)).await.is_ok());
    }
}

/// Notes how far ahead of the field it is when it is asked for more, which a job does for some pulses at a time.
struct Ahead<I> {
    pulses: I,
    count: usize,
    /// All pulses so far, without the last one, in microseconds.
    given: u64,
    last: u64,
    asked_at: Option<Instant>,
    furthest: u64,
    /// When it was asked last, and what it had given by then if nobody had asked for long.
    asked_last: Option<Instant>,
    waited: u64,
}

impl<I> Ahead<I> {
    const fn new(pulses: I) -> Self {
        Self { pulses, count: 0, given: 0, last: 0, asked_at: None, furthest: 0, asked_last: None, waited: 0 }
    }
}

impl<I: Iterator<Item = Pulse>> Iterator for Ahead<I> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        if self.count.is_multiple_of(32) {
            let since = self.asked_at.get_or_insert_with(Instant::now).elapsed().as_micros();
            self.furthest = self.furthest.max(self.given.saturating_sub(since));
            if self.asked_last.replace(Instant::now()).is_some_and(|last| last.elapsed() > Duration::from_millis(500)) {
                self.waited = self.given + self.last;
            }
        }
        self.count += 1;
        let pulse = self.pulses.next()?;
        self.given += self.last;
        self.last = pulse.length().into();
        Some(pulse)
    }
}

/// As `send` says it.
fn judge_ahead<I>(sent: Result<(), Late>, pulses: &Ahead<I>) {
    say(format_args!("{} {} {}\n", sent.is_ok(), pulses.furthest, REPORT.longest.load(Relaxed)));
    REPORT.done.fetch_add(1, Relaxed);
}

/// Gaps of the field, as short as the ones that both chips take, and then a card for each of the two. Nobody has to be there
/// to take them.
async fn write_a_card(bench: &mut Bench, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let mut coil = coil!(bench, &lane);
    let card = defmt::unwrap!(Card::new(Protocol::Em4100, &[0x58, 0x00, 0x85, 0x64, 0x02]));
    write_gaps(&mut coil, &pressed().await, Pulses::new(400, 56, 400)).await;
    let gaps = defmt::unwrap!(card.t5577().and_then(|image| image.write(None, None)));
    write_gaps(&mut coil, &pressed().await, gaps).await;
    let gaps = defmt::unwrap!(card.em4305()).write(None);
    write_gaps(&mut coil, &pressed().await, gaps).await;
}

async fn write_gaps(coil: &mut RfidCoil<'_>, permit: &Pressed, gaps: impl Iterator<Item = Pulse>) {
    let mut blanking = Blanking::new(coil, permit, Demodulation::Ask.field());
    Timer::after_millis(Writing::WAKE.into()).await;
    let mut gaps = Ahead::new(gaps);
    judge_ahead(blanking.write(&mut gaps).await, &gaps);
}

async fn be_a_card(bench: &mut Bench, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let mut coil = coil!(bench, &lane);
    // The last one turns the phase, with one wave of the field for each level.
    for (shortest, span) in [(256, 256), (32, 9), (8, 1)] {
        let permit = pressed().await;
        let mut loading = Loading::new(&mut coil, &permit);
        let mut pulses = Ahead::new(Pulses::new(4000, shortest, span));
        let holes = loading.load(&mut pulses).await;
        // A card never ends, so the guard does not wait for the end of this one.
        Timer::after_millis(120).await;
        judge_ahead(if holes == 0 { Ok(()) } else { Err(Late) }, &pulses);
    }
}

/// What a person does with a card: it is read, written to a blank and read again, and the device is that card for a reader.
/// Each step waits for OK, and Back ends whichever is under way.
async fn copy_a_card(bench: &mut Bench, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let mut coil = coil!(bench, &lane);
    REPORT.longest.store(0, Relaxed);
    loop {
        BACK.reset();
        select(copy(&mut coil), BACK.wait()).await;
        HAS_READER.store(false, Relaxed);
        light::wish(light::Wish { color: None, is_display_lit: true });
        say(format_args!("stopped\n"));
        say_what_is_not_at_rest();
        REPORT.done.fetch_add(1, Relaxed);
    }
}

async fn ask(next: &'static str) -> Pressed {
    NEXT.lock(|place| *place = next);
    pressed().await
}

async fn copy(coil: &mut RfidCoil<'_>) {
    ask("OK: read a card").await;
    show(Says::Working);
    let card = find(coil).await;
    show(Says::Done);
    say_card(&card, "");
    REPORT.done.fetch_add(1, Relaxed);
    loop {
        let permit = ask("OK: write a blank").await;
        show(Says::Working);
        let writing = write(coil, &permit, &card);
        let size = size_of_val(&writing);
        let chip = writing.await;
        show(if chip.is_some() { Says::Done } else { Says::Failed });
        say(format_args!("{} {size}\n", chip.unwrap_or("no blank")));
        REPORT.done.fetch_add(1, Relaxed);

        let permit = ask("OK: be the card").await;
        NEXT.lock(|next| *next = "OK: end the card");
        let being = be(coil, &permit, &card);
        let size = size_of_val(&being);
        select(being, OK.wait()).await;
        HAS_READER.store(false, Relaxed);
        show(Says::Done);
        say(format_args!("was a card {size}\n"));
        REPORT.done.fetch_add(1, Relaxed);
    }
}

/// Looks one way and the other until there is a card.
async fn find(coil: &mut RfidCoil<'_>) -> Card {
    loop {
        for demodulation in [Demodulation::Ask, Demodulation::Psk] {
            if let Some(card) = read(coil, demodulation).await {
                return card;
            }
            Timer::after_millis(Reader::PAUSE.into()).await;
        }
    }
}

async fn read(coil: &mut RfidCoil<'_>, demodulation: Demodulation) -> Option<Card> {
    let mut reading = Reading::new(coil, demodulation.field());
    believe(async |into| reading.hear(into).await, demodulation, Reader::SETTLE).await
}

/// The card that is heard, once the field was on for so many milliseconds.
async fn believe(
    mut hear: impl AsyncFnMut(&mut [Pulse]) -> port::Heard,
    demodulation: Demodulation,
    settle: u32,
) -> Option<Card> {
    let from = Instant::now() + Duration::from_millis(settle.into());
    let end = from + Duration::from_millis(Reader::PATIENCE.into());
    let mut reader = Reader::new(demodulation);
    let mut pulses = [Pulse::low(0); 32];
    // Without a card it hears noise all the time, or a silence now and then.
    while Instant::now() < end {
        let heard = hear(&mut pulses).await;
        note_all(heard, &pulses);
        let port::Heard::Pulses(count) = heard else { continue };
        if Instant::now() < from {
            continue;
        }
        let card = pulses[..count].iter().find_map(|pulse| reader.feed(*pulse));
        if card.is_some() {
            return card;
        }
    }
    None
}

/// Gives the chip that took the card. Nobody knows which one a blank has, so it tries both.
async fn write(coil: &mut RfidCoil<'_>, permit: &Pressed, card: &Card) -> Option<&'static str> {
    let mut writing = Writing::new(card)?;
    let demodulation = card.protocol().demodulation();
    let start = Instant::now();
    let mut is_written = |heard| writing.judge(heard, start.elapsed().as_millis() as u32) == Progress::Written;
    for _ in 0..3 {
        if let Some(gaps) = card.t5577().and_then(|image| image.write(None, None)) {
            if is_written(write_and_read(coil, permit, gaps, demodulation).await) {
                return Some("T5577");
            }
            Timer::after_millis(Writing::PAUSE.into()).await;
        }
        if let Some(image) = card.em4305() {
            if is_written(write_and_read(coil, permit, image.write(None), demodulation).await) {
                return Some("EM4305");
            }
            Timer::after_millis(Writing::PAUSE.into()).await;
        }
    }
    None
}

/// A blank is written at 125 kHz, whatever card it becomes. One that then turns the phase is heard in the other field, so
/// this one goes off in between.
async fn write_and_read(
    coil: &mut RfidCoil<'_>,
    permit: &Pressed,
    mut gaps: impl Iterator<Item = Pulse>,
    demodulation: Demodulation,
) -> Option<Card> {
    {
        let mut blanking = Blanking::new(coil, permit, Demodulation::Ask.field());
        Timer::after_millis(Writing::WAKE.into()).await;
        if blanking.write(&mut gaps).await.is_err() {
            say(format_args!("the gaps came too late\n"));
        }
        if demodulation == Demodulation::Ask {
            return believe(async |into| blanking.hear(into).await, demodulation, 0).await;
        }
    }
    read(coil, demodulation).await
}

/// Is the card for whatever reader comes, and says when one does and when it goes.
async fn be(coil: &mut RfidCoil<'_>, permit: &Pressed, card: &Card) {
    let mut loading = Loading::new(coil, permit);
    let mut pulses = Ahead::new(card.encoder());
    let mut is_there = false;
    show(Says::Waiting);
    loop {
        match loading.load_until_reader(&mut pulses, is_there).await {
            Some(now) => {
                is_there = now;
                HAS_READER.store(is_there, Relaxed);
                show(if is_there { Says::Sending } else { Says::Waiting });
                match is_there {
                    true => say(format_args!("a reader came\n")),
                    false => say(format_args!("a reader went, and {} us had waited for it\n", pulses.waited)),
                }
            }
            None => return,
        }
    }
}

async fn be_a_key_that_talks(bench: &mut Bench, rings: &mut Rings<'static>) {
    OK.wait().await;
    let sent = ibutton::talk(
        bench.timer_1.reborrow(),
        dma!(bench, rings),
        bench.ibutton.reborrow(),
        bench.nfc_or_rfid.reborrow(),
        &mut Pulses::new(2000, 38, 200),
    )
    .await;
    judge(sent.is_ok());
}

/// Every one that sends, and a source that comes too late.
async fn stop_halfway(bench: &mut Bench, rings: &mut Rings<'static>, large: &mut Rings<'static>) {
    const MANY: Pulses = Pulses::new(100_000, 100, 900);
    for part in 0..7 {
        OK.wait().await;
        // It is dropped at another moment each time, in a pulse or between two.
        let stop = Timer::after_micros(20_000 + 370 * part);
        let was_dropped = match part {
            0 => {
                let lane = Lane::new(dma!(bench, rings));
                let mut light = light!(bench, &lane, &|| Lamp::Inside);
                is_dropped(Sender::new(&mut light, &Pressed, &Stop::new()).play(USUAL, &mut { MANY }), stop).await
            }
            1 => {
                let mut sender = sender!(bench, rings);
                is_dropped(sender.send(&mut { MANY }), stop).await
            }
            2 => {
                let lane = Lane::new(dma!(bench, large));
                let mut coil = coil!(bench, &lane);
                let mut blanking = Blanking::new(&mut coil, &Pressed, Demodulation::Ask.field());
                is_dropped(async move { blanking.write(&mut { MANY }).await }, stop).await
            }
            3 => {
                let lane = Lane::new(dma!(bench, large));
                let mut coil = coil!(bench, &lane);
                let mut loading = Loading::new(&mut coil, &Pressed);
                is_dropped(async move { loading.load(&mut { MANY }).await }, stop).await
            }
            4 => {
                let (timer, contact) = (bench.timer_1.reborrow(), bench.ibutton.reborrow());
                let pull = bench.nfc_or_rfid.reborrow();
                is_dropped(ibutton::talk(timer, dma!(bench, rings), contact, pull, &mut { MANY }), stop).await
            }
            5 => {
                let mut key = Number::new(0);
                is_dropped(ibutton::be_key(wire(bench), &mut key), stop).await
            }
            _ => {
                let mut sender = sender!(bench, rings);
                matches!(
                    sender.send(&mut Slow { pulses: Pulses::new(2000, 100, 900), was_away: false }).await,
                    Err(signals::Stopped::Late)
                )
            }
        };
        say_what_is_not_at_rest();
        judge(was_dropped);
    }
}

async fn is_dropped(work: impl Future, stop: Timer) -> bool {
    matches!(select(work, stop).await, Either::Second(()))
}

fn note(heard: Heard) {
    let value = match heard {
        Heard::Pulse(pulse) if pulse.level() == Level::High => pulse.length() as i32,
        Heard::Pulse(pulse) => -(pulse.length() as i32),
        Heard::Silence => SILENCE,
        Heard::Lost => LOST,
    };
    let at = REPORT.heard_length.load(Relaxed);
    REPORT.heard[at as usize % HEARD].store(value, Relaxed);
    REPORT.heard_length.store(at + 1, Relaxed);
}

fn judge(is_right: bool) {
    say(format_args!("{is_right}\n"));
    over();
}

/// One more part of a trial is over.
fn over() {
    REPORT.done.fetch_add(1, Relaxed);
}

/// Pins, timers and channels, which all have to be as if nobody had used them.
fn say_what_is_not_at_rest() {
    let (dma, rcc) = (pac::DMA2, pac::RCC);
    let say_if = |is_wrong: bool, what: &str| {
        if is_wrong {
            say(format_args!("{what} is not at rest\n"));
        }
    };
    say_if((0..7).any(|channel| dma.ch(channel).cr().read().en()), "DMA");
    say_if(rcc.apb2enr().read().tim1en() || rcc.apb1enr1().read().tim2en(), "a timer");
    say_if(pac::COMP1.csr().read().en(), "the comparator");
    let is_held = |port: pac::gpio::Gpio, pin: usize, is_high: bool| {
        port.moder().read().moder(pin) == pac::gpio::vals::Moder::Output
            && (port.odr().read().odr(pin) == pac::gpio::vals::Odr::High) == is_high
    };
    say_if(!is_held(pac::GPIOB, 9, false), "the infrared light");
    say_if(!is_held(pac::GPIOB, 13, false), "the field");
    say_if(!is_held(pac::GPIOA, 2, true), "the pull of the antenna");
    let is_let_go = |port: pac::gpio::Gpio, pin: usize| {
        port.moder().read().moder(pin) == pac::gpio::vals::Moder::Analog
            || port.moder().read().moder(pin) == pac::gpio::vals::Moder::Input
    };
    say_if(!is_let_go(pac::GPIOB, 14), "the contact");
    say_if(!is_let_go(pac::GPIOA, 7), "A7");
    say_if(!is_let_go(pac::GPIOA, 1), "the data pin");
    say_if(pac::EXTI.cpu(0).imr(0).read().line(14), "the line of the contact");
}

fn say(text: fmt::Arguments<'_>) {
    struct Said;
    impl Write for Said {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            say_bytes(text.as_bytes());
            Ok(())
        }
    }
    let _ = Said.write_fmt(text);
}

fn say_bytes(text: &[u8]) {
    let at = REPORT.said_length.load(Relaxed);
    for (place, byte) in text.iter().enumerate() {
        REPORT.said[(at as usize + place) % SAID].store(*byte, Relaxed);
    }
    REPORT.said_length.store(at + text.len() as u32, Relaxed);
}
