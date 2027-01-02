// SPDX-License-Identifier: GPL-3.0-only

//! The owner of the cable with every role, for scripts/usb-test/run.py, which plays the computer in the emulator. The
//! command line sends back what it gets. A packet of one letter asks for another role, or something about the last one.

#![no_std]
#![no_main]

use core::{alloc::Layout, array, cell::Cell, cell::RefCell, fmt::Write as _, future::poll_fn, pin::pin};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::{join::join, select::select, yield_now};
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Duration, Timer};
use heapless::String;
use oxiflipper_hid::{DiskIdentity, Key, Keyboard as Keys, Name, Report, UsbIdentity};
use oxiflipper_parts::charger::{self, ADDRESS, Change, STATE};
use oxiflipper_ports::{Permit, bench::Reader as _};
use oxiflipper_storage::Error as StorageError;
use oxiflipper_usb::{
    BLOCK, Blocks, By, CardPort, CardRooms, Disk, DiskState, Gone, Keyboard, KeyboardState, Plug, Reader, SecurityKey,
    SecurityKeyState, Serial, SerialState, State, Unsent, Writer,
};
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
#[expect(dead_code, reason = "nothing here is timed")]
mod held;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod cable;
}
#[path = "../src/ports"]
#[expect(dead_code, reason = "no app is here to have a card")]
mod ports {
    pub mod card_reader;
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
#[expect(dead_code, reason = "only the key to log in looks whether its packet was taken")]
mod usb;

use arena::Arena;
use bus::{Bus, Error};
use placed::Placed;
use platform::cable::{Claim, Guest, Role, Stage, Users};
use ports::card_reader::CardRole;
use usb::{Cable, Wires};

const NAME: Option<&str> = Some("usbmom-1");
/// In beats of the core, 60 ms. The computer in the emulator asks something every 54.
const STILL: u32 = 64_000 * 60;
const BLOCKS: usize = 48;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// What all of it shares.
struct Bench {
    users: Users,
    arena: Arena,
    wish: Signal<NoopRawMutex, Wish>,
    image: Image,
    /// How much of the arena the last job took.
    took: Cell<usize>,
    /// The plug that was asked for last.
    plug: Cell<Option<Plug>>,
    /// Whether nothing kept the chip awake and the arena was empty when the cable was last out.
    is_rested: Cell<bool>,
}

#[derive(Clone, Copy)]
enum Wish {
    Role(Kind),
    CardReader,
    /// While there is no memory left for it.
    Crowded(Kind),
    /// Every role again and again, each dropped wherever it is.
    Drops,
    Lock,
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
}

struct Played {
    kind: Kind,
    bench: &'static Bench,
}

type Roles = [Played; 6];

impl Wish {
    fn read(packet: &[u8]) -> Option<Self> {
        Some(match packet {
            b"2" => Self::Role(Kind::TwoPorts),
            b"k" => Self::Role(Kind::Keyboard),
            b"n" => Self::Role(Kind::Named),
            b"s" => Self::Role(Kind::SecurityKey),
            b"d" => Self::Role(Kind::Disk),
            b"c" => Self::CardReader,
            b"f" => Self::Crowded(Kind::Keyboard),
            b"x" => Self::Drops,
            b"l" => Self::Lock,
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
    let wires = Wires::new(peripherals.USB, peripherals.PA11, peripherals.PA12);
    let bus = bus::Wires { i2c: peripherals.I2C1, clock: peripherals.PA9, data: peripherals.PA10 };

    for number in [interrupt::USB_LP, interrupt::I2C1_EV, interrupt::I2C1_ER] {
        number.set_priority(Priority::P8);
    }
    interrupt::LCD.set_priority(Priority::P15);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(wires, bus)));
    loop {
        asm::wfi();
    }
}

#[embassy_executor::task]
async fn begin(wires: Wires, bus: bus::Wires) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let bench: &Bench = defmt::unwrap!(singleton!(: Bench = Bench {
        users: Users::new(),
        arena: defmt::unwrap!(Arena::take()),
        wish: Signal::new(),
        image: Image(RefCell::new([0; _])),
        took: Cell::new(0),
        plug: Cell::new(None),
        is_rested: Cell::new(false),
    }));
    let kinds = [Kind::CommandLine, Kind::TwoPorts, Kind::Keyboard, Kind::Named, Kind::SecurityKey, Kind::Disk];
    let roles: &Roles = defmt::unwrap!(singleton!(: Roles = kinds.map(|kind| Played { kind, bench })));
    let wires: &Cable = defmt::unwrap!(singleton!(: Cable = Cable::new(wires)));
    let bus: &Bus = defmt::unwrap!(singleton!(: Bus = Bus::new(bus, bus::Speed::K400)));
    tasks.spawn(defmt::unwrap!(platform::cable::run(&bench.users, wires, &bench.arena, &roles[0])));
    tasks.spawn(defmt::unwrap!(charger(bench, bus)));
    let rooms = defmt::unwrap!(singleton!(: CardRooms = CardRooms::new()));
    let card: &CardRole = defmt::unwrap!(singleton!(: CardRole = CardRole::new(rooms)));
    tasks.spawn(defmt::unwrap!(jobs(bench, roles, card)));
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
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let bench = self.bench;
        match self.kind {
            Kind::CommandLine => Placed::new(arena, || {
                usb::command_line(stage, NAME, async |port: &mut Serial<'_>, guest: &Guest<'_>| {
                    let _: Result<(), Gone> = echo(bench, port, guest).await;
                })
            }),
            Kind::TwoPorts => Placed::new(arena, || async move {
                let room = stage.room(SerialState::new(NAME, true));
                stage.play(&room, pin!(cross(Serial::both(&room)))).await;
            }),
            Kind::Keyboard => Placed::new(arena, || async move {
                let identity = UsbIdentity::default();
                let room = stage.room(KeyboardState::new(&identity));
                stage.play(&room, pin!(type_until_caps_lock(Keyboard::new(&room)))).await;
            }),
            Kind::Named => Placed::new(arena, || async move {
                let (manufacturer, name) = (Name::new("Made By"), Name::new("A Keyboard"));
                let identity = UsbIdentity { vendor: 0x1234, product: 0x5678, manufacturer, name };
                let room = stage.room(KeyboardState::new(&identity));
                stage.play(&room, pin!(type_until_caps_lock(Keyboard::new(&room)))).await;
            }),
            Kind::SecurityKey => Placed::new(arena, || async move {
                let room = stage.room(SecurityKeyState);
                stage.play(&room, pin!(answer(SecurityKey::new(&room)))).await;
            }),
            Kind::Disk => Placed::new(arena, || async move {
                let mut identity = DiskIdentity::default();
                identity.usb.name = Name::new("usbmom-1");
                let room = stage.room(DiskState::new(identity, Name::new("small")));
                let serve = async {
                    let ended = Disk::new(&room).serve(&mut &bench.image, &mut [0; 4 * BLOCK]).await;
                    defmt::info!("the disk ended: {}", defmt::Debug2Format(&ended));
                };
                stage.play(&room, pin!(serve)).await;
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
        _ => return None,
    };
    Some(answer)
}

#[embassy_executor::task]
async fn jobs(bench: &'static Bench, roles: &'static Roles, card: &'static CardRole) {
    let claim = |kind| {
        let role = defmt::unwrap!(roles.iter().find(|role| role.kind == kind));
        defmt::unwrap!(bench.users.claim("a job", By::Person, role).ok())
    };
    let all = bench.arena.free();
    let mut card = card.port(&bench.users, card);
    loop {
        match bench.wish.wait().await {
            Wish::Role(kind) => {
                let claim = claim(kind);
                until(&claim, |state| state == State::Here).await;
                bench.took.set(all - bench.arena.free());
                until(&claim, |state| matches!(state, State::Over | State::NoCable)).await;
            }
            Wish::CardReader => be_a_card(bench, &mut card, all).await,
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
            Wish::Lock => {
                bench.users.close(true);
                Timer::after_secs(3).await;
                bench.users.close(false);
            }
        }
    }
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
    let mut lamps = keyboard.lamps().unwrap_or_default();
    while !lamps.caps_lock {
        lamps = keyboard.lamps_other_than(Some(lamps)).await;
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
async fn answer(key: SecurityKey<'_>) {
    key.line().here().await;
    while let Ok(question) = key.read().await {
        let answer = array::from_fn(|at| !question[at]);
        if key.write(&answer).await.is_err() || question[0] == 0 {
            break;
        }
    }
    let _: Result<(), Gone> = key.settle().await;
}

/// Turns each command round. One that starts with a 9 takes long, and after one that starts with a 0 the card goes.
async fn be_a_card(bench: &Bench, port: &mut CardPort<'_, &'static dyn Role>, all: usize) {
    struct Asked;
    impl Permit for Asked {}

    defmt::unwrap!(port.insert(&[0x3B, 0], &Asked).ok());
    let mut command = [0; 261];
    loop {
        let length = poll_fn(|context| port.poll_command(context, &mut command)).await;
        bench.took.set(all - bench.arena.free());
        let first = command[0];
        if first == 9 {
            Timer::after_millis(2500).await;
        }
        let mut answer = [0; 258];
        for (to, from) in answer.iter_mut().zip(&command[..length.min(256)]) {
            *to = !from;
        }
        let length = length.min(256);
        answer[length..][..2].copy_from_slice(&[0x90, 0]);
        port.answer(&answer[..length + 2]);
        if first == 0 {
            break;
        }
    }
    port.rest();
}

struct Image(RefCell<[u8; BLOCK * BLOCKS]>);

impl Blocks for &Image {
    fn count(&self) -> u32 {
        BLOCKS as u32
    }

    fn is_read_only(&self) -> bool {
        false
    }

    async fn read(&mut self, first: u32, room: &mut [u8]) -> Result<(), StorageError> {
        let from = first as usize * BLOCK;
        room.copy_from_slice(self.0.borrow().get(from..from + room.len()).ok_or(StorageError::Damaged)?);
        Ok(())
    }

    async fn write(&mut self, first: u32, data: &[u8]) -> Result<(), StorageError> {
        let from = first as usize * BLOCK;
        self.0.borrow_mut().get_mut(from..from + data.len()).ok_or(StorageError::Damaged)?.copy_from_slice(data);
        Ok(())
    }
}
