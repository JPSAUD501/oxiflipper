// SPDX-License-Identifier: GPL-3.0-only

//! A CC1101 on the header, through its states and through all that can be wrong with it. scripts/outside-test/run.py runs
//! it in the emulator, and is who plugs the module in and pulls it out.
//!
//! Each step waits for a key: Right goes on, or Left at the first one for a module that is selected with pin 7. Nothing is
//! sent before OK, and what comes after that OK sends again only after another one.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::sync::atomic::AtomicU32;

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::select;
use embassy_stm32::{
    interrupt,
    interrupt::InterruptExt,
    pac::{
        GPIOA, GPIOB, GPIOC,
        gpio::vals::{Moder, Odr, Pupdr},
    },
};
use embassy_time::Timer;
use oxiflipper_cc1101::{Airtime, Failed, Frequency, Identity, Place, Preset, Radio, Range, Refusal, Rules, Trouble};
use oxiflipper_design::Key;
use oxiflipper_edges::Heard;
use oxiflipper_header::Why;
use oxiflipper_parts::{identity, keys::Contacts};
use oxiflipper_signal::{Level, Pulse};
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
    outside::{Outside, Parts, Problem, Select, open},
    subghz::{Wires, airtime, inside, region},
};
use report::Findings;
use shared::{HeaderPins, Shared, Supply};
use signals::{
    Dma, Rings,
    subghz::{Air, Standby},
};
use turns::Turn;

const REMOTE: u32 = 433_940_000;
/// What run.py puts on the air there, in microseconds.
const HEARD: [i32; 7] = [500, -1000, 1500, -500, 300, -700, 2000];
/// From the phone's app: Brazil, 1 percent of an hour around the remote.
const FILE: [u8; 22] = [
    0x0A, 0x02, b'B', b'R', 0x12, 0x10, 0x08, 0x90, 0xA3, 0xBF, 0xCE, 0x01, 0x10, 0xF0, 0xBC, 0xA9, 0xCF, 0x01, 0x18,
    0x0A, 0x20, 0x01,
];
/// In seconds.
const SHARE: u64 = 36;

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
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(try_all(shared, board.identity.region, board.keys)));
    loop {
        asm::wfi();
    }
}

fn at(hertz: u32) -> Frequency {
    defmt::unwrap!(Frequency::new(hertz))
}

type Memory = [[AtomicU32; 64]; 2];

/// What a job with a module has.
struct Job<'t> {
    bench: Turn<'t, Bench>,
    pins: Turn<'t, HeaderPins>,
    supply: Turn<'t, Supply>,
}

impl<'t> Job<'t> {
    async fn new(shared: &'t Shared) -> Self {
        Self { bench: shared.bench.take().await, pins: shared.header.take().await, supply: shared.supply.take().await }
    }
}

/// By their fields, because B2 and the timer go to somebody else.
macro_rules! module {
    ($bench:expr, $pins:expr, $supply:expr, $select:expr) => {
        open(
            Parts {
                spi: $bench.spi.reborrow(),
                a7: $pins.a7.reborrow(),
                a6: $pins.a6.reborrow(),
                a4: $pins.a4.reborrow(),
                b3: $pins.b3.reborrow(),
                c3: $pins.c3.reborrow(),
                supply: &mut *$supply,
            },
            $pins.b2.reborrow(),
            $select,
        )
        .await
    };
}

#[embassy_executor::task]
async fn try_all(shared: &'static Shared, factory: Option<identity::Region>, wires: keys::Wires) {
    let mut found = Findings;
    let memory = cortex_m::singleton!(: Memory = [const { [const { AtomicU32::new(0) }; 64] }; 2]);
    let rings = &mut Rings::new(defmt::unwrap!(memory));
    let mut keys = Keys::new(wires);
    let airtime = airtime();
    let region = region(factory, Some(&FILE));
    let rules = Rules { range: Range::Usual, place: Place::of(region.as_ref()) };

    found.is("it waits with nothing on the pins", true);
    let select = match press(&mut keys, &[Key::Right, Key::Left]).await {
        Key::Left => Select::Pin7,
        _ => Select::Pin4 { has_amplifier: true },
    };
    found.is("nobody is there", look(shared, select).await == Err(Problem::Chip(Trouble::Absent)));
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits with something else there", true);
    press(&mut keys, &[Key::Right]).await;
    found.is("it is something else", look(shared, select).await == Err(Problem::Chip(Trouble::Stranger)));
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits with the module", true);
    press(&mut keys, &[Key::Right]).await;
    let version = look(shared, select).await.map_or(0, |chip| chip.version.into());
    found.check("the module answers, version", version, 20);
    found.is("no pin is left driven", is_at_rest());

    let heard = hear(shared, select, rings, &mut found).await;
    found.is("what it hears is to the microsecond", heard == Ok(HEARD));
    found.is("no pin is left driven", is_at_rest());
    let trouble = lose(shared, select, &mut found).await;
    found.is("it is gone while it listens", trouble == Problem::Chip(Trouble::Absent));
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits with the module again", true);
    press(&mut keys, &[Key::Right]).await;
    // The job is dropped while the chip listens, and while somebody looks for it.
    select_listen(shared, select).await;
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits for OK", true);
    press(&mut keys, &[Key::Ok]).await;
    let refused = send(shared, select, rings, 315_000_000, &rules, &airtime, Then::Stop, &mut found).await;
    found.is(
        "it does not send outside the bands",
        refused == Err(Problem::Chip(Trouble::Refused(Refusal::OutsideBands))),
    );
    let sent = send(shared, select, rings, REMOTE, &rules, &airtime, Then::Stop, &mut found).await;
    found.is("it sends inside", sent.is_ok());
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits for OK again", true);
    press(&mut keys, &[Key::Ok]).await;
    let ended = send(shared, select, rings, REMOTE, &rules, &airtime, Then::Rest(SHARE), &mut found).await;
    found.is(
        "the time ends in the middle of a signal",
        matches!(ended, Err(Problem::Chip(trouble)) if is_time_up(trouble)),
    );
    found.is("and the chip inside has none left either", is_time_up(send_inside(shared, &rules, &airtime).await));

    found.is("it waits for the last OK", true);
    press(&mut keys, &[Key::Ok]).await;
    // Only so that the time does not end first.
    let free = Rules { range: Range::Usual, place: Place::Ignored };
    let lost = send(shared, select, rings, REMOTE, &free, &airtime, Then::Lose, &mut found).await;
    found.is("it is gone while it sends", lost == Err(Problem::Chip(Trouble::Absent)));
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits with 5 V that break down", true);
    press(&mut keys, &[Key::Right]).await;
    let failed = look(shared, select).await;
    found.is("nobody is there, for want of 5 V", failed == Err(Problem::NoFiveVolts(Why::TooMuchCurrent)));
    found.is("no pin is left driven", is_at_rest());
    found.is("it waits with one that needs no 5 V", true);
    press(&mut keys, &[Key::Right]).await;
    found.is("it answers without them", look(shared, select).await.is_ok());
    found.is("no pin is left driven", is_at_rest());
    found.is("nobody wants 5 V any more", header::five_volts::is_done());
    found.end();
}

const fn is_time_up(trouble: Trouble) -> bool {
    matches!(trouble, Trouble::Refused(Refusal::TimeUp { minutes: 60..=65 }))
}

/// Every pin that a module is on is an input or analog, and has no pull.
fn is_at_rest() -> bool {
    [(GPIOA, 7), (GPIOA, 6), (GPIOA, 4), (GPIOB, 3), (GPIOB, 2), (GPIOC, 3)].into_iter().all(|(port, pin)| {
        matches!(port.moder().read().moder(pin), Moder::Input | Moder::Analog)
            && port.pupdr().read().pupdr(pin) == Pupdr::Floating
    })
}

async fn press(keys: &mut Keys, wanted: &[Key]) -> Key {
    // The one before can still be down, and it is not an answer to this.
    while keys.closed() != 0 {
        Timer::after_millis(5).await;
    }
    let mut contacts = Contacts::default();
    loop {
        if contacts.is_at_rest() {
            keys.close().await;
        } else {
            Timer::after_millis(5).await;
        }
        if let Some((key, true)) = contacts.read(keys.closed())
            && wanted.contains(&key)
        {
            return key;
        }
    }
}

fn problem(failed: Failed<Outside<'_>>) -> Problem {
    Problem::of(failed.trouble)
}

async fn look(shared: &Shared, select: Select) -> Result<Identity, Problem> {
    let Job { mut bench, mut pins, mut supply } = Job::new(shared).await;
    let (bench, pins, supply) = (&mut *bench, &mut *pins, &mut *supply);
    let (_radio, identity) = module!(bench, pins, supply, select)?;
    Ok(identity)
}

async fn hear(
    shared: &Shared,
    select: Select,
    rings: &mut Rings<'_>,
    found: &mut Findings,
) -> Result<[i32; 7], Problem> {
    let Job { mut bench, mut pins, mut supply } = Job::new(shared).await;
    let (bench, pins, supply) = (&mut *bench, &mut *pins, &mut *supply);
    let (radio, _) = module!(bench, pins, supply, select)?;
    let tuned = radio.tune(&Preset::AM650, at(REMOTE)).map_err(problem)?;
    let mut receiving = tuned.receive().map_err(problem)?;
    let dma = Dma {
        first: bench.dma2_channel_1.reborrow(),
        second: bench.dma2_channel_2.reborrow(),
        rings: rings.reborrow(),
    };
    let comparator = bench.rfid_comparator.reborrow();
    let mut air = Air::on_header(bench.timer_2.reborrow(), dma, comparator, pins.b2.reborrow()).await;
    found.is("it waits for a signal", true);
    let mut heard = [0; 7];
    let mut count = 0;
    while count < heard.len() {
        let Heard::Pulse(pulse) = air.hear().await else { continue };
        let length = pulse.length() as i32;
        let length = if pulse.level() == Level::High { length } else { -length };
        if count > 0 || length > 0 {
            heard[count] = length;
            count += 1;
        }
    }
    drop(air);
    receiving.strength().map_err(Problem::of)?;
    Ok(heard)
}

/// Listens until the module is gone.
async fn lose(shared: &Shared, select: Select, found: &mut Findings) -> Problem {
    let Job { mut bench, mut pins, mut supply } = Job::new(shared).await;
    let (bench, pins, supply) = (&mut *bench, &mut *pins, &mut *supply);
    let radio = match module!(bench, pins, supply, select) {
        Ok((radio, _)) => radio,
        Err(problem) => return problem,
    };
    let receiving = radio.tune(&Preset::AM650, at(REMOTE)).and_then(|tuned| tuned.receive());
    let mut receiving = match receiving {
        Ok(receiving) => receiving,
        Err(failed) => return problem(failed),
    };
    found.is("it waits for the module to go", true);
    loop {
        if let Err(trouble) = receiving.confirm() {
            return Problem::of(trouble);
        }
        Timer::after_millis(5).await;
    }
}

/// Drops a job while it looks for the module, and one that listens.
async fn select_listen(shared: &Shared, how: Select) {
    select(look(shared, how), Timer::after_micros(100)).await;
    let listen = async {
        let Job { mut bench, mut pins, mut supply } = Job::new(shared).await;
        let (bench, pins, supply) = (&mut *bench, &mut *pins, &mut *supply);
        if let Ok((radio, _)) = module!(bench, pins, supply, how) {
            let _receiving = radio.tune(&Preset::AM650, at(REMOTE)).and_then(|tuned| tuned.receive());
            core::future::pending::<()>().await;
        }
    };
    select(listen, Timer::after_millis(300)).await;
}

/// What to do after the pulses, while the chip is still on the air.
#[derive(Clone, Copy)]
enum Then {
    Stop,
    /// A silence of so many seconds that belongs to the signal.
    Rest(u64),
    /// Until the module is gone.
    Lose,
}

/// Ten pulses.
#[expect(clippy::too_many_arguments, reason = "what a job has comes from its caller")]
async fn send(
    shared: &Shared,
    select: Select,
    rings: &mut Rings<'_>,
    hertz: u32,
    rules: &Rules<'_>,
    airtime: &Airtime,
    then: Then,
    found: &mut Findings,
) -> Result<(), Problem> {
    let Job { mut bench, mut pins, mut supply } = Job::new(shared).await;
    let (bench, pins, supply) = (&mut *bench, &mut *pins, &mut *supply);
    let (radio, _) = module!(bench, pins, supply, select)?;
    let dma = Dma {
        first: bench.dma2_channel_1.reborrow(),
        second: bench.dma2_channel_2.reborrow(),
        rings: rings.reborrow(),
    };
    let standby = Standby::on_header(bench.timer_2.reborrow(), dma, pins.b2.reborrow());
    let sending = radio.tune(&Preset::AM650, at(hertz)).and_then(|tuned| tuned.send(rules, airtime));
    let mut sender = standby.start(sending.map_err(problem)?);
    let mut pulses = (1..=10).map(|step| Pulse::new(if step % 2 == 1 { Level::High } else { Level::Low }, step * 100));
    sender.send(&mut pulses).await.map_err(|_| Problem::Chip(Trouble::DataPin))?;
    match then {
        Then::Stop => {
            // Of an amplifier, or the select of a module on pin 7 that nobody talks to now.
            found.is("pin 7 is high while it sends", GPIOC.odr().read().odr(3) == Odr::High);
            found.is("and pin 4 is high", GPIOA.odr().read().odr(4) == Odr::High);
        }
        Then::Rest(seconds) => Timer::after_secs(seconds).await,
        Then::Lose => {
            found.is("it waits for the module to go", true);
            while sender.on_air().confirm().is_ok() {
                Timer::after_millis(5).await;
            }
        }
    }
    sender.on_air().confirm().map_err(Problem::of)
}

async fn send_inside(shared: &Shared, rules: &Rules<'_>, airtime: &Airtime) -> Trouble {
    let mut turn = shared.bench.take().await;
    let bench = &mut *turn;
    let wires = Wires {
        spi: bench.spi.reborrow(),
        clock: bench.spi_clock.reborrow(),
        input: bench.spi_in.reborrow(),
        output: bench.spi_out.reborrow(),
    };
    let radio: Radio<_> = inside(wires, &mut bench.subghz_select, &mut bench.subghz_antenna);
    let sending = radio.tune(&Preset::AM650, at(REMOTE)).and_then(|tuned| tuned.send(rules, airtime));
    sending.err().map_or(Trouble::Stuck, |failed| failed.trouble)
}
