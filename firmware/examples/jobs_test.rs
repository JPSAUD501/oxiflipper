// SPDX-License-Identifier: GPL-3.0-only

//! The whole firmware with a made-up area in the place of the real ones, to put on trial what no area of today does: a job
//! that somebody opens, that says something, and that Back stops, on the real radios and beside every task.
//! scripts/jobs-test/run.py runs it in the emulator and plays the person.
//!
//! It listens and never sends. Two of the rows break the firmware on purpose, with a radio on.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    hint::black_box,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use defmt_rtt as _;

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
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/crash.rs"]
mod crash;
#[path = "../src/curve/mod.rs"]
mod curve;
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
#[path = "../src/interface.rs"]
mod interface;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../../crates/foreman/tests/device/made_up.rs"]
mod made_up;
#[path = "../src/piece.rs"]
mod piece;
#[path = "../src/placed.rs"]
#[expect(dead_code, reason = "no job wants the cable here")]
mod placed;
#[path = "../src/platform/mod.rs"]
mod platform;
#[path = "../src/ports/mod.rs"]
mod ports;
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
#[path = "../src/random.rs"]
mod random;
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
#[path = "../src/start.rs"]
mod start;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/tasks.rs"]
mod tasks;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/trial.rs"]
mod trial;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/voice.rs"]
mod voice;
#[path = "../src/wait_room.rs"]
mod wait_room;
#[path = "../src/watch.rs"]
mod watch;

mod made {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How many jobs began.
    began: AtomicU32,
    /// How many had their end, in whatever way.
    ended: AtomicU32,
    /// How many things the job said that the screen has room for.
    said: AtomicU32,
    /// How loud the device is.
    volume: AtomicU32,
    /// Whether the battery is being charged.
    charges: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi trial of job",
    began: AtomicU32::new(0),
    ended: AtomicU32::new(0),
    said: AtomicU32::new(0),
    volume: AtomicU32::new(u32::MAX),
    charges: AtomicU32::new(0),
};

#[cortex_m_rt::entry]
fn main() -> ! {
    // Nothing here reads it whole, and the compiler would take it apart and leave out the mark.
    black_box(&REPORT);
    let mut core = start::start();
    loop {
        REPORT.volume.store(light::comfort().volume.into(), Relaxed);
        let does = power::known().battery.map(|(_, does)| does);
        REPORT.charges.store((does == Some(oxiflipper_services::battery::Use::Charging)).into(), Relaxed);
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}

/// In the place of `src/areas.rs`.
mod areas {
    use core::sync::atomic::Ordering::Relaxed;

    use embassy_time::Timer;
    use oxiflipper_app::Tell;
    use oxiflipper_cc1101::{Frequency, Preset, Station};
    use oxiflipper_protocol::oxi::ProblemCode;
    use oxiflipper_ui::{Ending, Order, Shapes};

    use crate::{
        REPORT,
        arena::Arena,
        bench::Bench,
        header::serial::Which,
        made_up::{
            System,
            jobs::{Found, Trial, Work as Job},
        },
        placed::Placed,
        ports::given::Given,
        radios::{
            nfc::{Clock, Parts, nfc},
            spi::Wires,
            subghz::inside,
        },
        rooms::Rooms,
        slips::Work,
    };

    pub use crate::made_up::Areas;

    pub type App = System<Rooms>;

    pub const FACTS: usize = Shapes::FACTS;
    pub const SIDES: usize = 0;

    pub type Running<'f> = oxiflipper_foreman::Running<'f, Areas, Rooms, FACTS>;

    const REMOTE: u32 = 433_920_000;

    /// Nobody chooses a port here.
    pub fn waits_for_modules_on(_: &App) -> Option<Which> {
        None
    }

    pub async fn work(running: &Running<'_>, order: &Order<Work>, given: &mut Given) -> Ending {
        let Some(job) = order.work.look::<Trial>() else { return Ending::Failed(ProblemCode::Unsupported) };
        REPORT.began.fetch_add(1, Relaxed);
        let _over = Over;
        let telling = order.work.telling::<Trial>(running.tell());
        let tell = Tell::new(&telling);
        if *job == Job::Fail {
            return Ending::Failed(ProblemCode::Unsupported);
        }
        // In the arena, as what the jobs of an area keep. Here it would take of the stack, for good.
        let done = Arena::shared().and_then(|arena| {
            Placed::new(arena, || {
                running.stop().race(async || {
                    let mut bench = given.shared.bench.take().await;
                    match job {
                        Job::ReadCards | Job::BreakReading => read(&tell, &mut bench, *job == Job::BreakReading).await,
                        _ => listen(&tell, &mut bench, *job == Job::BreakListening).await,
                    }
                })
            })
        });
        let Some(done) = done else { return Ending::Failed(ProblemCode::TooManyOpen) };
        done.await.unwrap_or(Ending::Stopped)
    }

    /// Counts the end of a job, also of one that is dropped halfway.
    struct Over;

    impl Drop for Over {
        fn drop(&mut self) {
            REPORT.ended.fetch_add(1, Relaxed);
        }
    }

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

    async fn listen(tell: &Tell<'_, Found>, bench: &mut Bench, breaks: bool) -> Ending {
        let Some(frequency) = Frequency::new(REMOTE) else { return Ending::Failed(ProblemCode::Unsupported) };
        let mut radio = inside(wires!(bench).for_subghz(), &mut bench.subghz_select, &mut bench.subghz_antenna);
        let here = Station { isolated: true, ..Station::new(Preset::AM650, frequency) };
        if radio.tune(&here).and_then(|()| radio.listen()).is_err() {
            return Ending::Failed(ProblemCode::Failed);
        }
        go_on(tell, breaks).await
    }

    /// Looks for the field of a reader, and makes none.
    async fn read(tell: &Tell<'_, Found>, bench: &mut Bench, breaks: bool) -> Ending {
        let mut radio = nfc(
            Parts {
                wires: wires!(bench),
                select: &mut bench.nfc_select,
                interrupt: bench.nfc_or_rfid.reborrow(),
                line: bench.line_2.reborrow(),
                line_interrupt: &mut bench.line_2_interrupt,
                rise: &bench.line_2_rise,
            },
            Clock::new(),
        );
        let Ok(_watching) = radio.watch().await else { return Ending::Failed(ProblemCode::Failed) };
        go_on(tell, breaks).await
    }

    /// Says ten times a second that it is there, which waits when nobody listens.
    async fn go_on(tell: &Tell<'_, Found>, breaks: bool) -> ! {
        let mut count = 0;
        loop {
            Timer::after_millis(100).await;
            count += 1;
            tell.fact(Found(count)).await;
            REPORT.said.fetch_add(1, Relaxed);
            assert!(!breaks || count < 10, "this one was asked for");
        }
    }
}
