// SPDX-License-Identifier: GPL-3.0-only

//! Who has the pins of the header, as the job in front sees it: the ports for the pins and for the power, beside another
//! job, a radio, and a module. TX and RX say what to do, one line for each thing, and what a line starts goes on after it.
//! scripts/header-owner-test/run.py puts them on trial with it, in the emulator.

#![no_std]
#![no_main]

use core::{cell::RefCell, fmt::Write, future::poll_fn, sync::atomic::AtomicU32};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::{Either3, select, select3};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Duration, Timer, with_timeout};
use oxiflipper_header::{Line, Pin as Wired, Seen};
use oxiflipper_ports::{Drives, Pin, PinSet, Pins, Power, Pull, Taken};
use panic_probe as _;

#[path = "../src/arena.rs"]
#[allow(dead_code, reason = "no app is open here")]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/bluetooth.rs"]
#[allow(dead_code, reason = "the board has it")]
mod bluetooth;
#[path = "../src/board.rs"]
#[allow(dead_code, reason = "this takes only some of it")]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/calendar.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod calendar;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/display.rs"]
#[allow(dead_code, reason = "the board has its wires")]
mod display;
#[path = "../src/feedback.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod feedback;
#[path = "../src/flash.rs"]
#[allow(dead_code, reason = "the board has it")]
mod flash;
#[path = "../src/gauge.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/keys.rs"]
#[allow(dead_code, reason = "the board has its wires")]
mod keys;
#[path = "../src/light.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod light;
#[path = "../src/log.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod log;
#[path = "../src/ports"]
mod ports {
    pub mod pins;
    pub mod power;
}
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/power.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod power;
#[path = "../src/random.rs"]
#[allow(dead_code, reason = "the board has it")]
mod random;
#[path = "../src/restart.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod restart;
#[path = "../src/second_core.rs"]
#[allow(dead_code, reason = "the board has it")]
mod second_core;
#[path = "../src/secrets.rs"]
#[allow(dead_code, reason = "the board has it")]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod shared;
#[path = "../src/signals/mod.rs"]
#[allow(dead_code, reason = "this needs only one of them")]
mod signals;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod sleep;
#[path = "../src/speaker.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod speaker;
#[path = "../src/strip.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod urgent;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

use arena::Arena;
use header::{
    five_volts, modules,
    owner::{Ask, Brings, Loan, Lost, Parts},
    serial::{Came, Port, Ways, Which, Wiring},
};
use ports::{pins, power::Given};
use shared::Shared;
use signals::{Dma, Rings, infrared};

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let board = board::Board::take();
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    arena.share();
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(modules::run(Which::Lpuart, shared)));
    modules::listen(Some(Which::Lpuart));
    tasks.spawn(defmt::unwrap!(front(shared)));
    loop {
        asm::wfi();
    }
}

type Text = heapless::String<160>;

/// Another job, which has pins until it is told to go, and says how that was.
struct Other {
    loan: RefCell<Option<Loan>>,
    why: RefCell<Option<Lost>>,
}

impl Other {
    async fn keep(&self) {
        poll_fn(|context| {
            let mut loan = self.loan.borrow_mut();
            if let core::task::Poll::Ready(why) =
                loan.as_ref().map_or(core::task::Poll::Pending, |loan| loan.look(Some(context.waker())))
            {
                *loan = None;
                *self.why.borrow_mut() = Some(why);
            }
            core::task::Poll::Pending
        })
        .await
    }
}

#[embassy_executor::task]
async fn front(shared: &'static Shared) {
    let console = defmt::unwrap!(Ask::new("console", Parts::SERIAL).lend().ok());
    let console = defmt::unwrap!(console.await.ok());
    let mut port = defmt::unwrap!(Port::new(&console, Which::Usart, Line::at(115_200), Wiring::plain(Ways::Both)).ok());
    let mut text = Text::new();
    let other = Other { loan: RefCell::new(None), why: RefCell::new(None) };
    // First without the bench, as a job that needs no radio, and then with it. The line `bench` ends one, as a person who
    // leaves an area does.
    loop {
        for has_bench in [false, true] {
            let mut bench = None;
            let mut speaker = None;
            if has_bench {
                bench = Some(shared.bench.take().await);
                speaker = Some(shared.speaker.take().await);
            }
            let brings = bench.as_mut().zip(speaker.as_mut());
            let brings = brings.map(|(bench, speaker)| Brings::bench(bench).and(Brings::speaker(speaker)));
            let kept = pins::Kept::new("front", brings);
            let (mut person, mut guest) = (Given::to_person(shared), None);
            let work = async {
                loop {
                    let line = next(&mut port, &mut text).await;
                    if line.starts_with("bench") {
                        port.send(b"ok\n").await;
                        return;
                    }
                    let mut answer = answer(shared, &line, &kept, &mut person, &mut guest, &other).await;
                    _ = answer.push('\n');
                    port.send(answer.as_bytes()).await;
                }
            };
            match select3(work, kept.keep(), other.keep()).await {
                Either3::First(()) | Either3::Second(()) | Either3::Third(()) => {}
            }
        }
    }
}

async fn next(port: &mut Port<'_>, text: &mut Text) -> Text {
    loop {
        let mut byte = [0];
        match port.hear(&mut byte).await {
            Came::Bytes(_) if byte == *b"\n" => return core::mem::take(text),
            Came::Bytes(_) => _ = text.push(byte[0].into()),
            Came::Quiet => {}
            Came::Late(_) | Came::Wrong(_) => text.clear(),
        }
    }
}

fn number(word: Option<&str>) -> u32 {
    word.and_then(|word| word.parse().ok()).unwrap_or(0)
}

fn say_taken(what: Result<(), Taken>) -> Text {
    let mut text = Text::new();
    _ = match what {
        Ok(()) => write!(text, "ok"),
        Err(taken) => write!(text, "taken by {:?}", taken.by.as_str()),
    };
    text
}

/// What one line asks for. The pins are by their numbers, and what is not a number after them is for the rest.
async fn answer(
    shared: &'static Shared,
    line: &str,
    kept: &pins::Kept<'_>,
    person: &mut Given,
    guest: &mut Option<Given>,
    other: &Other,
) -> Text {
    let mut words = line.split_ascii_whitespace();
    let what = words.next().unwrap_or("");
    let takes_over = line.ends_with("over");
    let mut port = kept;
    let mut text = Text::new();
    let numbers = || line.split_ascii_whitespace().filter_map(|word| word.parse().ok());
    let one = numbers().find_map(Pin::numbered).unwrap_or(Pin::A7);
    _ = match what {
        "take" => {
            let pins = numbers().filter_map(Pin::numbered).fold(0, |all: PinSet, pin| all | pin.bit());
            return say_taken(port.take(pins, takes_over));
        }
        "rest" => {
            port.rest();
            write!(text, "ok")
        }
        "high" | "low" | "wave" => {
            let to = match what {
                "high" => Drives::High,
                "low" => Drives::Low,
                _ => Drives::Wave { hertz: number(words.nth(1)), pulse: number(words.next()) as u8 },
            };
            port.drive(one, to);
            write!(text, "ok")
        }
        "listen" => {
            let pull = match words.nth(1) {
                Some("up") => Pull::Up,
                Some("down") => Pull::Down,
                _ => Pull::None,
            };
            port.listen(one, pull);
            write!(text, "ok")
        }
        "is" => write!(text, "{}", if port.is_high(one) { "high" } else { "low" }),
        "changes" => write!(text, "{}", port.changes(one)),
        "stays" => {
            let mut stays = [0; 8];
            let count = port.stays(one, &mut stays);
            write!(text, "{:?}", &stays[..count])
        }
        // An app that waits for them in vain would never end.
        "volts" => {
            let volts = with_timeout(Duration::from_secs(1), poll_fn(|cx| port.poll_volts(cx, one))).await;
            write!(text, "{volts:?}")
        }
        "uses" => write!(text, "{:?}", UsesOf(&port)),
        "user" => write!(text, "{:?}", port.user().as_ref().map(|user| user.as_str())),

        "on" | "off" | "supply" | "guest-on" | "guest-off" | "guest-ends" | "rail-on" | "rail-off" => {
            let is_guest = what.starts_with("guest");
            let power = if is_guest { guest.get_or_insert_with(|| Given::to_guest(shared)) } else { &mut *person };
            match what {
                "on" | "guest-on" => {
                    let came = with_timeout(Duration::from_secs(3), poll_fn(|cx| power.poll_on(cx))).await;
                    write!(text, "{came:?}")
                }
                // Somebody who does not wait until they are there.
                "off" | "guest-off" => {
                    power.turn_off();
                    write!(text, "ok")
                }
                "guest-ends" => {
                    *guest = None;
                    write!(text, "ok")
                }
                "rail-on" | "rail-off" => {
                    let needs = power.needs_low_rail();
                    write!(text, "{} needs {needs}", power.set_low_rail(what == "rail-on"))
                }
                _ => {
                    let supply = power.supply();
                    let volts = poll_fn(|cx| power.poll_volts(cx)).await;
                    write!(text, "{supply:?} {volts:?} mark {}", five_volts::is_switched_on())
                }
            }
        }
        // Asks for them, and stops waiting right away.
        "hurry" => {
            _ = select(poll_fn(|cx| person.poll_on(cx)), async {}).await;
            write!(text, "ok")
        }
        // What the charger says when too much is drawn. The emulator's has nothing that can draw it.
        "short" => {
            let seen = Seen { feeds: false, has_cable: false, has_fault: true, millivolts: 3_900 };
            five_volts::look(Some(seen), None);
            five_volts::look(Some(Seen { has_fault: false, ..seen }), None);
            write!(text, "ok")
        }

        // Another job, with C1 and C0 or with any pin, and with the 5 V or without.
        "other" => {
            let parts = match numbers().next() {
                Some(15) => Parts::LOW_POWER_SERIAL,
                Some(number) => Wired::ALL
                    .into_iter()
                    .find(|pin| u32::from(pin.number()) == number)
                    .map_or(Parts::NOTHING, Parts::pin),
                None => Parts::NOTHING,
            };
            let mut ask = Ask::new("other", parts).taking_over(takes_over);
            if line.contains("fed") {
                ask = ask.fed();
            }
            *other.why.borrow_mut() = None;
            match ask.lend() {
                Err(taken) => return say_taken(Err(taken)),
                Ok(wish) => match with_timeout(Duration::from_secs(3), wish).await {
                    Ok(Ok(loan)) => {
                        let state = five_volts::state();
                        *other.loan.borrow_mut() = Some(loan);
                        write!(text, "ok {state:?}")
                    }
                    failed => write!(text, "{:?}", failed.map(|lost| lost.err())),
                },
            }
        }
        "other-ends" => {
            *other.loan.borrow_mut() = None;
            write!(text, "ok")
        }
        "lost" => match port.lost() {
            Some(taken) => return say_taken(Err(taken)),
            None => write!(text, "none"),
        },
        "other-is" => write!(text, "{} {:?}", other.loan.borrow().is_some(), other.why.borrow()),

        // A radio starts, listens and ends while the pins are as they are.
        "radio" => {
            let mut bench = shared.bench.take().await;
            let bench = &mut *bench;
            // There once, and so is this trial.
            let memory: Option<&'static mut _> = cortex_m::singleton!(
                : [[AtomicU32; 64]; 2] = [const { [const { AtomicU32::new(0) }; 64] }; 2]
            );
            let dma = Dma {
                first: bench.dma2_channel_1.reborrow(),
                second: bench.dma2_channel_2.reborrow(),
                rings: Rings::new(defmt::unwrap!(memory)),
            };
            let recorder = infrared::hear(bench.timer_2.reborrow(), dma, bench.infrared_in.reborrow(), 100_000);
            Timer::after_millis(100).await;
            drop(recorder);
            write!(text, "ok")
        }
        _ => write!(text, "what?"),
    };
    text
}

struct UsesOf<'p, 'b>(&'p &'p pins::Kept<'b>);

impl core::fmt::Debug for UsesOf<'_, '_> {
    /// The holes that are not free.
    fn fmt(&self, text: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for (place, does) in self.0.uses().into_iter().enumerate() {
            if !matches!(does, oxiflipper_ports::Use::Free | oxiflipper_ports::Use::Ground) {
                write!(text, "{}:{does:?} ", place + 1)?;
            }
        }
        Ok(())
    }
}
