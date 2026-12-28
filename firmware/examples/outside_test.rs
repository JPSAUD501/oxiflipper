// SPDX-License-Identifier: GPL-3.0-only

//! The radio of a job with a CC1101 on the header, through its states and through all that can be wrong with it.
//! scripts/outside-test/run.py runs it in the emulator, and is who plugs the module in and pulls it out.
//!
//! Each step waits for a key: Right goes on, or Left at the first one for a module that is selected with pin 7. Nothing is
//! sent before OK, and what comes after that OK sends again only after another one.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{convert::Infallible, sync::atomic::AtomicU32};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::{join::join, select::select};
use embassy_stm32::{
    interrupt,
    interrupt::InterruptExt,
    pac::{
        GPIOA, GPIOB, GPIOC,
        gpio::vals::{Moder, Odr, Pupdr},
    },
};
use embassy_time::Timer;
use oxiflipper_cc1101::{Identity, Law, Switches, Trouble};
use oxiflipper_design::Key;
use oxiflipper_header::Why;
use oxiflipper_parts::{identity, keys::Contacts};
use oxiflipper_ports::{
    Antenna, Barred, Copies, Heard, Limits, Listening, Permit, Radio, Sender, Stop, Tuning, Unsent, Untuned, Used,
};
use oxiflipper_signal::{Carrier, Level, Pulse};
use oxiflipper_subghz::{Preset, SILENCE};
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
#[path = "../src/ports"]
mod ports {
    pub mod radio;
}
#[path = "../src/platform"]
mod platform {
    pub mod region;
}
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

use board::Board;
use header::owner::Ask;
use keys::Keys;
use platform::region;
use ports::radio::{
    SubGhz,
    half::Half,
    wire::{DataWire, Outlets},
};
use radios::{
    outside::{Problem, Select, Socket, open},
    spi::Wires,
    subghz::inside,
};
use report::Findings;
use shared::Shared;
use signals::{Comparator, Dma, Lane, Rings};

const REMOTE: u32 = 433_940_000;
/// What run.py puts on the air there, in microseconds.
const HEARD: [i32; 7] = [500, -1000, 1500, -500, 300, -700, 2000];
/// From the phone's app: Brazil, 1 percent of an hour around the remote.
const FILE: [u8; 22] = [
    0x0A, 0x02, b'B', b'R', 0x12, 0x10, 0x08, 0x90, 0xA3, 0xBF, 0xCE, 0x01, 0x10, 0xF0, 0xBC, 0xA9, 0xCF, 0x01, 0x18,
    0x0A, 0x20, 0x01,
];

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

fn at(hertz: u32, from: Antenna) -> Tuning<'static> {
    static AM650: Preset = Preset::Am650;
    Tuning { hertz, registers: AM650.registers().bytes(), from, is_isolated: false, copies: Copies::default() }
}

const MODULE: Antenna = Antenna::Outside;

/// What each job here has.
struct Jobs<'a> {
    shared: &'static Shared,
    select: Select,
    rings: Rings<'static>,
    law: &'a Law,
}

impl Jobs<'_> {
    /// One job, with both radios and with what became of the module.
    async fn run<T>(&mut self, job: impl AsyncFnOnce(&mut dyn Radio, Result<Identity, Problem>) -> T) -> T {
        let Self { shared, select, rings, law } = self;
        let bench = &mut *shared.bench.take().await;
        let loan = defmt::unwrap!(Ask::new("trial", select.pins()).lend().ok()).await;
        let loan = defmt::unwrap!(loan.ok());
        let mut pins = defmt::unwrap!(Socket::of(&loan, *select).ok());
        let mut supply = shared.supply.take().await;

        let wires = Wires {
            spi: bench.spi.reborrow(),
            clock: bench.spi_clock.reborrow(),
            input: bench.spi_in.reborrow(),
            output: bench.spi_out.reborrow(),
        };
        let (bus, other_bus) = wires.for_both(pins.bus.wires());
        let (module, found) = open(other_bus, &mut pins.select, pins.data.pin(), &mut supply).await;
        let comparator = Comparator::on_header(bench.rfid_comparator.reborrow()).await;
        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: rings.reborrow(),
        });
        let outside = (pins.data.pin(), &comparator);
        let outlets = Outlets::default();
        let (wire, other_wire) =
            DataWire::both(bench.timer_2.reborrow(), bench.subghz_data.reborrow(), outside, &lane, &outlets);
        let mut inside =
            Half::new("inside", inside(bus, &mut bench.subghz_select, &mut bench.subghz_antenna), wire, law);
        let mut outside = Half::new("outside", module, other_wire, law);
        job(&mut SubGhz::new(&mut inside, Some(&mut outside), law), found).await
    }

    /// What there is to say about the module, and nothing else.
    async fn look(&mut self) -> Result<Identity, Problem> {
        self.run(async |_, found| found).await
    }
}

#[embassy_executor::task]
async fn try_all(shared: &'static Shared, factory: Option<identity::Region>, wires: keys::Wires) {
    let mut found = Findings;
    let memory: Option<&'static mut _> = cortex_m::singleton!(
        : [[AtomicU32; 512]; 2] = [const { [const { AtomicU32::new(0) }; 512] }; 2]
    );
    let mut keys = Keys::new(wires);
    let law = &region::law(factory);
    found.is("the file of the phone is one", law.follow(Some(&FILE)).is_ok());

    found.is("it waits with nothing on the pins", true);
    let way = match press(&mut keys, &[Key::Right, Key::Left]).await {
        Key::Left => Select::Pin7,
        _ => Select::Pin4 { has_amplifier: true },
    };
    let jobs = &mut Jobs { shared, select: way, rings: Rings::new(defmt::unwrap!(memory)), law };
    jobs.run(async |radio, problem| {
        found.is("nobody is there", problem == Err(Problem::Chip(Trouble::Absent)) && !radio.has_module());
        found.is("none is made up", radio.tune(&at(REMOTE, MODULE)) == Err(Untuned::NoModule));
        found.is("the one inside does it", radio.tune(&at(REMOTE, Antenna::Automatic)) == Ok(Used::Inside));
    })
    .await;
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits with something else there", true);
    press(&mut keys, &[Key::Right]).await;
    found.is("it is something else", matches!(jobs.look().await, Err(Problem::Chip(Trouble::Stranger { .. }))));
    found.is("no pin is left driven", is_at_rest());

    jobs.run(async |radio, problem| {
        found.is(
            "it does not count",
            matches!(problem, Err(Problem::Chip(Trouble::Stranger { .. }))) && !radio.has_module(),
        );
        found.is("it waits with the module", true);
        press(&mut keys, &[Key::Right]).await;
        found.is("one that is plugged in later is found", radio.has_module());
        found.is("and tuned", radio.tune(&at(REMOTE, Antenna::Automatic)) == Ok(Used::Outside));
    })
    .await;
    found.is("no pin is left driven", is_at_rest());
    jobs.run(async |radio, module| {
        found.check("the module answers, version", module.map_or(0, |chip| chip.version.into()), 20);
        found.is("also when it is asked again", radio.has_module());
        found.is("it goes first", radio.tune(&at(REMOTE, Antenna::Automatic)) == Ok(Used::Outside));
        found.is("both take their turns", radio.tune(&at(REMOTE, Antenna::Inside)) == Ok(Used::Inside));
        found.is("in either order", radio.tune(&at(REMOTE, MODULE)) == Ok(Used::Outside));
    })
    .await;
    found.is("no pin is left driven", is_at_rest());

    let heard = jobs.run(async |radio, _| hear(radio, &mut found).await).await;
    found.is("what it hears is to the microsecond", heard == HEARD);
    found.is("no pin is left driven", is_at_rest());
    jobs.run(async |radio, _| {
        let _ = radio.tune(&at(REMOTE, MODULE));
        let (ear, meter) = radio.listen();
        let listening = Listening::new(ear, SILENCE);
        found.is("it listens", meter.strength().is_some());
        found.is("it waits for the module to go", true);
        while meter.strength().is_some() {
            Timer::after_millis(5).await;
        }
        drop(listening);
        found.is("it is gone while it listens", radio.tune(&at(REMOTE, MODULE)) == Err(Untuned::NoModule));
        found.is("the one inside goes on", radio.tune(&at(REMOTE, Antenna::Automatic)) == Ok(Used::Inside));
        found.is("it waits with the module again", true);
        press(&mut keys, &[Key::Right]).await;
        // It asks one that did not answer only now and then.
        Timer::after_millis(300).await;
        found.is("the same job finds it again", radio.tune(&at(REMOTE, Antenna::Automatic)) == Ok(Used::Outside));
    })
    .await;
    found.is("no pin is left driven", is_at_rest());

    // A job is dropped while somebody looks for the module, and one while it listens.
    select(jobs.look(), Timer::after_micros(100)).await;
    let listen = jobs.run(async |radio, _| {
        let _ = radio.tune(&at(REMOTE, MODULE));
        let (ear, _) = radio.listen();
        let _listening = Listening::new(ear, SILENCE);
        core::future::pending::<()>().await;
    });
    select(listen, Timer::after_millis(300)).await;
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits for OK", true);
    press(&mut keys, &[Key::Ok]).await;
    jobs.run(async |radio, _| {
        const ELSEWHERE: u32 = 315_000_000;
        found.is("it says where it may not send", radio.may_send(ELSEWHERE, Limits::Region) == Err(Barred::Region));
        found.is("and does not", send(radio, ELSEWHERE, &mut ten()).await == Err(Unsent::Late));
        found.is("it sends inside", send(radio, REMOTE, &mut ten()).await == Ok(()));
    })
    .await;
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits for OK again", true);
    press(&mut keys, &[Key::Ok]).await;
    jobs.run(async |radio, _| {
        let look = async {
            Timer::after_millis(100).await;
            // Of an amplifier, or the select of a module on pin 7 that nobody talks to now.
            found.is("pin 7 is high while it sends", GPIOC.odr().read().odr(3) == Odr::High);
            found.is("and pin 4 is high", GPIOA.odr().read().odr(4) == Odr::High);
        };
        let (sent, ()) = join(send(radio, REMOTE, &mut endless()), look).await;
        found.is("the time ends in the middle of a signal", sent == Err(Unsent::Late));
        let _ = radio.tune(&at(REMOTE, Antenna::Inside));
        let barred = radio.may_send(REMOTE, Limits::Region);
        found.is("the chip inside has none left either", matches!(barred, Err(Barred::TimeUp { minutes: 1..=65 })));
        found.is("and does not send", play(radio, REMOTE, &mut ten()).await == Err(Unsent::Late));
    })
    .await;

    found.is("it waits for the last OK", true);
    press(&mut keys, &[Key::Ok]).await;
    // Only so that the time does not end first. A person has to have turned it on.
    law.switch(Switches { beyond: true, ..Switches::default() });
    jobs.run(async |radio, _| {
        let _ = radio.may_send(REMOTE, Limits::Beyond);
        let go = async {
            Timer::after_millis(100).await;
            found.is("it waits for the module to go", true);
        };
        let (sent, ()) = join(send(radio, REMOTE, &mut endless()), go).await;
        let there = radio.tune(&at(REMOTE, MODULE));
        found.is("the signal ends", sent == Err(Unsent::Late));
        found.is("because it is gone", there == Err(Untuned::NoModule));
    })
    .await;
    found.is("no pin is left driven", is_at_rest());

    found.is("it waits with 5 V that break down", true);
    press(&mut keys, &[Key::Right]).await;
    let failed = jobs.look().await;
    found.is("nobody is there, for want of 5 V", failed == Err(Problem::NoFiveVolts(Why::TooMuchCurrent)));
    found.is("no pin is left driven", is_at_rest());
    found.is("it waits with one that needs no 5 V", true);
    press(&mut keys, &[Key::Right]).await;
    found.is("it answers without them", jobs.look().await.is_ok());
    found.is("no pin is left driven", is_at_rest());
    found.is("nobody wants 5 V any more", header::five_volts::is_done());
    found.end();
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

/// The first pulses after a silence, with the low ones below zero.
async fn hear(radio: &mut dyn Radio, found: &mut Findings) -> [i32; 7] {
    let _ = radio.tune(&at(REMOTE, MODULE));
    let (ear, _) = radio.listen();
    let mut listening = Listening::new(ear, SILENCE);
    found.is("it waits for a signal", true);
    let mut heard = [0; 7];
    let mut count = 0;
    let mut pulses = [Pulse::low(0); 8];
    while count < heard.len() {
        let Heard::Pulses(there) = listening.hear(&mut pulses).await else { continue };
        for pulse in &pulses[..there] {
            let length = pulse.length() as i32;
            let length = if pulse.level() == Level::High { length } else { -length };
            if count < heard.len() && (count > 0 || length > 0) {
                heard[count] = length;
                count += 1;
            }
        }
    }
    heard
}

/// Somebody pressed OK.
struct Pressed;

impl Permit for Pressed {}

fn ten() -> impl Iterator<Item = Pulse> {
    (1..=10).map(|step| Pulse::new(if step % 2 == 1 { Level::High } else { Level::Low }, step * 100))
}

/// It goes on until somebody or something ends it.
fn endless() -> impl Iterator<Item = Pulse> {
    [Pulse::high(100), Pulse::low(1_000_000)].into_iter().cycle()
}

/// With the module.
async fn send(
    radio: &mut dyn Radio,
    hertz: u32,
    pulses: &mut impl Iterator<Item = Pulse>,
) -> Result<(), Unsent<Infallible>> {
    let _ = radio.tune(&at(hertz, MODULE));
    play(radio, hertz, pulses).await
}

/// With the radio that was tuned last.
async fn play(
    radio: &mut dyn Radio,
    hertz: u32,
    pulses: &mut impl Iterator<Item = Pulse>,
) -> Result<(), Unsent<Infallible>> {
    let carrier = Carrier { frequency: hertz, duty: 1_000_000 };
    Sender::new(radio.emitter(), &Pressed, &Stop::new()).play(carrier, pulses).await
}
