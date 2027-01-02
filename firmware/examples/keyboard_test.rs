// SPDX-License-Identifier: GPL-3.0-only

//! The one keyboard of scripts and remotes, with the owners of the cable and of the radio under it.
//! scripts/keyboard-test/run.py runs it in the emulator, plays the computer on both ways, and says if it held.
//!
//! Nothing is typed, and nothing is in the air, until somebody presses a key:
//!
//! - Up: a script of the person types by Bluetooth.
//! - Down: the same by the cable.
//! - Right: the script of a program types by Bluetooth, which may not push the person aside.
//! - Left: a remote, on and off. It has the way that is there.
//! - OK: the codes are the same. Otherwise a key of the remote goes down, or up again.
//! - Back: the script stops wherever it is.

#![no_std]
#![no_main]

use core::{
    future::poll_fn,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    Peri,
    gpio::{Input, Pull},
    interrupt,
    interrupt::{InterruptExt, Priority},
    peripherals::IPCC,
};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Ticker, Timer};
use oxiflipper_bluetooth::{Address, Name, information};
use oxiflipper_hid::{Key, Modifiers, Pairing, Report as Typed, UsbIdentity};
use oxiflipper_parts::charger::{self, ADDRESS, Change, STATE};
use oxiflipper_ports::{
    Desk, Me, Permit, Store, Typing, Unkept,
    computer::{Asker, Computer, Down, Identity, Link, Remote, Role as RemoteRole, State as RemoteState, Way},
};
use oxiflipper_second_core::{About, Me as Device, Shelf};
use oxiflipper_storage::Stamp;
use oxiflipper_usb::Serial;
use panic_probe as _;

#[path = "../src/arena.rs"]
#[expect(dead_code, reason = "nobody reads a file into it here")]
mod arena;
#[path = "../src/bluetooth.rs"]
#[expect(dead_code, reason = "it is only a keyboard here")]
mod bluetooth;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/held.rs"]
#[expect(dead_code, reason = "nobody asks who holds it here")]
mod held;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod cable;
    #[expect(dead_code, reason = "it is only a keyboard here")]
    pub mod roles;
}
#[path = "../src/ports"]
mod ports {
    pub mod keyboard;
}
#[path = "../src/random.rs"]
mod random;
#[path = "../src/second_core.rs"]
#[expect(dead_code, reason = "nobody uses its keys or its flash here")]
mod second_core;
#[path = "../src/semaphore.rs"]
#[expect(dead_code, reason = "nobody asks who has it here")]
mod semaphore;
/// This one never sleeps deeply.
mod sleep {
    use crate::held::{Count, Held};

    static AWAKE: Count = Count::new();

    pub fn stay_awake() -> Held {
        AWAKE.hold()
    }
}
#[path = "../src/stand.rs"]
#[expect(dead_code, reason = "only errands stand here")]
mod stand;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
#[expect(dead_code, reason = "the other drivers use the rest")]
mod turns;
#[path = "../src/usb.rs"]
#[expect(dead_code, reason = "it is only a keyboard here")]
mod usb;

use arena::Arena;
use bluetooth::{Bluetooth, Order, State};
use bus::{Bus, Error};
use placed::Placed;
use platform::{
    cable::{Guest, Role, Stage, Users},
    roles::Roles,
};
use ports::keyboard::{self, Keyboard};
use random::Random;
use second_core::SecondCore;
use usb::{Cable, Wires};

/// How many letters a script types, each pressed and let go: a, b, and so on, again and again.
const LETTERS: u32 = 1000;

/// A computer has to learn what the keyboard can say, before it hears anything.
const LEARNS_WITHIN: Duration = Duration::from_secs(3);

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// One of [`script`].
    script: AtomicU32,
    /// How many reports of it the driver took.
    typed: AtomicU32,
    /// What the remote says: 1 waits at the cable, 2 waits by Bluetooth, 3 and 4 are there, 5 in use, 6 no radio.
    link: AtomicU32,
    /// What the person would read on the display, plus one. Zero while there is none.
    code: AtomicU32,
    /// Bluetooth has a session.
    is_paired: AtomicU32,
    /// Caps Lock, as the remote sees it.
    has_caps_lock: AtomicU32,
    /// The keys that were down at the last look, one bit for each in the order of [`Keys`]. What they ask for is done.
    down: AtomicU32,
    /// When that look was, in milliseconds. The clock of the computer that plays all this goes ahead of it.
    now: AtomicU32,
}

/// Nothing here reads the mark, so without this it would not be there.
#[used]
static REPORT: Report = Report {
    mark: *b"oxi keyboard t1\0",
    script: AtomicU32::new(script::NONE),
    typed: AtomicU32::new(0),
    link: AtomicU32::new(0),
    code: AtomicU32::new(0),
    is_paired: AtomicU32::new(0),
    has_caps_lock: AtomicU32::new(0),
    down: AtomicU32::new(0),
    now: AtomicU32::new(0),
};

mod script {
    pub const NONE: u32 = 0;
    pub const WAITS: u32 = 1;
    pub const TYPES: u32 = 2;
    pub const DONE: u32 = 3;
    pub const REFUSED: u32 = 4;
}

/// Nothing is kept: whoever paired is known until the power goes.
struct Nowhere;

impl Store for Nowhere {
    fn show(&self, _: &str, _: &mut dyn FnMut(&[u8])) {}

    fn keep(&self, _: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept> {
        while fill(&mut [0; 64]) > 0 {}
        Ok(())
    }

    fn free(&self) -> usize {
        usize::MAX
    }

    fn is_failing(&self) -> bool {
        false
    }
}

/// The person pressed a key for it, and Back takes it away with the job.
struct Asked;

impl Permit for Asked {}

struct Keys {
    up: Input<'static>,
    down: Input<'static>,
    left: Input<'static>,
    right: Input<'static>,
    ok: Input<'static>,
    back: Input<'static>,
}

/// What is on the cable while no keyboard is: a port that sends back what it gets.
struct Usual;

#[derive(Clone, Copy)]
struct Script {
    way: Way,
    by: Asker,
}

struct Bench {
    second_core: SecondCore,
    random: Random,
}

/// What stays on the one executor.
struct Local {
    users: Users,
    arena: Arena,
    /// None stops the script.
    script: Signal<NoopRawMutex, Option<Script>>,
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let (p, _) = clock::start();
    time::start(p.LPTIM1, |_| {});
    let bench: &Bench = defmt::unwrap!(singleton!(: Bench = Bench {
        second_core: SecondCore::new(),
        random: Random::new(p.RNG),
    }));
    let keys = Keys {
        up: Input::new(p.PB10, Pull::Up),
        down: Input::new(p.PC6, Pull::Up),
        left: Input::new(p.PB11, Pull::Up),
        right: Input::new(p.PB12, Pull::Up),
        ok: Input::new(p.PH3, Pull::Down),
        back: Input::new(p.PC13, Pull::Up),
    };
    let wires = Wires::new(p.USB, p.PA11, p.PA12);
    let bus = bus::Wires { i2c: p.I2C1, clock: p.PA9, data: p.PA10 };

    for number in [interrupt::USB_LP, interrupt::I2C1_EV, interrupt::I2C1_ER] {
        number.set_priority(Priority::P8);
    }
    interrupt::LCD.set_priority(Priority::P15);
    let spawner = EXECUTOR.start(interrupt::LCD);
    spawner.spawn(defmt::unwrap!(begin(bench, p.IPCC, keys, wires, bus)));
    loop {
        asm::wfi();
    }
}

#[embassy_executor::task]
async fn begin(bench: &'static Bench, mailbox: Peri<'static, IPCC>, keys: Keys, wires: Wires, bus: bus::Wires) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let bluetooth: &Bluetooth = defmt::unwrap!(singleton!(: Bluetooth = Bluetooth::new()));
    tasks.spawn(defmt::unwrap!(bluetooth::run(mailbox, &bench.second_core, &bench.random, bluetooth)));
    let me = Device { address: Address::of_chip(bluetooth::chip()), name: Name::new("Oxi"), case: None };
    let about = About {
        software: information::software_revision("0123abcd", "keyboard-test", "1", "26-12-2026"),
        protocol: Name::new("0.25"),
    };
    let local: &Local = defmt::unwrap!(singleton!(: Local = Local {
        users: Users::new(),
        arena: defmt::unwrap!(Arena::take()),
        script: Signal::new(),
    }));
    local.arena.share();
    let roles: &Roles = defmt::unwrap!(singleton!(: Roles = Roles::new(bluetooth, &bench.random, about, me)));
    let place = defmt::unwrap!(singleton!(: Option<Keyboard> = None));
    let keyboard = keyboard::new(place, &local.users, roles, &me);
    keyboard::is_played_by(keyboard, keyboard);
    let wires: &Cable = defmt::unwrap!(singleton!(: Cable = Cable::new(wires)));
    let bus: &Bus = defmt::unwrap!(singleton!(: Bus = Bus::new(bus, bus::Speed::K400)));
    tasks.spawn(defmt::unwrap!(platform::cable::run(&local.users, wires, &local.arena, &Usual)));
    tasks.spawn(defmt::unwrap!(charger(&local.users, bus)));
    tasks.spawn(defmt::unwrap!(own(bluetooth, roles)));
    tasks.spawn(defmt::unwrap!(keyboard::run(keyboard, roles)));
    tasks.spawn(defmt::unwrap!(scripts(keyboard, &local.script)));
    tasks.spawn(defmt::unwrap!(person(keys, keyboard, bluetooth, &local.script)));
}

#[embassy_executor::task]
async fn own(bluetooth: &'static Bluetooth, roles: &'static Roles) {
    // Nobody says that there is a card, so nothing is asked here.
    let desk = Desk::new();
    let giver = defmt::unwrap!(bluetooth.giver());
    roles.run(giver, Shelf::new(&Nowhere, &desk), &|| Stamp::EARLIEST).await
}

/// As `power.rs` starts it, and looks at it.
#[embassy_executor::task]
async fn charger(users: &'static Users, bus: &'static Bus) {
    defmt::unwrap!(start_charger(bus).await);
    loop {
        let state = charger::State::read(defmt::unwrap!(bus.read(ADDRESS, STATE).await));
        users.plugged(state.has_cable());
        select(Timer::after_secs(2), users.doubted()).await;
    }
}

async fn start_charger(bus: &Bus) -> Result<(), Error> {
    let change = async |change: Change| {
        let [old] = bus.read(ADDRESS, change.register).await?;
        bus.write(ADDRESS, &[change.register, change.over(old)]).await
    };
    bus.write(ADDRESS, &charger::RESET).await?;
    for part in charger::START {
        change(part).await?;
    }
    Ok(())
}

impl Role for Usual {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || {
            usb::command_line(stage, None, async |port: &mut Serial<'_>, _: &Guest<'_>| {
                let mut packet = [0; 64];
                while let Ok(length) = port.reader.read(&mut packet).await {
                    if port.writer.write(&packet[..length]).await.is_err() {
                        break;
                    }
                }
            })
        })
    }
}

#[embassy_executor::task]
async fn scripts(keyboard: &'static Keyboard, orders: &'static Signal<NoopRawMutex, Option<Script>>) {
    let mut order = None;
    loop {
        order = match order {
            None => orders.wait().await,
            Some(script) => match select(orders.wait(), types(keyboard, script)).await {
                Either::First(next) => next,
                Either::Second(()) => None,
            },
        };
    }
}

async fn types(mut keyboard: &'static Keyboard, Script { way, by }: Script) {
    let me = match way {
        Way::Cable => Me::Cable(UsbIdentity::default()),
        Way::Bluetooth => {
            Me::Bluetooth { address: None, name: Name::EMPTY, pairing: Pairing::CompareCodes, remembers: true }
        }
    };
    REPORT.typed.store(0, Relaxed);
    let Ok(mut typing) = Typing::begin(&mut keyboard, &Asked, &me, by == Asker::Person) else {
        REPORT.script.store(script::REFUSED, Relaxed);
        return;
    };
    let mut at = 0;
    while at < 2 * LETTERS {
        REPORT.script.store(script::WAITS, Relaxed);
        let Some(since) = poll_fn(|cx| typing.poll_computer(cx, None)).await else { continue };
        Timer::at(Instant::from_millis(since) + LEARNS_WITHIN).await;
        REPORT.script.store(script::TYPES, Relaxed);
        // From where it was when the last computer went away.
        while at < 2 * LETTERS && typing.send(&report(at)).await.is_ok() {
            at += 1;
            REPORT.typed.store(at, Relaxed);
        }
    }
    REPORT.script.store(script::DONE, Relaxed);
}

/// One letter after the other, and nothing after each.
fn report(at: u32) -> Typed {
    let letter = Key::new(Key::A.usage() + (at / 2 % 26) as u8).filter(|_| at.is_multiple_of(2));
    Typed::Keyboard(Down::keys(Modifiers::NONE, letter).keyboard)
}

/// Carries out what the person asks for with the keys, and shows what they would see.
#[embassy_executor::task]
async fn person(
    keys: Keys,
    keyboard: &'static Keyboard,
    bluetooth: &'static Bluetooth,
    scripts: &'static Signal<NoopRawMutex, Option<Script>>,
) {
    const ROLE: RemoteRole = RemoteRole { way: None, name: Name::EMPTY, identity: Identity::Common };
    let mut remote = None;
    let mut before = [false; 6];
    let mut look = Ticker::every(Duration::from_millis(20));
    loop {
        look.next().await;
        let now = [
            keys.up.is_low(),
            keys.down.is_low(),
            keys.left.is_low(),
            keys.right.is_low(),
            keys.ok.is_high(),
            keys.back.is_low(),
        ];
        let [up, down, left, right, ok, back] = core::array::from_fn(|key| now[key] && !before[key]);
        before = now;

        let script = |way, by| scripts.signal(Some(Script { way, by }));
        if up {
            script(Way::Bluetooth, Asker::Person);
        }
        if down {
            script(Way::Cable, Asker::Person);
        }
        if right {
            script(Way::Bluetooth, Asker::Program);
        }
        if back {
            scripts.signal(None);
        }
        if left {
            remote = match remote {
                None => Some(Remote::new(keyboard, &ROLE, Asker::Person)),
                Some(_) => None,
            };
        }
        if ok {
            if let State::ComparesCodes(..) = bluetooth.now() {
                bluetooth.order(Order::Answer(true));
            } else if let Some(remote) = &remote {
                let is_down = remote.down() != Down::default();
                let next = Down::keys(Modifiers::LEFT_SHIFT, Some(Key::A));
                _ = remote.hands(&Asked).put(&if is_down { Down::default() } else { next }).await;
            }
        }
        show(keyboard.now(), bluetooth.now());
        REPORT.down.store(now.iter().rev().fold(0, |bits, &is_down| bits << 1 | u32::from(is_down)), Relaxed);
        REPORT.now.store(Instant::now().as_millis() as u32, Relaxed);
    }
}

fn show(remote: Option<RemoteState>, bluetooth: State) {
    let link = match remote.map(|state| state.link) {
        None => 0,
        Some(Link::Waits(Way::Cable)) => 1,
        Some(Link::Waits(Way::Bluetooth)) => 2,
        Some(Link::Here(Way::Cable)) => 3,
        Some(Link::Here(Way::Bluetooth)) => 4,
        Some(Link::InUse) => 5,
        Some(Link::NoRadio) => 6,
        Some(Link::Asleep) => 7,
    };
    REPORT.link.store(link, Relaxed);
    REPORT.has_caps_lock.store(remote.is_some_and(|state| state.lamps.caps_lock).into(), Relaxed);
    let code = if let State::ComparesCodes(_, code) = bluetooth { code.value() + 1 } else { 0 };
    REPORT.code.store(code, Relaxed);
    REPORT.is_paired.store(matches!(bluetooth, State::Paired(_)).into(), Relaxed);
}
