// SPDX-License-Identifier: GPL-3.0-only

//! Reads NFC cards through the port, and is the one that it read, while the display draws. scripts/nfc-test/run.py runs
//! it in the emulator, puts one card after the other on the back, and compares each with the file that this makes of it.
//! Then it is a reader, and does the same the other way round.
//!
//! The chip only does something after a key. OK reads a card, and Right reads it many times and leaves halfway. Up and
//! Left read it and then are that card, until Back: Up while the display draws, and Left while it does not and the time is
//! taken that everything less urgent waits. Down is that card many times, and leaves halfway.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    ops::Deref,
    sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed},
};

use cortex_m::{asm, peripheral::DWT};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_design::{Frame, Key};
use oxiflipper_nfc::{
    Card, a, b,
    blocks::{Answering, Asking, CardA, CardB},
    file::{Stored, save},
};
use oxiflipper_parts::{identity::Panel, keys::Contacts};
use oxiflipper_ports::{Guise, Near, NearFault, Permit, Pool};
use oxiflipper_slix::{Model, Nxp, Opening, Slix};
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
    pub mod near;
    pub mod random;
}
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
#[path = "../src/random.rs"]
mod random;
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
use keys::Keys;
use ports::near::{Antenna, Parts};
use radios::{nfc, nfc_card, spi::Wires};
use shared::{DisplayAndCard, Shared};
use turns::Turns;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [AtomicU8; 16],
    /// How many keys were answered.
    done: AtomicU32,
    /// What went wrong with the chip, by its place in [`NearFault`] and counted from 1.
    fault: AtomicU32,
    /// How many readings were left halfway, and how many came to their end before that.
    left: AtomicU32,
    ended: AtomicU32,
    pictures: AtomicU32,
    /// Whether it is a card now.
    acts: AtomicU32,
    /// The longest that everything less urgent waited meanwhile, in beats of the core.
    waited: AtomicU32,
    /// The file of the card. There is none when no card was found.
    length: AtomicU32,
    file: [AtomicU8; FILE],
}

const FILE: usize = 32 * 1024;

/// It is large, so it lies in the arena, which no module uses here.
struct InTheArena;

static REPORT: InTheArena = InTheArena;

impl Deref for InTheArena {
    type Target = Report;

    fn deref(&self) -> &Report {
        unsafe extern "C" {
            static _arena_start: Report;
        }
        // SAFETY: the arena has 112 KB at an address that suits any number, nothing else is in it, and whatever it starts
        // with is a value of these.
        unsafe { &_arena_start }
    }
}

impl Report {
    fn start(&self) {
        let counts =
            [&self.done, &self.fault, &self.left, &self.ended, &self.pictures, &self.acts, &self.waited, &self.length];
        counts.into_iter().for_each(|count| count.store(0, Relaxed));
        self.mark.iter().zip(b"oxi nfc trial 01").for_each(|(place, letter)| place.store(*letter, Relaxed));
    }

    fn keep(&self, card: &impl Stored) {
        let mut writer = save(card);
        let mut piece = [0; 64];
        let mut length = 0;
        loop {
            let count = writer.fill(&mut piece);
            let Some(room) = self.file.get(length..length + count).filter(|room| !room.is_empty()) else { break };
            room.iter().zip(piece).for_each(|(place, byte)| place.store(byte, Relaxed));
            length += count;
        }
        self.length.store(length as u32, Relaxed);
    }
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();
static PRESSED: Signal<CriticalSectionRawMutex, Key> = Signal::new();
static BACK: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// Whether the time is taken and nothing is drawn.
static IS_QUIET: AtomicBool = AtomicBool::new(false);

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    REPORT.start();
    let board = Board::take();
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    let panel = board.identity.panel;
    tasks.spawn(defmt::unwrap!(draw(board.display, panel, &shared.display_and_card)));
    tasks.spawn(defmt::unwrap!(press(board.keys)));
    tasks.spawn(defmt::unwrap!(answer(shared)));
    loop {
        asm::wfi();
        let mut last = DWT::cycle_count();
        while IS_QUIET.load(Relaxed) {
            let now = DWT::cycle_count();
            REPORT.waited.fetch_max(now.wrapping_sub(last), Relaxed);
            last = now;
        }
    }
}

/// A picture every 20 ms, and with each as long without a turn for anybody as the display takes on the chip for one, and
/// 1 ms to draw it. Its bus takes no time in the emulator.
#[embassy_executor::task]
async fn draw(wires: display::Wires, panel: Panel, bus: &'static Turns<DisplayAndCard>) {
    const A_PICTURE: u32 = 64 * 3000;
    let mut display = defmt::unwrap!(display::Display::start(wires, bus, panel).await);
    loop {
        defmt::unwrap!(display.show(bus.take().await, &Frame::new()));
        asm::delay(A_PICTURE);
        REPORT.pictures.fetch_add(1, Relaxed);
        Timer::after_millis(20).await;
        while IS_QUIET.load(Relaxed) {
            Timer::after_millis(20).await;
        }
    }
}

#[embassy_executor::task]
async fn press(wires: keys::Wires) {
    let mut keys = Keys::new(wires);
    let mut contacts = Contacts::default();
    loop {
        if contacts.is_at_rest() {
            keys.close().await;
        } else {
            Timer::after_millis(5).await;
        }
        if let Some((key, true)) = contacts.read(keys.closed()) {
            match key {
                Key::Back => BACK.signal(()),
                key => PRESSED.signal(key),
            }
        }
    }
}

/// The key was pressed for it.
struct Asked;

impl Permit for Asked {}

/// What happens with a card that was read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    Nothing,
    Be { quietly: bool },
    BeHalfway,
}

#[embassy_executor::task]
async fn answer(shared: &'static Shared) {
    // It is only for tasks that go on in one executor.
    let pool: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    // SAFETY: this is a task of the executor, which never goes.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    tasks.spawn(defmt::unwrap!(ports::random::run(pool, &shared.random)));
    let memory: Option<&'static mut _> = cortex_m::singleton!(
        : [[AtomicU32; 512]; 2] = [const { [const { AtomicU32::new(0) }; 512] }; 2]
    );
    let rings = &mut signals::Rings::new(defmt::unwrap!(memory));
    loop {
        let key = PRESSED.wait().await;
        // The turn ends with each key, so everything has to rest and to start again.
        let mut turn = shared.bench.take().await;
        let bench = &mut *turn;
        let near = Antenna::new(Parts {
            chip: nfc::Parts {
                wires: Wires {
                    spi: bench.spi.reborrow(),
                    clock: bench.spi_clock.reborrow(),
                    input: bench.spi_in.reborrow(),
                    output: bench.spi_out.reborrow(),
                },
                select: &mut bench.nfc_select,
                interrupt: bench.nfc_or_rfid.reborrow(),
                line: bench.line_2.reborrow(),
                line_interrupt: &mut bench.line_2_interrupt,
            },
            wires: nfc_card::Parts {
                timer: bench.timer_2.reborrow(),
                dma: signals::Dma {
                    first: bench.dma2_channel_1.reborrow(),
                    second: bench.dma2_channel_2.reborrow(),
                    rings: rings.reborrow(),
                },
            },
            urgent: &mut bench.urgent,
            random: pool,
        });
        let then = match key {
            Key::Up => Then::Be { quietly: false },
            Key::Left => Then::Be { quietly: true },
            Key::Down => Then::BeHalfway,
            _ => Then::Nothing,
        };
        let mut desk = Desk { near, then };
        REPORT.length.store(0, Relaxed);
        let read = match key {
            Key::Right => leave_halfway(&mut desk).await,
            _ => read(&mut desk).await,
        };
        REPORT.fault.store(read.map_or_else(|fault| fault as u32 + 1, |()| 0), Relaxed);
        REPORT.done.fetch_add(1, Relaxed);
    }
}

struct Desk<'b> {
    near: Antenna<'b>,
    then: Then,
}

impl Desk<'_> {
    /// Is the card that was read, if that was asked for.
    async fn be(&mut self, guise: Guise, card: &mut (dyn Card + Send)) -> Result<(), NearFault> {
        if self.then == Then::Nothing {
            return Ok(());
        }
        BACK.reset();
        REPORT.waited.store(0, Relaxed);
        REPORT.acts.store(1, Relaxed);
        if self.then == Then::BeHalfway {
            // Each time it is somewhere else in what a reader does.
            for step in 1..=400 {
                match select(self.near.act(&Asked, &guise, card), Timer::after_micros(step * 97)).await {
                    Either::First(fault) => return Err(fault),
                    Either::Second(()) => REPORT.left.fetch_add(1, Relaxed),
                };
            }
        }
        IS_QUIET.store(self.then == Then::Be { quietly: true }, Relaxed);
        let end = select(self.near.act(&Asked, &guise, card), BACK.wait()).await;
        IS_QUIET.store(false, Relaxed);
        REPORT.acts.store(0, Relaxed);
        match end {
            Either::First(fault) => Err(fault),
            Either::Second(()) => Ok(()),
        }
    }
}

/// Leaves a reading after a millisecond, the next one after two, and so on. Then it reads to the end.
async fn leave_halfway(desk: &mut Desk<'_>) -> Result<(), NearFault> {
    for millis in 1..=100 {
        match select(read(desk), Timer::after_millis(millis)).await {
            Either::First(read) => {
                read?;
                REPORT.ended.fetch_add(1, Relaxed);
            }
            Either::Second(()) => {
                REPORT.left.fetch_add(1, Relaxed);
            }
        }
    }
    REPORT.length.store(0, Relaxed);
    read(desk).await
}

/// Looks for a card of each family, and keeps the file of the first one.
async fn read(desk: &mut Desk<'_>) -> Result<(), NearFault> {
    let mut reader = a::Reader::new(());
    desk.near.talk(&mut reader).await?;
    if let (Some(Ok(())), Some(card)) = (reader.result(), reader.identity()) {
        return read_a(desk, *card).await;
    }

    let mut tag = oxiflipper_iso15693::Card::<[u8; 2560]>::new();
    let mut slix = Slix::new();
    let reading = oxiflipper_slix::Reading::new(&mut tag, &mut slix);
    let mut reader = oxiflipper_slix::Reader::looking_for(Opening::default(), reading);
    desk.near.talk(&mut reader).await?;
    if reader.result() == Some(Ok(())) {
        if let Some(saving) = oxiflipper_slix::Saving::new(&tag, &slix) {
            REPORT.keep(&saving);
        }
        return match Model::of(tag.uid) {
            Some(model) => {
                let mut chip = oxiflipper_slix::Chip::with(&mut tag, Nxp::new(model, &mut slix, 1));
                desk.be(Guise::V, &mut chip).await
            }
            None => Ok(()),
        };
    }

    let mut reader = b::Reader::new(());
    desk.near.talk(&mut reader).await?;
    if let (Some(Ok(())), Some(card)) = (reader.result(), reader.identity()) {
        REPORT.keep(&CardB(*card));
        return Ok(());
    }

    let mut card = oxiflipper_felica::Card::<[u8; 2880]>::new();
    let mut reader = oxiflipper_felica::Reader::new(oxiflipper_felica::Reading::new(&mut card));
    desk.near.talk(&mut reader).await?;
    if reader.result() == Some(Ok(())) {
        REPORT.keep(&oxiflipper_felica::Saving::new(&card));
        let identity = card.identity;
        let mut chip = oxiflipper_felica::Chip::new(&mut card, 1);
        let system = chip.system().unwrap_or(0xFFFF).to_be_bytes();
        return desk.be(Guise::F { system, number: identity.idm, abilities: identity.pmm }, &mut chip).await;
    }

    let mut reader = oxiflipper_st25tb::Reader::new(oxiflipper_st25tb::Reading::default());
    desk.near.talk(&mut reader).await?;
    if let (Some(Ok(())), Some(memory)) = (reader.result(), reader.dialog().memory()) {
        REPORT.keep(memory);
    }
    Ok(())
}

async fn read_a(desk: &mut Desk<'_>, card: a::Identity) -> Result<(), NearFault> {
    if !card.has_blocks() {
        let mut card = oxiflipper_ultralight::Card::new();
        let mut reader = a::Reader::new(oxiflipper_ultralight::Reading::new(&mut card));
        desk.near.talk(&mut reader).await?;
        if reader.result() == Some(Ok(())) {
            REPORT.keep(&card);
            let identity = card.identity;
            if card.model() == oxiflipper_ultralight::Model::UltralightC {
                // One that run.py knows, because the card gives its own to nobody.
                (0..4).for_each(|at: u8| card.set(44 + u16::from(at), [0, 1, 2, 3].map(|byte| at * 4 + byte)));
            }
            let mut chip = a::Chip::new(identity, oxiflipper_ultralight::Emulated::new(&mut card, 1));
            desk.be(Guise::A(identity), &mut chip).await?;
        }
        return Ok(());
    }

    let mut room = [0; 2880];
    let mut reader =
        a::Reader::new(Asking::new(oxiflipper_desfire::Reading::new(oxiflipper_desfire::Memory::new(&mut room))));
    desk.near.talk(&mut reader).await?;
    let memory = reader.dialog().talk().memory();
    if memory.version().is_some_and(|version| version.generation().is_some()) {
        if reader.result() == Some(Ok(())) {
            let card = CardA { identity: card, ats: reader.dialog().ats().clone() };
            REPORT.keep(&oxiflipper_desfire::Saved(&card, memory));
        }
        return Ok(());
    }

    let mut tag = oxiflipper_type4::Tag::new(&mut room);
    let mut reader = a::Reader::new(Asking::new(oxiflipper_type4::Reading::new(&mut tag)));
    desk.near.talk(&mut reader).await?;
    if reader.result() == Some(Ok(())) {
        let ats = reader.dialog().ats().clone();
        REPORT.keep(&tag);
        let mut chip = a::Chip::new(card, Answering::new(ats, oxiflipper_type4::Emulated::new(&mut tag)));
        desk.be(Guise::A(card), &mut chip).await?;
    }
    Ok(())
}
