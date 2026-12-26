// SPDX-License-Identifier: GPL-3.0-only

//! The owner of the cable with every role, for scripts/usb-test, which plays the computer in the emulator: run.py for the
//! roles, and login.py for the key to log in. The command line sends back what it gets. A packet of one letter asks for
//! another role, or something about the last one.

#![no_std]
#![no_main]

use core::{alloc::Layout, array, cell::Cell, cell::RefCell, fmt::Write as _, future::poll_fn};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::{join::join, select::select, yield_now};
use embassy_stm32::{
    gpio::{Input, Pull},
    i2c::Error,
    interrupt,
    interrupt::{InterruptExt, Priority},
    time::Hertz,
};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use heapless::String;
use oxiflipper_hid::{Key, Keyboard as Keys, Name, Report, UsbIdentity};
use oxiflipper_parts::charger::{self, ADDRESS, Change, STATE};
use oxiflipper_usb::{AsyncBlockDevice, By, Gone, Plug, READER, SmartCard, State, Unsent};
use panic_probe as _;

#[path = "../src/arena.rs"]
#[expect(dead_code, reason = "nobody reads a file into it here")]
mod arena;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/held.rs"]
mod held;
#[path = "trial/login.rs"]
mod login;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod cable;
}
#[path = "../src/ports"]
mod ports {
    pub mod key_cable;
}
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

    pub fn has_work() -> bool {
        AWAKE.is_held()
    }
}
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
#[expect(dead_code, reason = "the other drivers use the rest")]
mod turns;
#[path = "../src/usb.rs"]
mod usb;

use arena::Arena;
use bus::Bus;
use login::{End, Login, Tally};
use placed::Placed;
use platform::cable::{Claim, Guest, Role, Stage, Users};
use ports::key_cable::LoginKey;
use usb::{Cable, CardReader, Disk, Keyboard, Reader, SecurityKey, Serial, Wires, Writer};

const NAME: Option<&str> = Some("usbmom-1");
/// In beats of the core, 60 ms. The computer in the emulator asks something every 54.
const STILL: u32 = 64_000 * 60;
const BLOCK: usize = 512;
const BLOCKS: usize = 48;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// What all of it shares.
struct Bench {
    users: Users,
    arena: Arena,
    wish: Signal<NoopRawMutex, Wish>,
    image: Image,
    card_is_out: Signal<NoopRawMutex, ()>,
    /// How much of the arena the last job took.
    took: Cell<usize>,
    /// The plug that was asked for last.
    plug: Cell<Option<Plug>>,
    /// Whether nothing kept the chip awake and the arena was empty when the cable was last out.
    is_rested: Cell<bool>,
    /// What came of the last key to log in.
    tally: RefCell<Tally>,
}

#[derive(Clone, Copy)]
enum Wish {
    Role(Kind),
    /// While there is no memory left for it.
    Crowded(Kind),
    /// Every role again and again, each dropped wherever it is.
    Drops,
    Lock,
    /// A key to log in. If it does not insist, it looks after 1 s whether somebody uses the cable.
    Login {
        insists: bool,
    },
}

/// The usual one and those that a job wants.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    CommandLine,
    TwoPorts,
    Keyboard,
    Named,
    SecurityKey,
    Disk,
    CardReader,
}

struct Played {
    kind: Kind,
    bench: &'static Bench,
}

type Roles = [Played; 7];

impl Wish {
    fn read(packet: &[u8]) -> Option<Self> {
        Some(match packet {
            b"2" => Self::Role(Kind::TwoPorts),
            b"k" => Self::Role(Kind::Keyboard),
            b"n" => Self::Role(Kind::Named),
            b"s" => Self::Role(Kind::SecurityKey),
            b"d" => Self::Role(Kind::Disk),
            b"c" => Self::Role(Kind::CardReader),
            b"f" => Self::Crowded(Kind::Keyboard),
            b"x" => Self::Drops,
            b"l" => Self::Lock,
            b"g" => Self::Login { insists: false },
            b"G" => Self::Login { insists: true },
            _ => return None,
        })
    }
}

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let (peripherals, _) = clock::start();
    time::start(peripherals.LPTIM1, |_| {});
    let wires =
        Wires { port: peripherals.USB, minus: peripherals.PA11, plus: peripherals.PA12, quiet_since: Instant::now() };
    let bus = bus::Wires { i2c: peripherals.I2C1, clock: peripherals.PA9, data: peripherals.PA10 };
    let keys = login::Keys {
        ok: Input::new(peripherals.PH3, Pull::Down),
        back: Input::new(peripherals.PC13, Pull::Up),
        left: Input::new(peripherals.PB11, Pull::Up),
    };

    for number in [interrupt::USB_LP, interrupt::I2C1_EV, interrupt::I2C1_ER] {
        number.set_priority(Priority::P8);
    }
    interrupt::LCD.set_priority(Priority::P15);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(wires, bus, keys)));
    loop {
        asm::wfi();
    }
}

#[embassy_executor::task]
async fn begin(wires: Wires, bus: bus::Wires, keys: login::Keys) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let bench: &Bench = defmt::unwrap!(singleton!(: Bench = Bench {
        users: Users::new(),
        arena: defmt::unwrap!(Arena::take()),
        wish: Signal::new(),
        image: Image(RefCell::new([0; _])),
        card_is_out: Signal::new(),
        took: Cell::new(0),
        plug: Cell::new(None),
        is_rested: Cell::new(false),
        tally: RefCell::default(),
    }));
    let kinds = [
        Kind::CommandLine,
        Kind::TwoPorts,
        Kind::Keyboard,
        Kind::Named,
        Kind::SecurityKey,
        Kind::Disk,
        Kind::CardReader,
    ];
    let roles: &Roles = defmt::unwrap!(singleton!(: Roles = kinds.map(|kind| Played { kind, bench })));
    let wires: &Cable = defmt::unwrap!(singleton!(: Cable = Cable::new(wires)));
    let bus: &Bus = defmt::unwrap!(singleton!(: Bus = Bus::new(bus, Hertz::khz(400))));
    tasks.spawn(defmt::unwrap!(platform::cable::run(&bench.users, wires, &bench.arena, &roles[0])));
    tasks.spawn(defmt::unwrap!(charger(bench, bus)));
    let key: &LoginKey = defmt::unwrap!(singleton!(: LoginKey = LoginKey::new()));
    let login = Login { key, keys, card: Default::default(), chip: Default::default() };
    tasks.spawn(defmt::unwrap!(jobs(bench, roles, login)));
}

/// As `power.rs` starts it, and looks at it.
#[embassy_executor::task]
async fn charger(bench: &'static Bench, bus: &'static Bus) {
    let all = bench.arena.free();
    defmt::unwrap!(start_charger(bus).await);
    loop {
        let state = charger::State::read(defmt::unwrap!(bus.read(ADDRESS, STATE).await));
        bench.users.plugged(state.has_cable());
        select(Timer::after_secs(2), bench.users.doubted()).await;
        if !state.has_cable() {
            bench.is_rested.set(!sleep::has_work() && bench.arena.free() == all);
        }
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

impl Role for Played {
    fn play<'s>(&'s self, mut stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let bench = self.bench;
        match self.kind {
            Kind::CommandLine => Placed::new(arena, || {
                usb::command_line(stage, NAME, async |port: &mut Serial<'_>, guest: &Guest<'_>| {
                    let _: Result<(), Gone> = echo(bench, port, guest).await;
                })
            }),
            Kind::TwoPorts => Placed::new(arena, || async move { usb::serial(&mut stage, NAME, cross).await }),
            Kind::Keyboard => Placed::new(arena, || async move {
                usb::keyboard(&mut stage, &UsbIdentity::default(), type_until_caps_lock).await;
            }),
            Kind::Named => Placed::new(arena, || async move {
                let (manufacturer, name) = (Name::new("Made By"), Name::new("A Keyboard"));
                let identity = UsbIdentity { vendor: 0x1234, product: 0x5678, manufacturer, name };
                usb::keyboard(&mut stage, &identity, type_until_caps_lock).await;
            }),
            Kind::SecurityKey => Placed::new(arena, || async move { usb::security_key(&mut stage, answer).await }),
            Kind::Disk => Placed::new(arena, || async move {
                let serve = async |mut disk: Disk<'_>| {
                    let ended = disk.serve(&mut &bench.image, &mut [0; 4 * BLOCK]).await;
                    defmt::info!("the disk ended: {}", defmt::Debug2Format(&ended));
                };
                usb::disk(&mut stage, NAME, "small", serve).await;
            }),
            Kind::CardReader => Placed::new(arena, || async move {
                let play = async |reader: CardReader<'_>| be_a_card(reader, &bench.card_is_out).await;
                usb::card_reader(&mut stage, &READER, play).await;
            }),
        }
    }
}

async fn echo(bench: &Bench, port: &mut Serial<'_>, guest: &Guest<'_>) -> Result<(), Gone> {
    let mut packet = [0; 64];
    guest.is_called("computer.py");
    loop {
        let length = port.reader.read(&mut packet).await?;
        let packet = &packet[..length];
        if packet == b"q" {
            return Ok(());
        }
        if let Some(wish) = Wish::read(packet) {
            // The role may change at once.
            port.writer.write(b"yes").await?;
            bench.wish.signal(wish);
        } else if let Some(answer) = about(bench, packet) {
            port.writer.write(answer.as_bytes()).await?;
        } else {
            port.writer.write(packet).await?;
        }
    }
}

/// What the computer cannot see.
fn about(bench: &Bench, packet: &[u8]) -> Option<String<64>> {
    let mut answer = String::new();
    let _: core::fmt::Result = match packet {
        b"p" => {
            let plug = bench.users.look().plug;
            answer.write_str(if bench.plug.replace(plug) == plug { "the same" } else { "a new one" })
        }
        b"z" => answer.write_str(if bench.is_rested.get() { "rested" } else { "awake" }),
        b"m" => write!(answer, "{}", bench.took.get()),
        b"u" => write!(answer, "{:?}", bench.users.look().user),
        b"w" => answer.write_str(&bench.tally.borrow().user),
        b"t" => {
            let Tally { asked, done, expired, computers, .. } = &*bench.tally.borrow();
            write!(answer, "asked {asked}, done {done}, expired {expired}, computers {computers}")
        }
        _ => return None,
    };
    Some(answer)
}

#[embassy_executor::task]
async fn jobs(bench: &'static Bench, roles: &'static Roles, mut login: Login) {
    let claim = |kind| {
        let role = defmt::unwrap!(roles.iter().find(|role| role.kind == kind));
        defmt::unwrap!(bench.users.claim("a job", By::Person, role).ok())
    };
    let all = bench.arena.free();
    loop {
        match bench.wish.wait().await {
            Wish::Role(kind) => {
                let claim = claim(kind);
                until(&claim, |state| state == State::Here).await;
                bench.took.set(all - bench.arena.free());
                until(&claim, |state| matches!(state, State::Over | State::NoCable)).await;
            }
            Wish::Crowded(kind) => {
                let rest = || Layout::from_size_align(bench.arena.free(), 4).ok();
                let above = rest().and_then(|rest| bench.arena.block(rest));
                let claim = claim(kind);
                // The command line leaves its memory before the new role takes any.
                Timer::after_millis(300).await;
                let below = rest().and_then(|rest| bench.arena.block(rest));
                until(&claim, |state| state == State::NoRoom).await;
                Timer::after_secs(2).await;
                drop((above, below));
                until(&claim, |state| state == State::Over).await;
            }
            Wish::Drops => drop_them(bench, claim).await,
            Wish::Lock => lock(bench).await,
            Wish::Login { insists } => {
                if !insists {
                    Timer::after_secs(1).await;
                }
                let mut tally = Tally::default();
                let end = login.go_on(&bench.users, &bench.arena, insists, &mut tally).await;
                bench.took.set(all.saturating_sub(tally.free));
                bench.tally.replace(tally);
                if end == End::Lock {
                    lock(bench).await;
                }
            }
        }
    }
}

async fn lock(bench: &Bench) {
    bench.users.close(true);
    Timer::after_secs(3).await;
    bench.users.close(false);
}

async fn until(claim: &Claim<'_>, is_so: impl Fn(State) -> bool) {
    let mut known = None;
    while !known.is_some_and(&is_so) {
        known = Some(poll_fn(|context| claim.poll_state(context, known)).await);
    }
}

/// Each lasts a little longer than the one before. At its end the tasks stand still, so that the computer asks
/// something that nobody takes any more. Without a cable the owner drops a role at once.
async fn drop_them(bench: &Bench, claim: impl Fn(Kind) -> Claim<'static>) {
    let kinds = [Kind::TwoPorts, Kind::Keyboard, Kind::SecurityKey, Kind::Disk];
    for (round, kind) in kinds.into_iter().cycle().enumerate().take(40) {
        let claim = claim(kind);
        Timer::after(Duration::from_millis(900) + Duration::from_micros(37_300) * round as u32).await;
        asm::delay(STILL);
        bench.users.plugged(false);
        yield_now().await;
        drop(claim);
        bench.users.plugged(true);
    }
}

/// What comes in at one port goes out at the other, until the first is closed.
async fn cross(ports: [Serial<'_>; 2]) {
    let [mut one, mut other] = ports;
    let visit = one.signals.opened().await;
    let moves = join(pass(&mut one.reader, &mut other.writer), pass(&mut other.reader, &mut one.writer));
    select(moves, visit.closed()).await;
}

async fn pass(from: &mut Reader<'_>, to: &mut Writer<'_>) -> Result<(), Gone> {
    let mut packet = [0; 64];
    loop {
        let length = from.read(&mut packet).await?;
        to.write(&packet[..length]).await?;
    }
}

/// An A whenever the lamps change.
async fn type_until_caps_lock(mut keyboard: Keyboard<'_>) {
    keyboard.line().here().await;
    let mut lamps = keyboard.lamps();
    while !lamps.caps_lock {
        lamps = keyboard.lamps_other_than(lamps).await;
        let _: Result<(), Unsent> = press_and_release(&mut keyboard).await;
    }
}

async fn press_and_release(keyboard: &mut Keyboard<'_>) -> Result<(), Unsent> {
    let mut keys = Keys::default();
    keys.keys.press(Key::A);
    keyboard.send(Report::Keyboard(keys)).await?;
    keyboard.send(Report::Keyboard(Keys::default())).await?;
    keyboard.settle().await
}

/// Sends every packet back with its bytes turned round. One that starts with a 0 is the last.
async fn answer(mut key: SecurityKey<'_>) {
    key.line().here().await;
    while let Ok(question) = key.read().await {
        let answer = array::from_fn(|at| !question[at]);
        if key.write(&answer).await.is_err() || question[0] == 0 {
            break;
        }
    }
    let _: Result<(), Gone> = key.settle().await;
}

/// Turns each command round. After one that starts with a 0 it is taken out, and the reader goes a little later.
struct Card<'c>(&'c Signal<NoopRawMutex, ()>);

impl SmartCard for Card<'_> {
    async fn turn_on(&mut self, room: &mut [u8]) -> usize {
        room[..2].copy_from_slice(&[0x3B, 0]);
        2
    }

    async fn answer(&mut self, command: &[u8], room: &mut [u8]) -> usize {
        for (to, from) in room.iter_mut().zip(command) {
            *to = !from;
        }
        room[command.len()..][..2].copy_from_slice(&[0x90, 0]);
        if command[0] == 0 {
            self.0.signal(());
        }
        command.len() + 2
    }
}

async fn be_a_card(mut reader: CardReader<'_>, is_out: &Signal<NoopRawMutex, ()>) {
    let slot = reader.slot();
    slot.insert();
    let end = async {
        is_out.wait().await;
        slot.remove();
        Timer::after_secs(1).await;
    };
    select(reader.serve(&mut Card(is_out)), end).await;
}

struct Image(RefCell<[u8; BLOCK * BLOCKS]>);

impl AsyncBlockDevice for &Image {
    type Error = ();

    fn block_size(&self) -> u32 {
        BLOCK as u32
    }

    fn block_count(&self) -> u32 {
        BLOCKS as u32
    }

    async fn read_blocks(&mut self, first: u32, room: &mut [u8]) -> Result<(), ()> {
        let from = first as usize * BLOCK;
        room.copy_from_slice(self.0.borrow().get(from..from + room.len()).ok_or(())?);
        Ok(())
    }

    async fn write_blocks(&mut self, first: u32, data: &[u8]) -> Result<(), ()> {
        let from = first as usize * BLOCK;
        self.0.borrow_mut().get_mut(from..from + data.len()).ok_or(())?.copy_from_slice(data);
        Ok(())
    }

    async fn flush(&mut self) -> Result<(), ()> {
        Ok(())
    }
}
