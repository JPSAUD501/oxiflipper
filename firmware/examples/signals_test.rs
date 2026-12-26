// SPDX-License-Identifier: GPL-3.0-only

//! Puts the drivers of `signals` on trial, one after the other, while the display draws, the bus of the card is at work
//! and somebody presses keys. scripts/signals-test/run.py runs it in the emulator, plays the other side, and says how
//! far each signal was off.
//!
//! Right goes to the next trial. The ones that send do it when OK is pressed, and never by themselves.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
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
use oxiflipper_design::{Frame, Key};
use oxiflipper_edges::{Heard, Hold, Slot};
use oxiflipper_files::Writer;
use oxiflipper_infrared::Decoder;
use oxiflipper_parts::{identity::Panel, keys::Contacts};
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
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
mod log;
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
use header::owner::{Ask, Parts};
use interrupts::Interrupts;
use keys::Keys;
use shared::{DisplayAndCard, Shared};
use signals::{Dma, Ear, ibutton, infrared, rfid, subghz};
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
        // SAFETY: the arena has 136 KB at an address that suits any number, nothing else is in it, and whatever it starts
        // with is a value of these.
        unsafe { &_arena_start }
    }
}

impl Report {
    fn start(&self) {
        let counts = [&self.trial, &self.done, &self.millis, &self.pictures, &self.blocks, &self.keys];
        counts.into_iter().chain([&self.heard_length, &self.said_length]).for_each(|count| count.store(0, Relaxed));
        self.mark.iter().zip(b"oxi signal test1").for_each(|(place, letter)| place.store(*letter, Relaxed));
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

/// A picture every 20 ms, and with each as long without a turn for anybody as the display takes on the chip for one, and
/// 1 ms to draw it. Its bus takes no time in the emulator.
#[embassy_executor::task]
async fn draw(wires: display::Wires, panel: Panel, bus: &'static Turns<DisplayAndCard>) {
    const A_PICTURE: u32 = 64 * 3000;
    let mut display = defmt::unwrap!(display::Display::start(wires, bus, panel).await);
    loop {
        defmt::unwrap!(display.show(bus.take().await, &Frame::new()));
        asm::delay(A_PICTURE);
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

#[embassy_executor::task]
async fn try_all(bench: &'static Turns<Bench>) {
    let mut turn = bench.take().await;
    let bench = &mut *turn;
    for trial in 1..=u32::MAX {
        REPORT.trial.store(trial, Relaxed);
        let work = async {
            match trial {
                1 => hear_infrared(bench).await,
                2 => hear_too_late(bench).await,
                3 => hear_subghz(bench).await,
                4 => hear_a_card(bench, rfid::Frequency::Whole).await,
                5 => hear_a_card(bench, rfid::Frequency::Half).await,
                6 => hear_a_key(bench).await,
                7 => ask_a_key(bench).await,
                8 => be_a_key(bench).await,
                9 => find_a_reader(bench).await,
                10 => send_infrared(bench).await,
                11 => send_subghz(bench).await,
                12 => write_a_card(bench).await,
                13 => be_a_card(bench).await,
                14 => be_a_key_that_talks(bench).await,
                15 => stop_halfway(bench).await,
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
    ($bench:expr) => {
        Dma { first: $bench.dma2_channel_1.reborrow(), second: $bench.dma2_channel_2.reborrow() }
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
    ($bench:expr) => {
        Ear {
            timer: $bench.timer_2.reborrow(),
            dma: dma!($bench),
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

async fn hear_infrared(bench: &mut Bench) {
    let mut recorder = infrared::hear(bench.timer_2.reborrow(), dma!(bench), bench.infrared_in.reborrow());
    let mut decoder = Decoder::default();
    loop {
        let Some(heard) = unless_ok(recorder.hear()).await else {
            decoder = Decoder::default();
            continue;
        };
        let found = match heard {
            Heard::Pulse(pulse) => decoder.feed(pulse),
            Heard::Silence => decoder.silence(),
            Heard::Lost => None,
        };
        if let Some(found) = found {
            let message = found.message;
            let (name, repeat) = (message.protocol().name(), if found.is_repeat { " repeat" } else { "" });
            say(format_args!("{name} 0x{:X} 0x{:X}{repeat}\n", message.address(), message.command()));
        }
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

/// Is away for so long that the ring is full many times over.
async fn hear_too_late(bench: &mut Bench) {
    let mut recorder = infrared::hear(bench.timer_2.reborrow(), dma!(bench), bench.infrared_in.reborrow());
    let mut count = 0;
    loop {
        note(recorder.hear().await);
        count += 1;
        if count == 10 {
            Timer::after_secs(3).await;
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

async fn hear_subghz(bench: &mut Bench) {
    // The chip gives its data to the pin as it comes, on 433.92 MHz, and listens. None of it sends.
    order_the_chip(bench, &[&[0x02, 0x0d], &[0x4d, 0x10, 0xb0, 0x71], &[0x34]]);
    let mut air = subghz::Air::new(bench.timer_2.reborrow(), dma!(bench), bench.subghz_data.reborrow());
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

/// A field that the person asked for with the key that began this.
async fn hear_a_card(bench: &mut Bench, frequency: rfid::Frequency) {
    OK.wait().await;
    let _field = field!(bench, frequency);
    let mut listener = ear!(bench).listen().await;
    loop {
        note(listener.hear().await);
    }
}

async fn hear_a_key(bench: &mut Bench) {
    let mut talker = ibutton::Talker::new(ear!(bench), bench.ibutton.reborrow(), bench.nfc_or_rfid.reborrow()).await;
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

/// From the slowest carrier to the fastest, with pulses as short as any code has.
async fn send_infrared(bench: &mut Bench) {
    for (frequency, duty) in [(10_000, 500_000), (38_000, 330_000), (56_000, 330_000), (1_000_000, 500_000)] {
        OK.wait().await;
        let light = infrared::Light::Inside(&mut bench.infrared_out);
        let carrier = Carrier { frequency, duty };
        let sent =
            infrared::send(bench.timer_1.reborrow(), dma!(bench), light, carrier, &mut Pulses::new(1000, 100, 900))
                .await;
        judge(sent.is_ok());
    }
    OK.wait().await;
    let ask = Ask::new("infrared", Parts::pin(oxiflipper_header::Pin::A7));
    let loan = defmt::unwrap!(defmt::unwrap!(ask.lend().ok()).await.ok());
    let mut a7 = defmt::unwrap!(loan.lend::<PA7>());
    let has_module = infrared::has_module(a7.pin()).await;
    let light = infrared::Light::Module(a7.pin());
    let carrier = Carrier { frequency: 38_000, duty: 330_000 };
    let sent =
        infrared::send(bench.timer_1.reborrow(), dma!(bench), light, carrier, &mut Pulses::new(100, 100, 900)).await;
    judge(sent.is_ok() && !has_module);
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
    ($bench:expr) => {{
        let silent = Silent::new($bench);
        subghz::Standby::new($bench.timer_2.reborrow(), dma!($bench), $bench.subghz_data.reborrow()).start(silent)
    }};
}

async fn send_subghz(bench: &mut Bench) {
    let mut sender = sender!(bench);
    for (shortest, span) in [(100, 900), (30, 20)] {
        OK.wait().await;
        judge(sender.send(&mut Pulses::new(2000, shortest, span)).await.is_ok());
    }
}

/// Gaps of the field, as short as the ones that a T5577 and an EM4305 take.
async fn write_a_card(bench: &mut Bench) {
    OK.wait().await;
    let mut field = field!(bench, rfid::Frequency::Whole);
    Timer::after_millis(5).await;
    judge(field.write(dma!(bench), &mut Pulses::new(400, 56, 400)).await.is_ok());
}

async fn be_a_card(bench: &mut Bench) {
    // The last one turns the phase, with one wave of the field for each level.
    for (shortest, span) in [(256, 256), (32, 9), (8, 1)] {
        OK.wait().await;
        let sent = rfid::be_card(coil!(bench), dma!(bench), &mut Pulses::new(4000, shortest, span)).await;
        judge(sent.is_ok());
    }
}

async fn be_a_key_that_talks(bench: &mut Bench) {
    OK.wait().await;
    let sent = ibutton::talk(
        bench.timer_1.reborrow(),
        dma!(bench),
        bench.ibutton.reborrow(),
        bench.nfc_or_rfid.reborrow(),
        &mut Pulses::new(2000, 38, 200),
    )
    .await;
    judge(sent.is_ok());
}

/// Every one that sends, and a source that comes too late.
async fn stop_halfway(bench: &mut Bench) {
    const MANY: Pulses = Pulses::new(100_000, 100, 900);
    let carrier = Carrier { frequency: 38_000, duty: 330_000 };
    for part in 0..7 {
        OK.wait().await;
        // It is dropped at another moment each time, in a pulse or between two.
        let stop = Timer::after_micros(20_000 + 370 * part);
        let was_dropped = match part {
            0 => {
                let light = infrared::Light::Inside(&mut bench.infrared_out);
                is_dropped(infrared::send(bench.timer_1.reborrow(), dma!(bench), light, carrier, &mut { MANY }), stop)
                    .await
            }
            1 => {
                let mut sender = sender!(bench);
                is_dropped(sender.send(&mut { MANY }), stop).await
            }
            2 => {
                let mut field = field!(bench, rfid::Frequency::Whole);
                is_dropped(field.write(dma!(bench), &mut { MANY }), stop).await
            }
            3 => is_dropped(rfid::be_card(coil!(bench), dma!(bench), &mut { MANY }), stop).await,
            4 => {
                let (timer, contact) = (bench.timer_1.reborrow(), bench.ibutton.reborrow());
                let pull = bench.nfc_or_rfid.reborrow();
                is_dropped(ibutton::talk(timer, dma!(bench), contact, pull, &mut { MANY }), stop).await
            }
            5 => {
                let mut key = Number::new(0);
                is_dropped(ibutton::be_key(wire(bench), &mut key), stop).await
            }
            _ => {
                let mut sender = sender!(bench);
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
