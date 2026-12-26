// SPDX-License-Identifier: GPL-3.0-only

//! Takes the ST25R3916 through all that a job can do with it: it is a reader, it looks for the field of another one, and it
//! is a card. scripts/radios-test/nfc.py runs it in the emulator, is the cards and the readers around it, and breaks the
//! chip. As a reader the chip is on the wires of the firmware. As a card it has a line of its own here, which waits for each
//! edge that it plays. More cards, whole ones, are in nfc_test.rs.
//!
//! Its field comes on when OK is pressed, and never by itself.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    pin::pin,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::{asm, peripheral::DWT};
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    interrupt,
    interrupt::InterruptExt,
    pac::{self, exti::regs::Lines, gpio::vals},
};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    channel::Channel,
    signal::Signal,
};
use embassy_time::Timer;
use oxiflipper_design::Key;
use oxiflipper_nfc::{Card, Checksum, Cycles, Frame, Heard, Listen, Reader, Receive, Reply, Send, Step, Technology, a};
use oxiflipper_parts::keys::Contacts;
use oxiflipper_st25r3916::{Fault, Guise, Line, Load, Moment, Radio};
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
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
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
use radios::{
    nfc::{Parts, nfc},
    spi::{Selected, Wires},
};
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

/// The wires of the bus.
macro_rules! wires {
    ($bench:expr) => {
        Wires {
            spi: $bench.spi.reborrow(),
            clock: $bench.spi_clock.reborrow(),
            input: $bench.spi_in.reborrow(),
            output: $bench.spi_out.reborrow(),
        }
    };
}

/// For how many beats of the processor a job kept everybody else waiting, at most.
static LONGEST: AtomicU32 = AtomicU32::new(0);

async fn timed<T>(job: impl Future<Output = T>) -> T {
    let mut job = pin!(job);
    core::future::poll_fn(|context| {
        let start = DWT::cycle_count();
        let polled = job.as_mut().poll(context);
        LONGEST.fetch_max(DWT::cycle_count().wrapping_sub(start), Relaxed);
        polled
    })
    .await
}

const fn digit(fault: Fault) -> u32 {
    match fault {
        Fault::Bus => 1,
        Fault::WrongChip => 2,
        Fault::Oscillator => 3,
        Fault::Stuck => 4,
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

    async fn rise(&mut self, end: Moment) -> Option<Moment> {
        loop {
            BELL.reset();
            if Self::is_high() {
                return Some(ROSE.lock(|rose| *rose));
            }
            if let Either::Second(()) = select(BELL.wait(), until(end)).await {
                return None;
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

impl oxiflipper_st25r3916::Wires for Plain {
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
        // Another interrupt would make an edge late.
        cortex_m::interrupt::free(|_| {
            let start = DWT::cycle_count();
            let lead = u64::from(at.since(now()).0);
            for (count, edge) in load.edges().enumerate() {
                let beats = ((lead + u64::from(edge.0)) * BEATS / CYCLES) as u32;
                while DWT::cycle_count().wrapping_sub(start) < beats {}
                Self::set(count % 2 == 0);
            }
            Self::set(false);
        });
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

impl<'a> Parrot<'a> {
    fn new(
        guise: &Guise,
        checksum: Checksum,
        question: &'a [u8],
        answer: &[u8],
        gone: &'a Signal<CriticalSectionRawMutex, ()>,
    ) -> Self {
        let after = match guise {
            Guise::A(_) => a::answer_after(&checked(question, checksum)),
            Guise::F { .. } => Cycles::micros(2500),
            Guise::V => Cycles(4352),
        };
        Self { checksum, question, answer: checked(answer, checksum), after, choices: 0, gone }
    }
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
    let bench = &mut *bench.take().await;
    let read = reads(bench, &mut findings, &mut keys).await;
    findings.check("the trouble of the chip as a reader", read.map_or_else(digit, |()| 0), 0);
    let answered = answers(bench, &mut findings, &mut keys).await;
    findings.check("the trouble of the chip as a card", answered.map_or_else(digit, |()| 0), 0);
    // The bus takes no time in the emulator, and on the chip half a millisecond when its memory is full.
    const MICROSECONDS: u32 = 7_000;
    let longest = LONGEST.load(Relaxed) / 64;
    findings.check("the longest step in microseconds", longest, longest.min(MICROSECONDS));
    findings.end();
}

/// How many jobs are dropped, and how many microseconds later each is than the one before.
const DROPS: u64 = 60;
const LATER: u64 = 500;

async fn reads(bench: &mut Bench, findings: &mut Findings, keys: &mut Keys) -> Result<(), Fault> {
    let mut radio = nfc(Parts {
        wires: wires!(bench),
        select: &mut bench.nfc_select,
        interrupt: bench.nfc_or_rfid.reborrow(),
        line: bench.line_2.reborrow(),
        line_interrupt: &mut bench.line_2_interrupt,
    });
    radio.start().await?;
    findings.is("it is there, and is ready", true);

    ok(keys).await;
    let mut reader = a::Reader::new(());
    timed(radio.reading().talk(&mut reader)).await?;
    findings.is("one of two cards of type A is chosen", reader.identity().is_some_and(|it| it.uid.bytes() == NUMBER));
    findings.is("and there was another one", reader.is_crowded());
    for (what, technology, question, checksum, wanted) in [
        ("a card of type B", Technology::B, WHO_B, Checksum::B, HERE_B),
        ("a card of FeliCa", Technology::F, WHO_F, Checksum::F, HERE_F),
        ("a card of ISO15693", Technology::V, WHO_V, Checksum::B, HERE_V),
        ("a long question to it, and a long answer", Technology::V, &LONG, Checksum::B, &LONG),
    ] {
        let mut reader = Once::new(technology, question, checksum);
        timed(radio.reading().talk(&mut reader)).await?;
        findings.is(what, reader.answer == Some(checked(wanted, checksum)));
    }

    for late in 1..=DROPS {
        let looking = async {
            let mut watching = radio.watch().await?;
            loop {
                watching.change().await?;
            }
        };
        let looked: Either<Result<(), Fault>, ()> = select(looking, Timer::after_micros(late * LATER)).await;
        if let Either::First(Err(fault)) = looked {
            return Err(fault);
        }
    }
    findings.is("many that look for a field are dropped", true);
    let mut watching = radio.watch().await?;
    findings.is("no field is there", !timed(watching.change()).await?);
    findings.is("the field of a reader comes", timed(watching.change()).await?);
    findings.is("and goes", !timed(watching.change()).await?);
    // From here on nothing comes, and the chip breaks.
    let broken = timed(watching.change()).await;
    findings.check("a chip that is gone while it looks for a field", broken.map_or_else(digit, |_| 0), 2);
    drop(watching);
    let broken = radio.start().await;
    findings.check("and for the next job", broken.map_or_else(digit, |()| 0), 2);
    ok(keys).await;
    Ok(())
}

/// It only answers here.
async fn answers(bench: &mut Bench, findings: &mut Findings, keys: &mut Keys) -> Result<(), Fault> {
    let _pin = embassy_stm32::gpio::Input::new(bench.nfc_or_rfid.reborrow(), embassy_stm32::gpio::Pull::None);
    cortex_m::interrupt::free(|_| {
        const PORT_A: u8 = 0;
        pac::SYSCFG.exticr(LINE / 4).modify(|w| w.set_exti(LINE % 4, PORT_A));
        pac::EXTI.rtsr(0).modify(|w| w.set_line(LINE, true));
        pac::EXTI.pr(0).write_value(Lines(1 << LINE));
        pac::EXTI.cpu(0).imr(0).modify(|w| w.set_line(LINE, true));
    });
    let _line = bench.line_2_interrupt.run(rose);
    let mut radio = Radio::new(Selected { bus: wires!(bench).for_nfc(), select: &mut bench.nfc_select }, Told);

    let gone = Signal::new();
    let identity = a::Identity { uid: a::Uid::Four([0x08, 0x12, 0x34, 0x56]), atqa: [0x00, 0x04], sak: 0x20 };
    let guise_f = Guise::F { system: [0x12, 0xFC], number: NUMBER_F, abilities: [0xFF; 8] };
    let kinds = [
        ("choices as a card of type A", Guise::A(identity), Checksum::A, QUESTION, ANSWER, 1),
        ("choices as a card of FeliCa", guise_f, Checksum::F, LETTER, REPLY, 1),
        ("choices as a card of ISO15693", Guise::V, Checksum::B, WHO_V, HERE_V, 0),
    ];
    // Its reader comes and goes many times. After the first one, the time runs for both.
    let mut card = Parrot::new(&guise_f, Checksum::F, LETTER, REPLY, &gone);
    if let Either::First(Err(fault)) = select(radio.emulate(&guise_f, &mut card, &mut Plain), gone.wait()).await {
        return Err(fault);
    }
    for late in 1..=DROPS {
        let (_, guise, checksum, question, answer, _) = &kinds[late as usize % kinds.len()];
        let mut card = Parrot::new(guise, *checksum, question, answer, &gone);
        let drop = Timer::after_micros(late * LATER);
        if let Either::First(Err(fault)) = select(radio.emulate(guise, &mut card, &mut Plain), drop).await {
            return Err(fault);
        }
    }
    findings.is("many cards are dropped", true);
    ok(keys).await;
    gone.reset();

    for (what, guise, checksum, question, answer, choices) in &kinds {
        let mut card = Parrot::new(guise, *checksum, question, answer, &gone);
        let mut wires = Plain;
        let job = select(radio.emulate(guise, &mut card, &mut wires), gone.wait());
        // The answer of ISO15693 is played by hand here.
        let end = if matches!(guise, Guise::V) { job.await } else { timed(job).await };
        if let Either::First(Err(fault)) = end {
            return Err(fault);
        }
        findings.check(what, card.choices, *choices);
    }
    let mut card = Parrot::new(&guise_f, Checksum::F, LETTER, REPLY, &gone);
    let Err(broken) = timed(radio.emulate(&guise_f, &mut card, &mut Plain)).await;
    findings.check("a chip that is gone while it is a card", digit(broken), 2);
    ok(keys).await;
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
