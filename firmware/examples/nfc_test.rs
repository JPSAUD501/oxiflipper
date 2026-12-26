// SPDX-License-Identifier: GPL-3.0-only

//! Reads NFC cards through the port, while the display draws. scripts/nfc-test/run.py runs it in the emulator, puts one
//! card after the other on the back, and compares each with the file that this makes of it.
//!
//! The field is only on after a key: OK reads a card, and Right reads it many times and leaves halfway.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    ops::Deref,
    sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::{Either, select};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_design::{Frame, Key};
use oxiflipper_nfc::{
    a, b,
    blocks::{Asking, CardA, CardB},
    file::{Stored, save},
};
use oxiflipper_parts::{identity::Panel, keys::Contacts};
use oxiflipper_ports::NearFault;
use oxiflipper_slix::{Opening, Slix};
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
}
#[path = "../src/placed.rs"]
mod placed;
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
use ports::near::Antenna;
use radios::{nfc::Parts, spi::Wires};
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
        // SAFETY: the arena has 136 KB at an address that suits any number, nothing else is in it, and whatever it starts
        // with is a value of these.
        unsafe { &_arena_start }
    }
}

impl Report {
    fn start(&self) {
        let counts = [&self.done, &self.fault, &self.left, &self.ended, &self.pictures, &self.length];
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
    tasks.spawn(defmt::unwrap!(answer(&shared.bench)));
    loop {
        asm::wfi();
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
            PRESSED.signal(key);
        }
    }
}

#[embassy_executor::task]
async fn answer(bench: &'static Turns<Bench>) {
    loop {
        let key = PRESSED.wait().await;
        // The turn ends with each key, so everything has to rest and to start again.
        let mut turn = bench.take().await;
        let bench = &mut *turn;
        let mut near = Antenna::new(Parts {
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
        });
        REPORT.length.store(0, Relaxed);
        let read = match key {
            Key::Ok => read(&mut near).await,
            Key::Right => leave_halfway(&mut near).await,
            _ => Ok(()),
        };
        REPORT.fault.store(read.map_or_else(|fault| fault as u32 + 1, |()| 0), Relaxed);
        REPORT.done.fetch_add(1, Relaxed);
    }
}

/// Leaves a reading after a millisecond, the next one after two, and so on. Then it reads to the end.
async fn leave_halfway(near: &mut Antenna<'_>) -> Result<(), NearFault> {
    for millis in 1..=100 {
        match select(read(near), Timer::after_millis(millis)).await {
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
    read(near).await
}

/// Looks for a card of each family, and keeps the file of the first one.
async fn read(near: &mut Antenna<'_>) -> Result<(), NearFault> {
    let mut reader = a::Reader::new(());
    near.talk(&mut reader).await?;
    if let (Some(Ok(())), Some(card)) = (reader.result(), reader.identity()) {
        return read_a(near, *card).await;
    }

    let mut tag = oxiflipper_iso15693::Card::<[u8; 2560]>::new();
    let mut slix = Slix::new();
    let reading = oxiflipper_slix::Reading::new(&mut tag, &mut slix);
    let mut reader = oxiflipper_slix::Reader::looking_for(Opening::default(), reading);
    near.talk(&mut reader).await?;
    if reader.result() == Some(Ok(())) {
        if let Some(saving) = oxiflipper_slix::Saving::new(&tag, &slix) {
            REPORT.keep(&saving);
        }
        return Ok(());
    }

    let mut reader = b::Reader::new(());
    near.talk(&mut reader).await?;
    if let (Some(Ok(())), Some(card)) = (reader.result(), reader.identity()) {
        REPORT.keep(&CardB(*card));
        return Ok(());
    }

    let mut card = oxiflipper_felica::Card::<[u8; 2880]>::new();
    let mut reader = oxiflipper_felica::Reader::new(oxiflipper_felica::Reading::new(&mut card));
    near.talk(&mut reader).await?;
    if reader.result() == Some(Ok(())) {
        REPORT.keep(&oxiflipper_felica::Saving::new(&card));
        return Ok(());
    }

    let mut reader = oxiflipper_st25tb::Reader::new(oxiflipper_st25tb::Reading::default());
    near.talk(&mut reader).await?;
    if let (Some(Ok(())), Some(memory)) = (reader.result(), reader.dialog().memory()) {
        REPORT.keep(memory);
    }
    Ok(())
}

async fn read_a(near: &mut Antenna<'_>, card: a::Identity) -> Result<(), NearFault> {
    if !card.has_blocks() {
        let mut card = oxiflipper_ultralight::Card::new();
        let mut reader = a::Reader::new(oxiflipper_ultralight::Reading::new(&mut card));
        near.talk(&mut reader).await?;
        if reader.result() == Some(Ok(())) {
            REPORT.keep(&card);
        }
        return Ok(());
    }

    let mut room = [0; 2880];
    let mut reader =
        a::Reader::new(Asking::new(oxiflipper_desfire::Reading::new(oxiflipper_desfire::Memory::new(&mut room))));
    near.talk(&mut reader).await?;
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
    near.talk(&mut reader).await?;
    if reader.result() == Some(Ok(())) {
        REPORT.keep(&tag);
    }
    Ok(())
}
