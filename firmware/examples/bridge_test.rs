// SPDX-License-Identifier: GPL-3.0-only

//! The adapter from serial to USB on TX and RX, beside the command line, another job that wants its pins or its cable, and
//! a screen that takes long to draw. C1 and C0 say what to do, one line for each thing. scripts/bridge-test/run.py puts it
//! on trial with that, in the emulator, and plays both the computer and what is plugged into the pins.

#![no_std]
#![no_main]

use core::{
    cell::{Cell, RefCell},
    fmt::Write,
    future::poll_fn,
    pin::pin,
};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::{join::join, select::select};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time::{Duration, Instant, Timer, with_timeout};
use oxiflipper_header::{Line, Pin as Wired, Seen};
use oxiflipper_hid::UsbIdentity;
use oxiflipper_parts::charger::{self, ADDRESS, STATE};
use oxiflipper_ports::{
    Bridge, BridgeNews, ByteFormat, Computer, Parity, Passed, Pin, SerialBridge, StopBits, Taken, Uart,
};
use oxiflipper_usb::{By, Gone, KeyboardState, Serial};
use panic_probe as _;

#[path = "../src/arena.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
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
#[path = "../src/placed.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod placed;
#[path = "../src/platform"]
#[allow(dead_code, reason = "this needs only some of it")]
mod platform {
    pub mod cable;
}
#[path = "../src/ports"]
mod ports {
    pub mod bridge;
    #[allow(dead_code, reason = "the adapter needs only the names of the pins")]
    pub mod pins;
    #[allow(dead_code, reason = "the adapter needs only the names of the ports")]
    pub mod serial_ear;
}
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
#[allow(dead_code, reason = "this needs only some of it")]
mod urgent;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

use arena::Arena;
use header::{
    five_volts,
    owner::{Ask, Loan, Parts},
    serial::{Came, Port, Ways, Which, Wiring},
};
use placed::Placed;
use platform::cable::{Claim, CommandLine, Guest, Role, Stage, Users};
use ports::bridge::{Adapter, job::Wired as Bridges};
use shared::Shared;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();
const NAME: Option<&str> = Some("usbmom-1");

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let board = board::Board::take();
    let shared: &Shared = defmt::unwrap!(singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(begin(shared)));
    loop {
        asm::wfi();
    }
}

/// How long the screen keeps all tasks waiting for each frame.
static BUSY: CriticalSectionMutex<Duration> = CriticalSectionMutex::new(Duration::MIN);

#[embassy_executor::task]
async fn begin(shared: &'static Shared) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let users: &Users = defmt::unwrap!(singleton!(: Users = Users::new()));
    let arena: &Arena = defmt::unwrap!(singleton!(: Arena = defmt::unwrap!(Arena::take())));
    arena.share();
    let adapter: &Adapter<Echo> = defmt::unwrap!(singleton!(: Adapter<Echo> = Adapter::new(users, NAME, Echo)));
    tasks.spawn(defmt::unwrap!(platform::cable::run(users, &shared.cable, arena, &Echo)));
    tasks.spawn(defmt::unwrap!(look_for_cables(users, shared)));
    tasks.spawn(defmt::unwrap!(draw()));
    tasks.spawn(defmt::unwrap!(front(users, arena, adapter)));
}

#[embassy_executor::task]
async fn look_for_cables(users: &'static Users, shared: &'static Shared) {
    loop {
        if let Ok(state) = shared.bus.read(ADDRESS, STATE).await {
            users.plugged(charger::State::read(state).has_cable());
        }
        select(Timer::after_secs(2), users.doubted()).await;
    }
}

/// Thirty frames in a second, each as slow as the slowest one.
#[embassy_executor::task]
async fn draw() {
    loop {
        let start = Instant::now();
        let end = start + BUSY.lock(|busy| *busy);
        while Instant::now() < end {}
        Timer::at(start + Duration::from_millis(33)).await;
    }
}

/// The command line sends back what it gets.
struct Echo;

impl CommandLine for Echo {
    async fn session(&self, port: &mut Serial<'_>, guest: &Guest<'_>) {
        guest.is_called("computer.py");
        let echo = async {
            let mut packet = [0; 64];
            while let Ok(count) = port.reader.read(&mut packet).await {
                let _: Result<(), Gone> = port.writer.write(&packet[..count]).await;
            }
        };
        // It has nothing to say at the end.
        select(guest.recalled(), echo).await;
    }
}

impl Role for Echo {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let session = async |port: &mut Serial<'_>, guest: &Guest<'_>| self.session(port, guest).await;
        Placed::new(arena, || usb::command_line(stage, NAME, session))
    }
}

/// What another job wants the cable for.
struct Keys;

impl Role for Keys {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || async move {
            let identity = UsbIdentity::default();
            stage.play(&stage.room(KeyboardState::new(&identity)), pin!(stage.users.recalled())).await;
        })
    }
}

type Text = heapless::String<200>;

struct Bench {
    users: &'static Users,
    arena: &'static Arena,
    /// How much of it there is without any role.
    whole: usize,
    bridge: RefCell<Bridges>,
    /// What the job heard last of the computer, and of the bytes since it began.
    computer: Cell<Option<Computer>>,
    all: Cell<Passed>,
    pins: RefCell<Option<Loan>>,
    cable: RefCell<Option<Claim<'static>>>,
}

#[embassy_executor::task]
async fn front(users: &'static Users, arena: &'static Arena, adapter: &'static Adapter<Echo>) {
    let whole = arena.free();
    let console = defmt::unwrap!(Ask::new("console", Parts::LOW_POWER_SERIAL).lend().ok());
    let console = defmt::unwrap!(console.await.ok());
    let mut port =
        defmt::unwrap!(Port::new(&console, Which::Lpuart, Line::at(115_200), Wiring::plain(Ways::Both)).ok());
    let bench = Bench {
        users,
        arena,
        whole,
        bridge: RefCell::new(Bridges::new(&adapter.between, adapter)),
        computer: Cell::new(None),
        all: Cell::new(Passed::default()),
        pins: RefCell::new(None),
        cable: RefCell::new(None),
    };
    let asks = async {
        let mut text = Text::new();
        loop {
            let line = next(&mut port, &mut text).await;
            let mut answer = bench.answer(&line).await;
            _ = answer.push('\n');
            port.send(answer.as_bytes()).await;
        }
    };
    let _: ((), ()) = join(asks, bench.follow()).await;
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

impl Bench {
    /// As the area does it.
    async fn follow(&self) {
        loop {
            match poll_fn(|cx| self.bridge.borrow_mut().poll_news(cx)).await {
                BridgeNews::Computer(computer) => self.computer.set(Some(computer)),
                BridgeNews::Passed(Passed { to_pin, from_pin, lost }) => {
                    let all = self.all.get();
                    self.all.set(Passed {
                        to_pin: all.to_pin + to_pin,
                        from_pin: all.from_pin + from_pin,
                        lost: all.lost + lost,
                    });
                    Timer::after_millis(50).await;
                }
            }
        }
    }

    /// What one line asks for.
    async fn answer(&self, line: &str) -> Text {
        let has = |word: &str| line.split_ascii_whitespace().any(|other| other == word);
        let number = line.split_ascii_whitespace().find_map(|word| word.parse::<u32>().ok());
        let mut text = Text::new();
        _ = match line.split_ascii_whitespace().next().unwrap_or("") {
            "begin" => {
                self.all.take();
                self.computer.set(None);
                match self.bridge.borrow_mut().begin(&how(line, number), has("over")) {
                    Ok(()) => write!(text, "ok"),
                    Err(Taken { by, is_cable }) => {
                        let place = if is_cable { "cable" } else { "pins" };
                        write!(text, "{:?} has the {place}", by.as_str())
                    }
                }
            }
            "rest" => {
                self.bridge.borrow_mut().rest();
                write!(text, "ok")
            }
            "news" => {
                let (Passed { to_pin, from_pin, lost }, each) = (self.all.get(), self.bridge.borrow().lost());
                let (lost_to, lost_from) = (each.to_pin, each.from_pin);
                if let Some(computer) = self.computer.get() {
                    _ = write!(text, "{computer:?} ");
                }
                write!(text, "to {to_pin} from {from_pin} lost {lost} as {lost_to} and {lost_from}")
            }
            "now" => write!(text, "{}", Instant::now().as_micros()),
            "took" => write!(text, "{}", self.whole - self.arena.free()),

            // Another job.
            "pins" => {
                let of = Wired::ALL.into_iter().find(|pin| Some(u32::from(pin.number())) == number);
                let ask = Ask::new("other", of.map_or(Parts::NOTHING, Parts::pin)).taking_over(has("over"));
                match ask.lend() {
                    Err(taken) => write!(text, "{:?} has the pins", taken.by.as_str()),
                    Ok(wish) => match with_timeout(Duration::from_secs(3), wish).await {
                        Ok(Ok(loan)) => {
                            *self.pins.borrow_mut() = Some(loan);
                            write!(text, "ok")
                        }
                        _ => write!(text, "never"),
                    },
                }
            }
            "cable" => match self.users.claim("other", if has("over") { By::Person } else { By::Program }, &Keys) {
                Ok(claim) => {
                    *self.cable.borrow_mut() = Some(claim);
                    write!(text, "ok")
                }
                Err(user) => write!(text, "{user:?}"),
            },
            "gives" => {
                *self.pins.borrow_mut() = None;
                *self.cable.borrow_mut() = None;
                write!(text, "ok")
            }

            "lock" | "unlock" => {
                self.users.close(line == "lock");
                write!(text, "ok")
            }
            "screen" => {
                let busy = Duration::from_micros(number.unwrap_or(0).into());
                BUSY.lock(|place| *place = busy);
                write!(text, "ok")
            }
            // The person's switch, and what the charger says when too much is drawn. The emulator's has nothing that can
            // draw it.
            "power" => {
                five_volts::switch(true);
                Timer::after_secs(1).await;
                write!(text, "{:?}", five_volts::supply())
            }
            "short" => {
                let seen = Seen { feeds: false, has_cable: false, has_fault: true, millivolts: 3_900 };
                five_volts::look(Some(seen), None);
                five_volts::look(Some(Seen { has_fault: false, ..seen }), None);
                write!(text, "{:?}", five_volts::supply())
            }
            _ => write!(text, "what?"),
        };
        text
    }
}

/// Such as `begin 9600 7E2 lines inverts high second`, and what is not said is as the computer wants it.
fn how(line: &str, speed: Option<u32>) -> Bridge {
    let has = |word: &str| line.split_ascii_whitespace().any(|other| other == word);
    let format = line.split_ascii_whitespace().find_map(|word| {
        let [bits @ b'6'..=b'9', parity, stop] = *word.as_bytes() else { return None };
        let parity = match parity {
            b'N' => Parity::None,
            b'E' => Parity::Even,
            b'O' => Parity::Odd,
            _ => return None,
        };
        Some(ByteFormat { bits: bits - b'0', parity, stop: if stop == b'2' { StopBits::Two } else { StopBits::One } })
    });
    Bridge {
        uart: Uart::First,
        speed,
        format,
        lines: has("lines").then_some([Pin::A7, Pin::A6]),
        inverts: has("inverts"),
        sends_high: has("high").then_some(true).or(has("low").then_some(false)),
        is_second: has("second"),
    }
}
