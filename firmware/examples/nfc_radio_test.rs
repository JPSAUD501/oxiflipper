// SPDX-License-Identifier: GPL-3.0-only

//! Takes the ST25R3916 through all that a job can do with it: it is a reader, it looks for the field of another one, and it
//! is a card. scripts/radios-test/nfc.py runs it in the emulator, is the cards and the readers around it, and breaks the
//! chip. It is on the wires of the firmware. While it is a card, the display is drawn, a serial port talks and the clock of
//! the tasks rings all the time. More cards, whole ones, are in nfc_test.rs.
//!
//! Then the parts of the area do with a tag what a person does, over the antenna that the firmware lends them. They are only
//! in it when `cargo modules --example nfc_radio_test` built it.
//!
//! Its field comes on when OK is pressed, and never by itself.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    mem::MaybeUninit,
    pin::pin,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::{asm, peripheral::DWT};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_design::{Frame as Picture, Key};
use oxiflipper_header::{Line, Parts};
use oxiflipper_nfc::{Card, Checksum, Cycles, Frame, Heard, Listen, Reader, Receive, Reply, Send, Step, Technology, a};
use oxiflipper_parts::{identity::Panel, keys::Contacts};
use oxiflipper_ports::Pool;
use oxiflipper_st25r3916::{Fault, Guise};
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
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "trial/in_flash.rs"]
mod in_flash;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "trial/line.rs"]
mod line;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "nfc_radio_test/parts.rs"]
mod parts;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/ports"]
mod ports {
    pub mod antenna;
    pub mod clock;
    pub mod near;
    pub mod random;
}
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
#[path = "../src/rooms.rs"]
mod rooms;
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
#[path = "../src/slips.rs"]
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
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use bench::Bench;
use board::Board;
use header::{
    owner::Ask,
    serial::{Port, Ways, Which, Wiring},
};
use keys::Keys;
use ports::{antenna::Antenna, near};
use radios::{
    nfc::{self, Clock, Nfc, nfc},
    nfc_card,
    spi::Wires,
};
use report::Findings;
use shared::{DisplayAndCard, Shared};
use signals::{Dma, Rings};
use turns::Turns;
use urgent::Urgent;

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
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    arena.share();
    // A shell takes most of the stack while it is made, so this comes before the tasks need it.
    let lent = parts::lent(arena);
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(walk(shared, lent, board.keys, (board.display, board.identity.panel))));
    loop {
        asm::wfi();
    }
}

/// What the chip has of the bench.
macro_rules! chip {
    ($bench:expr) => {
        nfc::Parts {
            wires: Wires {
                spi: $bench.spi.reborrow(),
                clock: $bench.spi_clock.reborrow(),
                input: $bench.spi_in.reborrow(),
                output: $bench.spi_out.reborrow(),
            },
            select: &mut $bench.nfc_select,
            interrupt: $bench.nfc_or_rfid.reborrow(),
            line: $bench.line_2.reborrow(),
            line_interrupt: &mut $bench.line_2_interrupt,
            rise: &$bench.line_2_rise,
        }
    };
}

/// And what it has to be a card.
macro_rules! wires {
    ($bench:expr, $rings:expr) => {
        nfc_card::Parts {
            timer: $bench.timer_2.reborrow(),
            dma: Dma {
                first: $bench.dma2_channel_1.reborrow(),
                second: $bench.dma2_channel_2.reborrow(),
                rings: $rings.reborrow(),
            },
            rise: &$bench.line_2_rise,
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
        Fault::WrongChip(_) => 2,
        Fault::Oscillator => 3,
        Fault::Stuck => 4,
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

/// A picture every 10 ms, and with each 3 ms without a turn for any task, which is longer than most take to draw.
#[embassy_executor::task]
async fn draw(screen: Screen, bus: &'static Turns<DisplayAndCard>) {
    const A_PICTURE: u32 = 64 * 3000;
    let (wires, panel) = screen;
    display::start(wires, bus, panel);
    loop {
        display::is_free().await;
        display::show(&Picture::new()).await;
        asm::delay(A_PICTURE);
        Timer::after_millis(10).await;
    }
}

type Screen = (display::Wires, Panel);

/// It says one line after the other.
#[embassy_executor::task]
async fn talk() {
    let ask = Ask::new("console", Parts::SERIAL).taking_over(true);
    let header = defmt::unwrap!(defmt::unwrap!(ask.lend().ok()).await.ok());
    let mut port = defmt::unwrap!(Port::new(&header, Which::Usart, Line::at(921_600), Wiring::plain(Ways::Both)).ok());
    loop {
        port.send(b"a line that nobody reads\n").await;
    }
}

/// The clock of the tasks rings for it as often as it can.
#[embassy_executor::task]
async fn count() {
    loop {
        Timer::after_ticks(1).await;
    }
}

/// For DMA. The second core does not run here, so this is in its memory, and the stack has more.
#[unsafe(link_section = ".beyond")]
static mut RINGS: MaybeUninit<[[AtomicU32; 512]; 2]> = MaybeUninit::uninit();

#[embassy_executor::task]
async fn walk(shared: &'static Shared, lent: parts::Lent, wires: keys::Wires, screen: Screen) {
    let mut findings = Findings;
    let mut keys = Keys::new(wires);
    // SAFETY: nothing else names it, and there is one of this task, once.
    let memory = unsafe { (&raw mut RINGS).as_mut_unchecked() };
    let rings = &mut Rings::new(memory.write([const { [const { AtomicU32::new(0) }; 512] }; 2]));
    let bench = &mut *shared.bench.take().await;
    let read = reads(bench, &mut findings, &mut keys).await;
    findings.check("the trouble of the chip as a reader", read.map_or_else(digit, |()| 0), 0);
    // SAFETY: this is a task of the executor, which never goes.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    tasks.spawn(defmt::unwrap!(draw(screen, &shared.display_and_card)));
    tasks.spawn(defmt::unwrap!(talk()));
    tasks.spawn(defmt::unwrap!(count()));
    let answered = answers(bench, rings, &mut findings, &mut keys).await;
    findings.check("the trouble of the chip as a card", answered.map_or_else(digit, |()| 0), 0);
    // The bus takes no time in the emulator, and on the chip half a millisecond when its memory is full.
    const MICROSECONDS: u32 = 7_000;
    let longest = LONGEST.load(Relaxed) / 64;
    findings.check("the longest step in microseconds", longest, longest.min(MICROSECONDS));

    // It is only for tasks that go on in one executor.
    let random: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    tasks.spawn(defmt::unwrap!(ports::random::run(random, &shared.random)));
    let parts = near::Parts { chip: chip!(bench), wires: wires!(bench, rings), urgent: &mut bench.urgent, random };
    let antenna = Antenna::new(parts, defmt::unwrap!(Antenna::place(lent.arena), "there is no memory for the antenna"));
    parts::works(lent, antenna, random, &mut findings, &mut keys).await;
    findings.end();
}

/// How many jobs are dropped, and how many microseconds later each is than the one before.
const DROPS: u64 = 60;
const LATER: u64 = 500;

async fn reads(bench: &mut Bench, findings: &mut Findings, keys: &mut Keys) -> Result<(), Fault> {
    let mut radio = nfc(chip!(bench), Clock::new());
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

/// The chip as a card, in the interrupt for what cannot wait, as the port has it.
struct Disguise<'b> {
    radio: Nfc<'b>,
    wires: nfc_card::Wires<'b>,
    urgent: &'b mut Urgent,
}

impl Disguise<'_> {
    async fn be(&mut self, guise: &Guise, card: &mut Parrot<'_>) -> Fault {
        let work = pin!(timed(self.radio.emulate(guise, card, &mut self.wires)));
        let Err(fault) = self.urgent.run(work).await;
        fault
    }
}

/// It only answers here.
async fn answers(
    bench: &mut Bench,
    rings: &mut Rings<'_>,
    findings: &mut Findings,
    keys: &mut Keys,
) -> Result<(), Fault> {
    let clock = Clock::new();
    let mut chip = Disguise {
        radio: nfc(chip!(bench), clock),
        wires: nfc_card::Wires::new(wires!(bench, rings), clock),
        urgent: &mut bench.urgent,
    };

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
    if let Either::First(fault) = select(chip.be(&guise_f, &mut card), gone.wait()).await {
        return Err(fault);
    }
    for late in 1..=DROPS {
        let (_, guise, checksum, question, answer, _) = &kinds[late as usize % kinds.len()];
        let mut card = Parrot::new(guise, *checksum, question, answer, &gone);
        let drop = Timer::after_micros(late * LATER);
        if let Either::First(fault) = select(chip.be(guise, &mut card), drop).await {
            return Err(fault);
        }
    }
    findings.is("many cards are dropped", true);
    ok(keys).await;
    gone.reset();

    for (what, guise, checksum, question, answer, choices) in &kinds {
        let mut card = Parrot::new(guise, *checksum, question, answer, &gone);
        if let Either::First(fault) = select(chip.be(guise, &mut card), gone.wait()).await {
            return Err(fault);
        }
        findings.check(what, card.choices, *choices);
    }
    let mut card = Parrot::new(&guise_f, Checksum::F, LETTER, REPLY, &gone);
    let broken = chip.be(&guise_f, &mut card).await;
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
