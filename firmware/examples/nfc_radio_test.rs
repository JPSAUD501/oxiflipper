// SPDX-License-Identifier: GPL-3.0-only

//! Puts the ST25R3916 of the emulator behind our driver of the chip: a short walk through all that its model can do, for
//! who writes a driver or a screen on top. scripts/radios-test/nfc.py runs it, is the cards and the readers around it,
//! and says what is not right. It is only a program for the emulator. The driver of the firmware has the wiring below in
//! a place of its own, and plays the edges by a timer and DMA where this waits for each of them.
//!
//! Its field comes on when OK is pressed, and never by itself.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use cortex_m::{asm, peripheral::DWT};
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    gpio::Output,
    interrupt,
    interrupt::InterruptExt,
    mode::Blocking,
    pac::{self, exti::regs::Lines, gpio::vals},
    spi::{self, Spi, mode::Master},
    time::Hertz,
};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    channel::Channel,
    signal::Signal,
};
use embassy_time::Timer;
use embedded_hal::spi::{ErrorType, Operation, SpiBus, SpiDevice};
use oxiflipper_design::Key;
use oxiflipper_nfc::{Card, Checksum, Cycles, Frame, Heard, Listen, Reader, Receive, Reply, Send, Step, Technology, a};
use oxiflipper_parts::keys::Contacts;
use oxiflipper_st25r3916::{Fault, Guise, Line, Load, Moment, Radio, Wires};
use panic_probe as _;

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
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/random.rs"]
mod random;
#[path = "trial/report.rs"]
mod report;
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
use keys::Keys;
use report::Findings;
use shared::Shared;
use turns::Turns;

/// What both sides say, and scripts/radios-test/nfc.py has the same. Of the two cards of type A, the reader goes on with
/// the one that has a one where they differ.
const NUMBER: [u8; 4] = [0x08, 0x12, 0x3C, 0x56];
const WHO_B: &[u8] = &[0x05, 0x00, 0x00];
const HERE_B: &[u8] = &[0x50, 1, 2, 3, 4, 0, 0, 0, 0, 0, 0x71, 0x85];
const WHO_F: &[u8] = &[0x06, 0x00, 0xFF, 0xFF, 0x00, 0x00];
const NUMBER_F: [u8; 8] = [0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF];
#[rustfmt::skip]
const HERE_F: &[u8] = &[
    0x12, 0x01,
    0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
];
const WHO_V: &[u8] = &[0x26, 0x01, 0x00];
const HERE_V: &[u8] = &[0x00, 0x00, 0x78, 0x56, 0x34, 0x12, 0x01, 0x04, 0xE0];
/// More than the FIFO of the chip has room for, both ways.
const LONG: [u8; 150] = {
    let mut bytes = [0; 150];
    let mut at = 0;
    while at < bytes.len() {
        bytes[at] = at as u8;
        at += 1;
    }
    bytes
};
const QUESTION: &[u8] = b"\x30from the reader";
const ANSWER: &[u8] = b"and back to it";
const LETTER: &[u8] = b"\x05\xfetell";
const REPLY: &[u8] = b"\x07\xffheard";

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let board = Board::take();
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(walk(&shared.bench, board.keys)));
    loop {
        asm::wfi();
    }
}

/// The chip on the bus.
struct Chip<'b> {
    bus: Spi<'b, Blocking, Master>,
    select: &'b mut Output<'static>,
}

impl ErrorType for Chip<'_> {
    type Error = spi::Error;
}

impl SpiDevice for Chip<'_> {
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), spi::Error> {
        self.select.set_low();
        let done = operations.iter_mut().try_for_each(|operation| match operation {
            Operation::Read(room) => SpiBus::read(&mut self.bus, room),
            Operation::Write(bytes) => SpiBus::write(&mut self.bus, bytes),
            Operation::Transfer(room, bytes) => SpiBus::transfer(&mut self.bus, room, bytes),
            Operation::TransferInPlace(bytes) => SpiBus::transfer_in_place(&mut self.bus, bytes),
            Operation::DelayNs(_) => Ok(()),
        });
        self.select.set_high();
        done
    }
}

/// Which line of EXTI the pin of the interrupt has, and which of its port.
const LINE: usize = 2;
/// The data line to the chip, on port B.
const DATA: usize = 5;

/// Cycles of the field for beats of the processor, 13.56 MHz and 64 MHz.
const CYCLES: u64 = 339;
const BEATS: u64 = 1600;

/// All beats until the last look, and what the counter said then. It goes round every 67 seconds, and somebody looks more
/// often than that.
static CLOCK: CriticalSectionMutex<(u64, u32)> = CriticalSectionMutex::new((0, 0));
static ROSE: CriticalSectionMutex<Moment> = CriticalSectionMutex::new(Moment(0));
static BELL: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static PAUSES: Channel<CriticalSectionRawMutex, Moment, 64> = Channel::new();

fn now() -> Moment {
    CLOCK.lock(|clock| {
        let (all, before) = *clock;
        let counter = DWT::cycle_count();
        let all = all + u64::from(counter.wrapping_sub(before));
        *clock = (all, counter);
        Moment((all * CYCLES / BEATS) as u32)
    })
}

async fn until(moment: Moment) {
    loop {
        let now = now();
        if now.has_reached(moment) {
            return;
        }
        Timer::after_micros((u64::from(moment.since(now).0) * 100).div_ceil(1356)).await;
    }
}

/// Runs in the interrupt of the line.
fn rose() {
    pac::EXTI.pr(0).write_value(Lines(1 << LINE));
    let at = now();
    ROSE.lock(|rose| *rose = at);
    BELL.signal(());
    // Without a place, a question is lost, and the reader asks again.
    let _ = PAUSES.try_send(at);
}

struct Told;

impl Told {
    /// The pin of the interrupt, on port A.
    fn is_high() -> bool {
        pac::GPIOA.idr().read().idr(LINE) == vals::Idr::High
    }
}

impl Line for Told {
    fn now(&self) -> Moment {
        now()
    }

    async fn rise(&mut self, end: Option<Moment>) -> Option<Moment> {
        loop {
            BELL.reset();
            if Self::is_high() {
                return Some(ROSE.lock(|rose| *rose));
            }
            match end {
                None => BELL.wait().await,
                Some(end) => {
                    if let Either::Second(()) = select(BELL.wait(), until(end)).await {
                        return None;
                    }
                }
            }
        }
    }

    async fn wait(&mut self, moment: Moment) {
        until(moment).await;
    }
}

struct Plain;

impl Plain {
    fn set(is_high: bool) {
        pac::GPIOB.bsrr().write(|w| if is_high { w.set_bs(DATA, true) } else { w.set_br(DATA, true) });
    }

    fn give(mode: vals::Moder) {
        cortex_m::interrupt::free(|_| pac::GPIOB.moder().modify(|w| w.set_moder(DATA, mode)));
    }
}

impl Wires for Plain {
    const LEAD: Cycles = Cycles::micros(20);

    fn open(&mut self) {
        Self::set(false);
        Self::give(vals::Moder::Output);
        PAUSES.clear();
    }

    fn close(&mut self) {
        Self::give(vals::Moder::Alternate);
    }

    async fn pause(&mut self, end: Moment) -> Option<Moment> {
        match select(PAUSES.receive(), until(end)).await {
            Either::First(at) => Some(at),
            Either::Second(()) => None,
        }
    }

    async fn play(&mut self, at: Moment, load: Load<'_>) {
        let start = DWT::cycle_count();
        let lead = u64::from(at.since(now()).0);
        for (count, edge) in load.edges().enumerate() {
            let beats = ((lead + u64::from(edge.0)) * BEATS / CYCLES) as u32;
            while DWT::cycle_count().wrapping_sub(start) < beats {}
            Self::set(count % 2 == 0);
        }
        Self::set(false);
    }
}

/// Asks one thing, and keeps what comes.
struct Once {
    technology: Technology,
    question: Frame,
    stage: Stage,
    answer: Option<Frame>,
}

enum Stage {
    Off,
    Ask,
    Over,
}

impl Once {
    fn new(technology: Technology, question: &[u8], checksum: Checksum) -> Self {
        Self { technology, question: checked(question, checksum), stage: Stage::Off, answer: None }
    }
}

impl Reader for Once {
    fn next(&mut self) -> Step<'_> {
        match self.stage {
            Stage::Off => {
                self.stage = Stage::Ask;
                Step::Reset(Cycles::millis(5))
            }
            Stage::Ask => Step::Send(Send {
                technology: self.technology,
                frame: &self.question,
                gap: Cycles::millis(5),
                listen: Listen { within: Cycles::millis(5), receive: Receive::Checked },
            }),
            Stage::Over => Step::Over,
        }
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.stage = Stage::Over;
        if let Heard::Frame(frame) = heard {
            self.answer = Some(frame.clone());
        }
    }
}

/// Knows one question, and rings when its reader is gone.
struct Parrot<'a> {
    checksum: Checksum,
    question: &'a [u8],
    answer: Frame,
    after: Cycles,
    choices: u32,
    gone: &'a Signal<CriticalSectionRawMutex, ()>,
}

impl Card for Parrot<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        match frame.checked(self.checksum) {
            Some(question) if question == self.question => {
                Reply::Send { frame: &self.answer, after: self.after, is_last: false }
            }
            Some([0x50, 0x00]) if self.checksum == Checksum::A => Reply::Sleep,
            _ => Reply::Silence,
        }
    }

    fn chosen(&mut self) {
        self.choices += 1;
    }

    fn field_lost(&mut self) {
        self.gone.signal(());
    }
}

fn checked(bytes: &[u8], checksum: Checksum) -> Frame {
    let mut frame = Frame::new();
    frame.extend(bytes);
    frame.push_checksum(checksum);
    frame
}

#[embassy_executor::task]
async fn walk(bench: &'static Turns<Bench>, wires: keys::Wires) {
    let mut findings = Findings;
    let mut keys = Keys::new(wires);
    let done = try_all(&mut *bench.take().await, &mut findings, &mut keys).await;
    findings.is("the chip had no trouble", done.is_ok());
    findings.end();
}

async fn try_all(bench: &mut Bench, findings: &mut Findings, keys: &mut Keys) -> Result<(), Fault> {
    let mut config = spi::Config::default();
    config.mode = spi::MODE_1;
    config.frequency = Hertz::mhz(8);
    let bus = Spi::new_blocking(
        bench.spi.reborrow(),
        bench.spi_clock.reborrow(),
        bench.spi_out.reborrow(),
        bench.spi_in.reborrow(),
        config,
    );
    let _pin = embassy_stm32::gpio::Input::new(bench.nfc_or_rfid.reborrow(), embassy_stm32::gpio::Pull::None);
    cortex_m::interrupt::free(|_| {
        const PORT_A: u8 = 0;
        pac::SYSCFG.exticr(LINE / 4).modify(|w| w.set_exti(LINE % 4, PORT_A));
        pac::EXTI.rtsr(0).modify(|w| w.set_line(LINE, true));
        pac::EXTI.pr(0).write_value(Lines(1 << LINE));
        pac::EXTI.cpu(0).imr(0).modify(|w| w.set_line(LINE, true));
    });
    let _line = bench.line_2_interrupt.run(rose);
    let mut radio = Radio::new(Chip { bus, select: &mut bench.nfc_select }, Told);
    radio.start().await?;
    findings.is("it is there, and is ready", true);

    ok(keys).await;
    let mut reader = a::Reader::new(());
    radio.reading().talk(&mut reader).await?;
    findings.is("one of two cards of type A is chosen", reader.identity().is_some_and(|it| it.uid.bytes() == NUMBER));
    findings.is("and there was another one", reader.is_crowded());
    for (what, technology, question, checksum, wanted) in [
        ("a card of type B", Technology::B, WHO_B, Checksum::B, HERE_B),
        ("a card of FeliCa", Technology::F, WHO_F, Checksum::F, HERE_F),
        ("a card of ISO15693", Technology::V, WHO_V, Checksum::B, HERE_V),
        ("a long question to it, and a long answer", Technology::V, &LONG, Checksum::B, &LONG),
    ] {
        let mut reader = Once::new(technology, question, checksum);
        radio.reading().talk(&mut reader).await?;
        findings.is(what, reader.answer == Some(checked(wanted, checksum)));
    }

    // From here on it is a card, which only answers.
    let gone = Signal::new();
    let identity = a::Identity { uid: a::Uid::Four([0x08, 0x12, 0x34, 0x56]), atqa: [0x00, 0x04], sak: 0x20 };
    let guise_f = Guise::F { system: [0x12, 0xFC], number: NUMBER_F, abilities: [0xFF; 8] };
    for (what, guise, checksum, question, answer, choices) in [
        ("choices as a card of type A", Guise::A(identity), Checksum::A, QUESTION, ANSWER, 1),
        ("choices as a card of FeliCa", guise_f, Checksum::F, LETTER, REPLY, 1),
        ("choices as a card of ISO15693", Guise::V, Checksum::B, WHO_V, HERE_V, 0),
    ] {
        let after = match guise {
            Guise::A(_) => a::answer_after(&checked(question, checksum)),
            Guise::F { .. } => Cycles::micros(2500),
            Guise::V => Cycles(4352),
        };
        let answer = checked(answer, checksum);
        let mut card = Parrot { checksum, question, answer, after, choices: 0, gone: &gone };
        if let Either::First(end) = select(radio.emulate(&guise, &mut card, &mut Plain), gone.wait()).await {
            let Err(fault) = end;
            return Err(fault);
        }
        findings.check(what, card.choices, choices);
    }
    Ok(())
}

/// Until it is pressed, and let go.
async fn ok(keys: &mut Keys) {
    let mut contacts = Contacts::default();
    loop {
        if contacts.is_at_rest() {
            keys.close().await;
        } else {
            Timer::after_millis(5).await;
        }
        if let Some((Key::Ok, false)) = contacts.read(keys.closed()) {
            return;
        }
    }
}
