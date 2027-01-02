// SPDX-License-Identifier: GPL-3.0-only

//! Takes the CC1101 inside through all that a job can do with it: signals and packets both ways, a job that is dropped at
//! any moment, and a chip that is missing or broken. scripts/radios-test/subghz.py runs it in the emulator, is what is on
//! the air around it, and breaks the chip. What a job of the firmware does with it is in subghz_test.rs.
//!
//! It only sends after OK, and never by itself.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    fmt::Write as _,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::{asm, peripheral::DWT};
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::{Either, select};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Duration, Instant, Timer};
use heapless::String;
use oxiflipper_cc1101::{
    Airtime, Direct, Frequency, LONGEST_PACKET, Packets, Payload, Place, Preset, Range, Received, Rules, Station,
    Trouble,
};
use oxiflipper_design::Key;
use oxiflipper_parts::keys::Contacts;
use oxiflipper_ports::Heard;
use oxiflipper_signal::{Level, Pulse};
use oxiflipper_subghz::SILENCE;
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
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use bench::Bench;
use board::Board;
use keys::Keys;
use radios::{
    spi::Wires,
    subghz::{Data, Radio, inside},
};
use report::Findings;
use shared::Shared;
use signals::{
    Dma, Rings,
    subghz::{Air, Pin, Quiet, Sender},
};
use turns::Turns;

/// What both sides say, and scripts/radios-test/subghz.py has the same.
const FREQUENCY: u32 = 433_920_000;
const ELSEWHERE: u32 = 868_350_000;
const HEARD: [i32; 7] = [500, -1000, 1500, -500, 300, -700, 2000];
const SENT: [i32; 8] = [400, -800, 1200, -400, 400, -1600, 800, -1000];
/// It is on the air for more than two seconds with these.
const TIMES: usize = 400;
const PACKET: &[u8] = b"from the other side";
const ANSWER: &[u8] = b"and back to it";
const LONG: [u8; LONGEST_PACKET] = [0x5A; _];

/// How many jobs are dropped, and how many microseconds later each is than the one before.
const DROPS: u64 = 60;
const LATER: u64 = 700;

/// What subghz.py does to the chip, and what becomes of a job then, a digit for each step: to check it, to listen, to send
/// a signal and to send a packet.
const FAULTS: [(&str, u32); 4] = [("absent", 1111), ("no-lock", 555), ("mute", 444), ("stuck", 440)];
/// The same while the chip listens for a packet: what comes, and then the step back to silence, which is none for a chip
/// that went to rest with its trouble.
const WHILE_LISTENING: [(&str, u32); 4] = [("absent", 10), ("no-lock", 50), ("mute", 40), ("stuck", 94)];
const WHILE_SENDING: [(&str, u32); 2] = [("absent", 1), ("stuck", 9)];

const fn digit(done: Result<(), Trouble>) -> u32 {
    match done {
        Ok(()) => 0,
        Err(Trouble::Absent) => 1,
        Err(Trouble::DataPin) => 2,
        Err(Trouble::Stuck) => 4,
        Err(Trouble::NoLock) => 5,
        Err(Trouble::Refused(_)) => 6,
        Err(Trouble::Stranger { .. }) => 7,
    }
}

/// It went on until OK was pressed.
const WENT_ON: u32 = 9;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();
/// For how many beats of the processor a step kept everybody else waiting, at most.
static LONGEST: AtomicU32 = AtomicU32::new(0);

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

/// The chip, for one job. By the fields of the bench, because the pin of the signal goes to somebody else.
macro_rules! radio {
    ($bench:expr) => {
        inside(
            Wires {
                spi: $bench.spi.reborrow(),
                clock: $bench.spi_clock.reborrow(),
                input: $bench.spi_in.reborrow(),
                output: $bench.spi_out.reborrow(),
            }
            .for_subghz(),
            &mut $bench.subghz_select,
            &mut $bench.subghz_antenna,
        )
    };
}

macro_rules! dma {
    ($bench:expr, $rings:expr) => {
        Dma {
            first: $bench.dma2_channel_1.reborrow(),
            second: $bench.dma2_channel_2.reborrow(),
            rings: $rings.reborrow(),
        }
    };
}

/// The data pin, and the timer that turns it into pulses.
macro_rules! air {
    ($bench:expr, $rings:expr) => {{
        let pin = Pin::Inside($bench.subghz_data.reborrow());
        Air::new($bench.timer_2.reborrow(), dma!($bench, $rings), pin, SILENCE, None)
    }};
}

/// The pin while the chip does not drive it, and is not on the air either.
macro_rules! quiet {
    ($bench:expr) => {
        Quiet::new(Pin::Inside($bench.subghz_data.reborrow()))
    };
}

/// A signal on the air. Wherever it ends, the pin is quiet before the chip is.
struct OnAir<'a, 'b> {
    sender: Option<Sender<'a>>,
    radio: &'a mut Radio<'b>,
}

macro_rules! on_air {
    ($bench:expr, $rings:expr, $quiet:expr, $radio:expr) => {{
        let sender = Sender::new($quiet, $bench.timer_2.reborrow(), dma!($bench, $rings), None, None);
        OnAir { sender: Some(sender), radio: $radio }
    }};
}

impl OnAir<'_, '_> {
    async fn play(&mut self, times: usize) -> bool {
        let sender = defmt::unwrap!(self.sender.as_mut());
        sender.play(&mut signal(times)).await.is_ok()
    }
}

impl Drop for OnAir<'_, '_> {
    fn drop(&mut self) {
        let _quiet = self.sender.take().map(Sender::stop);
        self.radio.rest();
    }
}

fn at<M>(preset: Preset<M>, hertz: u32) -> Station<M> {
    Station::new(preset, defmt::unwrap!(Frequency::new(hertz)))
}

const SIGNALS: Preset<Direct> = Preset::AM650;
const PACKETS: Preset<Packets> = Preset::GFSK;

/// How often the chip is asked whether a packet came or went.
const LOOK: Duration = Duration::from_millis(1);

async fn next(radio: &mut Radio<'_>, buffer: &mut [u8; LONGEST_PACKET]) -> Result<Received, Trouble> {
    loop {
        if let Some(received) = radio.look(buffer)? {
            return Ok(received);
        }
        Timer::after(LOOK).await;
    }
}

async fn gone(radio: &mut Radio<'_>) -> Result<(), Trouble> {
    for _ in 0..Payload::SLOWEST_MS {
        // A tick is 30 us, and the first one can be over at once.
        Timer::after(LOOK + Duration::from_ticks(1)).await;
        if radio.is_gone()? {
            return Ok(());
        }
    }
    Err(Trouble::Stuck)
}

const RULES: Rules<'static> = Rules { range: Range::Usual, place: Place::Ignored };

fn payload(bytes: &[u8]) -> Payload<'_> {
    defmt::unwrap!(Payload::new(bytes))
}

/// `SENT`, over and over.
fn signal(times: usize) -> impl Iterator<Item = Pulse> {
    (0..times).flat_map(|_| SENT).map(|length| {
        let level = if length > 0 { Level::High } else { Level::Low };
        Pulse::new(level, length.unsigned_abs())
    })
}

fn timed<T>(step: impl FnOnce() -> T) -> T {
    let start = DWT::cycle_count();
    let done = step();
    LONGEST.fetch_max(DWT::cycle_count().wrapping_sub(start), Relaxed);
    done
}

#[embassy_executor::task]
async fn walk(bench: &'static Turns<Bench>, wires: keys::Wires) {
    let mut findings = Findings;
    let mut keys = Keys::new(wires);
    let airtime = Airtime::new(|| Instant::now().as_millis());
    let memory: Option<&'static mut _> = cortex_m::singleton!(
        : [[AtomicU32; 512]; 2] = [const { [const { AtomicU32::new(0) }; 512] }; 2]
    );
    let rings = &mut Rings::new(defmt::unwrap!(memory));
    let bench = &mut *bench.take().await;
    let done = work(bench, rings, &airtime, &mut findings, &mut keys).await;
    findings.check("the chip had no trouble", digit(done), 0);

    ok(&mut keys).await;
    let mut open = 0;
    for late in 1..=DROPS {
        select(everything(bench, rings, &airtime), Timer::after_micros(late * LATER)).await;
        open += u32::from(bench.subghz_antenna.is_set_high());
        Timer::after_millis(5).await;
    }
    findings.check("dropped jobs that left the antenna joined", open, 0);
    // The processor can start again while the chip works, and nobody is there to drop anything.
    let mut left = radio!(bench);
    let _ = left.tune(&at(SIGNALS, FREQUENCY)).and_then(|()| left.listen());
    core::mem::forget(left);
    findings.is("a chip that nobody stopped is put to rest", radio!(bench).stop_whatever().is_ok());
    slowest(&mut findings, "the longest step in microseconds");

    for (fault, wanted) in FAULTS {
        ok(&mut keys).await;
        let steps = [
            timed(|| radio!(bench).check(&mut Data::new(bench.subghz_data.reborrow()))).map(drop),
            listens(bench),
            sends(bench, &airtime),
            sends_a_packet(bench, &airtime).await,
        ];
        let digits = steps.into_iter().fold(0, |all, done| all * 10 + digit(done));
        told(&mut findings, fault, "check, listen, send, packet", digits, wanted);
        ok(&mut keys).await;
        told(&mut findings, fault, "over, and it listens", digit(listens(bench)), 0);
    }
    for (fault, wanted) in WHILE_LISTENING {
        ok(&mut keys).await;
        let got = breaks_while_it_listens(bench, &mut keys).await;
        told(&mut findings, fault, "while it listens, and to stop", got.unwrap_or(u32::MAX), wanted);
    }
    for (fault, wanted) in WHILE_SENDING {
        ok(&mut keys).await;
        let got = breaks_while_it_sends(bench, rings, &airtime, &mut keys).await;
        told(&mut findings, fault, "while it sends", got.unwrap_or(u32::MAX), wanted);
    }
    slowest(&mut findings, "the longest step of a broken chip");
    findings.end();
}

fn told(findings: &mut Findings, fault: &str, what: &str, got: u32, wanted: u32) {
    let mut line = String::<56>::new();
    let _ = write!(line, "{fault}: {what}");
    findings.check(&line, got, wanted);
}

/// No task may keep the others waiting for 8 ms. The bus takes no time in the emulator, and on the chip up to a millisecond
/// of such a step.
fn slowest(findings: &mut Findings, what: &str) {
    const MICROSECONDS: u32 = 7_000;
    let longest = LONGEST.swap(0, Relaxed) / 64;
    findings.check(what, longest, longest.min(MICROSECONDS));
}

/// Each thing once, with somebody on the other side.
async fn work(
    bench: &mut Bench,
    rings: &mut Rings<'static>,
    airtime: &Airtime,
    findings: &mut Findings,
    keys: &mut Keys,
) -> Result<(), Trouble> {
    let checked = timed(|| radio!(bench).check(&mut Data::new(bench.subghz_data.reborrow())))?;
    findings.check("it is there, and its data pin follows it", checked.version.into(), 20);

    let mut radio = radio!(bench);
    timed(|| radio.tune(&at(SIGNALS, FREQUENCY)))?;
    timed(|| radio.listen())?;
    let mut air = air!(bench, rings);
    let mut wanted = HEARD.into_iter().peekable();
    let mut right = 0;
    while wanted.peek().is_some() {
        let mut pulses = [Pulse::low(0); HEARD.len()];
        let heard = match air.hear(&mut pulses).await {
            Heard::Pulses(count) => &pulses[..count],
            Heard::Silence => continue,
            Heard::Lost => break,
        };
        // Nobody knows how long the silence before the first one is.
        let is_before = move |pulse: &&Pulse| right == 0 && pulse.level() == Level::Low;
        for (pulse, wanted) in heard.iter().skip_while(is_before).zip(&mut wanted) {
            let is_right = (pulse.level() == Level::High) == (wanted > 0);
            right += u32::from(is_right && pulse.length().abs_diff(wanted.unsigned_abs()) <= 1);
        }
    }
    findings.check("pulses that came as they were given", right, HEARD.len() as u32);
    findings.is("it still listens", radio.strength().is_some());
    drop(air);
    timed(|| radio.rest());

    timed(|| radio.tune(&at(PACKETS, FREQUENCY)))?;
    timed(|| radio.listen())?;
    let mut buffer = [0; LONGEST_PACKET];
    let received = next(&mut radio, &mut buffer).await?;
    findings.is("the packet after three that are not for it", &buffer[..received.length] == PACKET);
    findings.check("its strength under 0 dBm", received.strength.dbm().unsigned_abs().into(), 62);
    findings.check("its quality", received.quality.into(), 33);
    let received = next(&mut radio, &mut buffer).await?;
    findings.is("the longest packet right after it", buffer[..received.length] == LONG);
    timed(|| radio.tune(&at(PACKETS, ELSEWHERE)))?;
    timed(|| radio.listen())?;
    let received = next(&mut radio, &mut buffer).await?;
    findings.is("a packet on another frequency", &buffer[..received.length] == ANSWER);
    timed(|| radio.rest());

    findings.is("it waits before it sends packets", true);
    ok(keys).await;
    timed(|| radio.tune(&at(PACKETS, FREQUENCY)))?;
    for bytes in [ANSWER, &LONG, &LONG[..1]] {
        timed(|| radio.send_packet(&RULES, airtime, payload(bytes)))?;
        gone(&mut radio).await?;
        timed(|| radio.stop())?;
    }
    findings.is("three packets are gone", true);
    timed(|| radio.rest());

    findings.is("it waits before it sends a signal", true);
    ok(keys).await;
    let quiet = quiet!(bench);
    timed(|| radio.tune(&at(SIGNALS, FREQUENCY)))?;
    timed(|| radio.send(&RULES, airtime))?;
    let mut on_air = on_air!(bench, rings, quiet, &mut radio);
    findings.is("the signal is gone", on_air.play(TIMES).await);
    on_air.radio.confirm()?;
    timed(|| drop(on_air));
    Ok(())
}

/// What a job can do, one after the other. Nobody is on the other side, so it ends with a wait.
async fn everything(bench: &mut Bench, rings: &mut Rings<'static>, airtime: &Airtime) -> Result<(), Trouble> {
    let mut radio = radio!(bench);
    timed(|| radio.tune(&at(PACKETS, FREQUENCY)))?;
    timed(|| radio.send_packet(&RULES, airtime, payload(b"Open")))?;
    gone(&mut radio).await?;
    timed(|| radio.stop())?;
    timed(|| radio.listen())?;
    select(next(&mut radio, &mut [0; LONGEST_PACKET]), Timer::after_millis(3)).await;
    timed(|| radio.rest());

    let quiet = quiet!(bench);
    timed(|| radio.tune(&at(SIGNALS, FREQUENCY)))?;
    timed(|| radio.send(&RULES, airtime))?;
    let mut on_air = on_air!(bench, rings, quiet, &mut radio);
    on_air.play(1).await;
    timed(|| drop(on_air));

    timed(|| radio.tune(&at(SIGNALS, FREQUENCY)))?;
    timed(|| radio.listen())?;
    let mut air = air!(bench, rings);
    loop {
        air.hear(&mut [Pulse::low(0); 8]).await;
    }
}

fn listens(bench: &mut Bench) -> Result<(), Trouble> {
    let mut radio = radio!(bench);
    timed(|| radio.tune(&at(SIGNALS, FREQUENCY)))?;
    timed(|| radio.listen())?;
    timed(|| radio.stop())
}

/// Nothing but silence, because the pin is low.
fn sends(bench: &mut Bench, airtime: &Airtime) -> Result<(), Trouble> {
    let _quiet = quiet!(bench);
    let mut radio = radio!(bench);
    timed(|| radio.tune(&at(SIGNALS, FREQUENCY)))?;
    timed(|| radio.send(&RULES, airtime))?;
    timed(|| radio.stop())
}

async fn sends_a_packet(bench: &mut Bench, airtime: &Airtime) -> Result<(), Trouble> {
    let mut radio = radio!(bench);
    timed(|| radio.tune(&at(PACKETS, FREQUENCY)))?;
    timed(|| radio.send_packet(&RULES, airtime, payload(ANSWER)))?;
    gone(&mut radio).await?;
    timed(|| radio.stop())
}

/// The error is of a chip that was broken before it listened.
async fn breaks_while_it_listens(bench: &mut Bench, keys: &mut Keys) -> Result<u32, Trouble> {
    let mut radio = radio!(bench);
    timed(|| radio.tune(&at(PACKETS, FREQUENCY)))?;
    timed(|| radio.listen())?;
    let mut buffer = [0; LONGEST_PACKET];
    let heard = async {
        loop {
            if let Err(trouble) = next(&mut radio, &mut buffer).await {
                return trouble;
            }
        }
    };
    let heard = match select(heard, ok(keys)).await {
        Either::First(trouble) => digit(Err(trouble)),
        Either::Second(()) => WENT_ON,
    };
    Ok(heard * 10 + digit(timed(|| radio.stop())))
}

async fn breaks_while_it_sends(
    bench: &mut Bench,
    rings: &mut Rings<'static>,
    airtime: &Airtime,
    keys: &mut Keys,
) -> Result<u32, Trouble> {
    let quiet = quiet!(bench);
    let mut radio = radio!(bench);
    timed(|| radio.tune(&at(SIGNALS, FREQUENCY)))?;
    timed(|| radio.send(&RULES, airtime))?;
    let on_air = on_air!(bench, rings, quiet, &mut radio);
    let sent = async {
        loop {
            Timer::after_millis(10).await;
            if let Err(trouble) = on_air.radio.confirm() {
                return trouble;
            }
        }
    };
    let sent = match select(sent, ok(keys)).await {
        Either::First(trouble) => digit(Err(trouble)),
        Either::Second(()) => WENT_ON,
    };
    timed(|| drop(on_air));
    Ok(sent)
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
