// SPDX-License-Identifier: GPL-3.0-only

//! Puts what hears a reader of doors on trial, while something as long as a picture keeps every task waiting.
//! scripts/door-test/run.py runs it in the emulator, and holds a key on the contact. The reader on the two wires is a more
//! urgent task here, which pulls them down and lets them go, as nothing else in the emulator does it to the microsecond.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use cortex_m::{asm, peripheral::DWT};
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{interrupt, interrupt::InterruptExt, interrupt::Priority, pac, pac::gpio::vals};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer, with_deadline, with_timeout};
use heapless::Vec;
use oxiflipper_header::{Bits, Pin, Unread};
use oxiflipper_ports::{AtDoor, DoorCode, DoorNews, Holder, Taken};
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
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/ports/reader.rs"]
mod port;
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
use header::{
    door::{Door, Said, WIRES},
    edges::News,
    owner::{self, Ask, Brings, Lost, Parts},
};
use port::DoorPort;
use report::Findings;
use shared::Shared;

static TASKS: InterruptExecutor = InterruptExecutor::new();
/// Before every task, and after the interrupts that hear the wires.
static OUTSIDE: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { TASKS.on_interrupt() }
}

#[interrupt]
fn QUADSPI() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { OUTSIDE.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let board = Board::take();
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    interrupt::QUADSPI.set_priority(Priority::P12);
    OUTSIDE.start(interrupt::QUADSPI).spawn(defmt::unwrap!(read_cards()));
    let tasks = TASKS.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(keep_waiting()));
    tasks.spawn(defmt::unwrap!(try_all(shared)));
    loop {
        asm::wfi();
    }
}

/// What the reader says on the two wires.
#[derive(Clone, Copy)]
struct Card {
    value: u64,
    count: u32,
    /// Between two falls, in microseconds.
    gap: u32,
    wrong: Wrong,
}

#[derive(Clone, Copy)]
enum Wrong {
    Nothing,
    /// This bit never comes.
    Without(u32),
    /// The other wire falls with this bit too.
    Both(u32),
}

/// Two cards, 30 ms apart, or one.
#[derive(Clone, Copy)]
struct Order {
    cards: [Option<Card>; 2],
    /// For how many milliseconds from the first bit on no task runs.
    stall: u32,
}

static ORDER: Signal<CriticalSectionRawMutex, Order> = Signal::new();
static CARDS: Signal<CriticalSectionRawMutex, [Option<Card>; 2]> = Signal::new();

/// Nobody else has a turn for 8 of 16 ms, which is the longest that a task of the firmware may take.
#[embassy_executor::task]
async fn keep_waiting() {
    loop {
        let stall = ORDER.try_take().map(|order| {
            CARDS.signal(order.cards);
            order.stall
        });
        let start = DWT::cycle_count();
        while DWT::cycle_count().wrapping_sub(start) < stall.unwrap_or(8) * 64_000 {}
        Timer::after_millis(8).await;
    }
}

#[embassy_executor::task]
async fn read_cards() {
    loop {
        for card in CARDS.wait().await.into_iter().flatten() {
            read(card).await;
            Timer::after_millis(30).await;
        }
    }
}

async fn read(card: Card) {
    let (clock, start) = (DWT::cycle_count(), Instant::now());
    for place in 0..card.count {
        let after = place * card.gap;
        if card.gap > 500 {
            Timer::at(start + Duration::from_micros(after.into())).await;
        } else {
            while DWT::cycle_count().wrapping_sub(clock) < after * 64 {}
        }
        let wire = if card.value >> ((card.count - 1 - place) % 64) & 1 == 1 { Pin::A7 } else { Pin::A4 };
        match card.wrong {
            Wrong::Without(other) if other == place => {}
            Wrong::Both(other) if other == place => fall(&[Pin::A4, Pin::A7]),
            _ => fall(&[wire]),
        }
    }
}

/// As short as the ones of the fastest readers.
fn fall(wires: &[Pin]) {
    wires.iter().for_each(|&wire| hold(wire, vals::Pupdr::PullDown));
    asm::delay(64 * 20);
    wires.iter().for_each(|&wire| hold(wire, vals::Pupdr::PullUp));
}

/// From outside, for the driver leaves the wires alone.
fn hold(wire: Pin, pull: vals::Pupdr) {
    let place = if wire == Pin::A4 { 4 } else { 7 };
    cortex_m::interrupt::free(|_| pac::GPIOA.pupdr().modify(|w| w.set_pupdr(place, pull)));
}

const fn card(value: u64, count: u32, gap: u32) -> Card {
    Card { value, count, gap, wrong: Wrong::Nothing }
}

/// Longer than it takes to ask for the pins again.
const LOST: Duration = Duration::from_millis(500);

/// run.py holds the same one there.
const KEY: DoorCode = DoorCode { value: 0x01A1_B2C3_D4E5_F68F, bits: 64, is_key: true };

async fn code(door: &mut AtDoor<'_>) -> DoorCode {
    loop {
        if let DoorNews::Code(code) = door.news().await {
            return code;
        }
    }
}

/// Plays it, and gives all that came until long after.
async fn hear(door: &mut AtDoor<'_>, order: Order) -> Vec<DoorCode, 32> {
    let mut heard = Vec::new();
    ORDER.signal(order);
    let end = Instant::now() + Duration::from_millis(600);
    while let Ok(code) = with_deadline(end, code(door)).await {
        _ = heard.push(code);
    }
    heard
}

/// The same from the driver, which says what was wrong too, and without the key.
async fn hear_wrong(door: &mut Door<'_>, card: Card, stall: u32) -> Vec<Said, 4> {
    let mut heard = Vec::new();
    ORDER.signal(Order { cards: [Some(card), None], stall });
    let end = Instant::now() + Duration::from_millis(600);
    while let Ok(said) = with_deadline(end, core::future::poll_fn(|cx| door.poll_hear(cx))).await {
        if !matches!(said, Said::Key(_)) {
            _ = heard.push(said);
        }
    }
    heard
}

#[embassy_executor::task]
async fn try_all(shared: &'static Shared) {
    let mut found = Findings;
    let mut bench = shared.bench.take().await;
    let brings = Brings::bench(&mut bench);
    let is_free = |pin| owner::user(Parts::pin(pin)).is_none();
    let news = News::new();
    // SAFETY: both are of this test, which drops them.
    let mut port = unsafe { DoorPort::new(Some(brings), &news) };
    {
        let other = defmt::unwrap!(Ask::new("other", Parts::pin(Pin::B3)).lend().ok());
        let other = defmt::unwrap!(other.await.ok());
        let key = other.with(brings).pin(Pin::OneWire);
        found.is("it does not begin while another has pin 17", key.is_ok() && AtDoor::begin(&mut port, false).is_err());
        found.is("and has no pin after that", is_free(Pin::A4) && is_free(Pin::A7));
    }
    {
        let other = defmt::unwrap!(Ask::new("other", Parts::pin(Pin::A4)).lend().ok());
        let other = defmt::unwrap!(other.await.ok());
        let who = AtDoor::begin(&mut port, false).map(|_| ()).map_err(|taken| taken.by);
        found.is("it says who has pin 4", who.is_err_and(|by| by.as_str() == "other"));
        let door = AtDoor::begin(&mut port, true);
        found.is("and takes it over when the person says so", door.is_ok() && other.lost().await == Lost::TakenAway);
    }
    {
        let mut door = defmt::unwrap!(AtDoor::begin(&mut port, false).ok());
        [Pin::A4, Pin::A7].iter().for_each(|&wire| hold(wire, vals::Pupdr::PullUp));

        // The script gives the key once this runs.
        let end = Instant::now() + Duration::from_secs(20);
        let key = with_deadline(end, code(&mut door)).await.ok();
        found.is("a key on the contact", key == Some(KEY));

        {
            let other = defmt::unwrap!(Ask::new("other", Parts::pin(Pin::A4)).taking_over(true).lend().ok());
            let news = with_timeout(LOST, door.news()).await;
            let who = Taken { by: Holder::of("other"), is_cable: false };
            found.is("it says who takes a wire", news == Ok(DoorNews::Taken(who)));
            found.is("and nothing comes after that", with_timeout(LOST, door.news()).await.is_err());
            found.is("and it lets go", with_timeout(LOST, other).await.is_ok_and(|loan| loan.is_ok()));
        }
        found.is("it is back when that one is gone", with_timeout(LOST, code(&mut door)).await == Ok(KEY));

        let orders = [
            ("26 bits, 1 ms apart", card(0x216_611E, 26, 1_000), None, 8),
            ("37 bits, 200 us apart", card(0x15_5AA5_0FF1, 37, 200), None, 8),
            ("64 bits, 2 ms apart", card(0x8123_4567_89AB_CDEF, 64, 2_000), None, 8),
            ("a key of a keypad", card(0xB, 4, 1_000), None, 8),
            ("two that nobody looked at for 80 ms", card(0x216_611E, 26, 300), Some(card(0xE1_23, 34, 500)), 80),
        ];
        for (what, first, second, stall) in orders {
            let heard = hear(&mut door, Order { cards: [Some(first), second], stall }).await;
            let wanted = [Some(first), second].into_iter().flatten();
            let wanted = wanted.map(|card| DoorCode { value: card.value, bits: card.count as u8, is_key: false });
            found.is(what, heard.iter().filter(|code| !code.is_key).copied().eq(wanted));
            found.is("  the key was there meanwhile", heard.contains(&KEY));
            found.is("  and no other", heard.iter().all(|code| !code.is_key || *code == KEY));
        }
    }
    let modes = pac::GPIOA.moder().read();
    let is_analog = [4, 7].into_iter().all(|place| modes.moder(place) == vals::Moder::Analog);
    found.is("the wires are let go of", is_analog && [Pin::A4, Pin::A7, Pin::OneWire].into_iter().all(is_free));

    {
        let loan = defmt::unwrap!(defmt::unwrap!(Ask::new("driver", WIRES).lend().ok()).await.ok());
        // SAFETY: as above, and the port does not listen any more.
        let mut door = defmt::unwrap!(unsafe { Door::new(&loan.with(brings), &news) }.ok());
        [Pin::A4, Pin::A7].iter().for_each(|&wire| hold(wire, vals::Pupdr::PullUp));
        let whole = card(0x216_611E, 26, 1_000);
        let ways = [
            ("one bit is lost in the middle", Card { wrong: Wrong::Without(12), ..whole }, 8, Unread::Lost),
            ("the first bit is lost", Card { wrong: Wrong::Without(0), ..whole }, 8, Unread::Length(25)),
            ("both wires at once", Card { wrong: Wrong::Both(9), ..whole }, 8, Unread::Mixed),
            ("70 bits", card(0x8123_4567_89AB_CDEF, 70, 1_000), 8, Unread::TooMany),
            ("more than there is room for", card(0, 300, 150), 60, Unread::Lost),
        ];
        for (what, card, stall, why) in ways {
            let heard = hear_wrong(&mut door, card, stall).await;
            found.is(what, heard[..] == [Said::NoCard(why)]);
        }
        let good = Said::Card(Bits { value: whole.value, count: 26 });
        found.is("and the next one is whole", hear_wrong(&mut door, whole, 8).await[..] == [good]);
    }
    found.end();
}
