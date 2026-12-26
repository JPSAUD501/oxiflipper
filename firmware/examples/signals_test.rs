// SPDX-License-Identifier: GPL-3.0-only

//! Puts the drivers of `signals` on trial, one after the other, while the display draws, the bus of the card is at work
//! and somebody presses keys. scripts/signals-test/run.py runs it in the emulator, plays the other side, and says how
//! far each signal was off.
//!
//! Right goes to the next trial. The ones that send do it when OK is pressed, and never by themselves.
//!
//! It is also the first test on a device: it begins with the infrared receiver, which sends nothing, and shows what came of
//! a remote. What that has to be is in docs/architecture/signals.md.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    cell::Cell,
    convert::Infallible,
    fmt::{self, Write},
    ops::Deref,
    sync::atomic::{AtomicI32, AtomicU8, AtomicU32, Ordering::Relaxed},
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
    peripherals::PA7,
    spi::{Config, Spi},
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Instant, Timer};
use oxiflipper_design::{
    Action, Canvas, Content, Details, Fact, Frame, Key, Line, Moment, Page, Scroll, Touch, Turn, View,
};
use oxiflipper_edges::{Heard, Hold, Slot};
use oxiflipper_files::Writer;
use oxiflipper_infrared::{Decoder, Found};
use oxiflipper_parts::{identity::Panel, keys::Contacts};
use oxiflipper_ports::{self as port, Listening, Permit, Sender, Stop, Unsent};
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse, Source};
use oxiflipper_subghz::{Receiver, SILENCE as BETWEEN_CODES, Selection};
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

use bench::Bench;
use board::Board;
use header::{
    Lent,
    owner::{Ask, Parts},
};
use interrupts::Interrupts;
use keys::Keys;
use ports::{
    ear::InfraredEar,
    emitter::{InfraredLight, Lamp},
};
use shared::{DisplayAndCard, Shared};
use signals::{Dma, Ear, Lane, Rings, ibutton, infrared, rfid, subghz};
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

/// It is as big as the memory that is always there, so it lies in the arena, which no module uses here.
struct InTheArena;

static REPORT: InTheArena = InTheArena;

impl Deref for InTheArena {
    type Target = Report;

    fn deref(&self) -> &Report {
        unsafe extern "C" {
            static _arena_start: Report;
        }
        // SAFETY: the arena has 140 KB at an address that suits any number, nothing else is in it, and whatever it starts
        // with is a value of these.
        unsafe { &_arena_start }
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

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    REPORT.start();
    let board = Board::take();
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    let panel = board.identity.panel;
    tasks.spawn(defmt::unwrap!(draw(board.display, panel, &shared.display_and_card)));
    tasks.spawn(defmt::unwrap!(carry(&shared.display_and_card)));
    tasks.spawn(defmt::unwrap!(press(board.keys)));
    tasks.spawn(defmt::unwrap!(try_all(&shared.bench)));
    loop {
        asm::wfi();
    }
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
    let line = |text: fmt::Arguments<'_>| Line::from_format(text);
    let came = line(format_args!("{}", REPORT.heard_length.load(Relaxed)));
    let timer = line(format_args!("{:04X}", pac::TIM2.sr().read().0));
    let [rose, fell] = [0, 1].map(|channel| pac::DMA2.ch(channel).ndtr().read().ndt());
    let dma = line(format_args!("{rose} {fell}"));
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
        Fact::new("Timer", timer.as_str()),
        Fact::new("DMA", dma.as_str()),
        Fact::new("Last", last),
    ];
    let content = Content::Details(Details { facts: &facts, scroll: &scroll });
    View::new("Infrared", content).draw(&mut Canvas::new(frame, Turn::ALL[0], Moment::default()));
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
            0 if REPORT.trial.load(Relaxed) == 1 => draw_what_came(&mut frame),
            0 => {}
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
async fn try_all(bench: &'static Turns<Bench>) {
    let mut turn = bench.take().await;
    let bench = &mut *turn;
    let ask = Ask::new("infrared", Parts::pin(oxiflipper_header::Pin::A7));
    let loan = defmt::unwrap!(defmt::unwrap!(ask.lend().ok()).await.ok());
    let mut a7 = defmt::unwrap!(loan.lend::<PA7>());
    let rings = &mut rings!(512);
    // Hearing a card that turns the phase of its field fills them the fastest.
    let large = &mut rings!(1024);
    for trial in 1..=u32::MAX {
        REPORT.trial.store(trial, Relaxed);
        let work = async {
            match trial {
                1 => hear_infrared(bench, rings).await,
                2 => hear_too_late(bench, rings).await,
                3 => hear_subghz(bench, rings).await,
                4 => hear_a_card(bench, large, rfid::Frequency::Whole).await,
                5 => hear_a_card(bench, large, rfid::Frequency::Half).await,
                6 => hear_a_key(bench, rings).await,
                7 => ask_a_key(bench).await,
                8 => be_a_key(bench).await,
                9 => find_a_reader(bench).await,
                10 => send_infrared(bench, &mut a7, rings).await,
                11 => send_subghz(bench, rings).await,
                12 => write_a_card(bench, rings).await,
                13 => be_a_card(bench, rings).await,
                14 => be_a_key_that_talks(bench, rings).await,
                15 => stop_halfway(bench, &mut a7, rings).await,
                16 => learn_and_send(bench, &mut a7, rings).await,
                _ => core::future::pending().await,
            }
        };
        // Whatever it is at, the next key ends it.
        select(join(work, core::future::pending::<()>()), RIGHT.wait()).await;
        say_what_is_not_at_rest();
    }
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

macro_rules! field {
    ($bench:expr, $frequency:expr) => {
        defmt::unwrap!(rfid::Field::new(
            rfid::Antenna {
                timer: $bench.timer_1.reborrow(),
                out: &mut $bench.rfid_out,
                pull: $bench.nfc_or_rfid.reborrow(),
                contact: $bench.ibutton.reborrow(),
            },
            $frequency,
        ))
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
    ($bench:expr) => {
        rfid::Coil {
            timer: $bench.timer_2.reborrow(),
            clock: $bench.rfid_carrier.reborrow(),
            pull: $bench.nfc_or_rfid.reborrow(),
            contact: $bench.ibutton.reborrow(),
        }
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
    let pin = bench.subghz_data.reborrow();
    let mut air =
        subghz::Air::new(bench.timer_2.reborrow(), dma!(bench, rings), subghz::Pin::Inside(pin), BETWEEN_CODES);
    let mut receiver = Receiver::new(Selection::ALL);
    let mut pulses = [Pulse::low(0); 1];
    loop {
        let Either::First(heard) = select(air.hear(&mut pulses), OK.wait()).await else {
            receiver = Receiver::new(Selection::ALL);
            REPORT.done.fetch_add(1, Relaxed);
            continue;
        };
        note_all(heard, &pulses);
        let found = match heard {
            port::Heard::Pulses(_) => receiver.feed(pulses[0]),
            port::Heard::Silence => receiver.silence(),
            port::Heard::Lost => None,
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

/// A field that the person asked for with the key that began this.
async fn hear_a_card(bench: &mut Bench, rings: &mut Rings<'static>, frequency: rfid::Frequency) {
    OK.wait().await;
    let _field = field!(bench, frequency);
    let mut listener = ear!(bench, rings).listen().await;
    loop {
        note(listener.hear().await);
    }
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

async fn find_a_reader(bench: &mut Bench) {
    loop {
        OK.wait().await;
        say(format_args!("{:?}\n", rfid::reader(coil!(bench)).await));
        REPORT.done.fetch_add(1, Relaxed);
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
    ($bench:expr, $a7:expr, $lane:expr, $lamp:expr) => {
        InfraredLight::new($bench.timer_1.reborrow(), &mut $bench.infrared_out, Some($a7.pin()), $lane, $lamp)
    };
}

const USUAL: Carrier = Carrier { frequency: 38_000, duty: 330_000 };

/// From the slowest carrier to the fastest, with pulses as short as any code has.
async fn send_infrared(bench: &mut Bench, a7: &mut Lent<'_, PA7>, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let lamp = Cell::new(Lamp::Inside);
    {
        let which = || lamp.get();
        let mut light = light!(bench, a7, &lane, &which);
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
    judge(!infrared::has_module(a7.pin()).await);
}

/// What a person does who teaches the device a remote and tries it: with pictures that take as long as nearly none, and
/// then with the longest that there are.
async fn learn_and_send(bench: &mut Bench, a7: &mut Lent<'_, PA7>, rings: &mut Rings<'static>) {
    let lane = Lane::new(dma!(bench, rings));
    let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
    let mut light = light!(bench, a7, &lane, &|| Lamp::Inside);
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

/// The chip stays silent, with its own end of the pin let go: this trial is about ours.
macro_rules! sender {
    ($bench:expr, $rings:expr) => {{
        order_the_chip($bench, &[&[0x36], &[0x02, 0x2e]]);
        let quiet = subghz::Quiet::new(subghz::Pin::Inside($bench.subghz_data.reborrow()));
        subghz::Sender::new(quiet, $bench.timer_2.reborrow(), dma!($bench, $rings))
    }};
}

async fn send_subghz(bench: &mut Bench, rings: &mut Rings<'static>) {
    for (shortest, span) in [(100, 900), (30, 20)] {
        OK.wait().await;
        let mut sender = sender!(bench, rings);
        judge(sender.play(&mut Pulses::new(2000, shortest, span)).await.is_ok());
    }
}

/// Gaps of the field, as short as the ones that a T5577 and an EM4305 take.
async fn write_a_card(bench: &mut Bench, rings: &mut Rings<'static>) {
    OK.wait().await;
    let mut field = field!(bench, rfid::Frequency::Whole);
    Timer::after_millis(5).await;
    judge(field.write(dma!(bench, rings), &mut Pulses::new(400, 56, 400)).await.is_ok());
}

async fn be_a_card(bench: &mut Bench, rings: &mut Rings<'static>) {
    // The last one turns the phase, with one wave of the field for each level.
    for (shortest, span) in [(256, 256), (32, 9), (8, 1)] {
        OK.wait().await;
        let sent = rfid::be_card(coil!(bench), dma!(bench, rings), &mut Pulses::new(4000, shortest, span)).await;
        judge(sent.is_ok());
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
async fn stop_halfway(bench: &mut Bench, a7: &mut Lent<'_, PA7>, rings: &mut Rings<'static>) {
    const MANY: Pulses = Pulses::new(100_000, 100, 900);
    for part in 0..7 {
        OK.wait().await;
        // It is dropped at another moment each time, in a pulse or between two.
        let stop = Timer::after_micros(20_000 + 370 * part);
        let was_dropped = match part {
            0 => {
                let lane = Lane::new(dma!(bench, rings));
                let mut light = light!(bench, a7, &lane, &|| Lamp::Inside);
                is_dropped(Sender::new(&mut light, &Pressed, &Stop::new()).play(USUAL, &mut { MANY }), stop).await
            }
            1 => {
                let mut sender = sender!(bench, rings);
                is_dropped(sender.play(&mut { MANY }), stop).await
            }
            2 => {
                let mut field = field!(bench, rfid::Frequency::Whole);
                is_dropped(field.write(dma!(bench, rings), &mut { MANY }), stop).await
            }
            3 => is_dropped(rfid::be_card(coil!(bench), dma!(bench, rings), &mut { MANY }), stop).await,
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
                    sender.play(&mut Slow { pulses: Pulses::new(2000, 100, 900), was_away: false }).await,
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
