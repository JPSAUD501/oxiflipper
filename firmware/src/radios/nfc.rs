// SPDX-License-Identifier: GPL-3.0-only

//! The wires and the clock of the NFC chip, for its driver in `crates/st25r3916`.
//!
//! The clock is the cycle counter. It costs no timer, and the interrupt of the line reads it at once, so a moment is
//! exact however late a task gets to it. A reader can wait longer than it asked for, so its waits are on the clock of the
//! tasks, which counts in steps of 31 microseconds.

use core::{
    cell::Cell,
    convert::Infallible,
    future::poll_fn,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    task::Poll,
};

use cortex_m::peripheral::DWT;
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    Peri,
    gpio::{Input, Level, Output, Pull},
    interrupt::typelevel as vector,
    mode::Blocking,
    pac::{EXTI, GPIOA, SPI1, SYSCFG, exti::regs::Lines},
    peripherals::{self, EXTI2, PA2, PA5, PB4, PB5},
    spi::{Config, MODE_1, Spi, mode::Master},
    time::Hertz,
};
use embassy_sync::waitqueue::AtomicWaker;
use embassy_time::{Duration, TICK_HZ, Timer};
use embedded_hal::spi::{ErrorType, Operation, SpiDevice};
use oxiflipper_header::Moment as Time;
use oxiflipper_nfc::Cycles;
use oxiflipper_st25r3916::{Line, Moment, Radio};

use crate::{
    header::edges,
    interrupts::{Direct, Running},
    turns::{hold, reset},
};

/// What the chip takes of the bench.
pub struct Parts<'b> {
    pub spi: Peri<'b, peripherals::SPI1>,
    pub spi_clock: Peri<'b, PA5>,
    pub spi_in: Peri<'b, PB4>,
    pub spi_out: Peri<'b, PB5>,
    pub select: &'b mut Output<'static>,
    pub interrupt: Peri<'b, PA2>,
    pub line: Peri<'b, EXTI2>,
    pub line_interrupt: &'b mut Direct<vector::EXTI2>,
}

/// The chip. Its first job sets it up, and it rests after each one.
pub type Nfc<'b> = Radio<Bus<'b>, Rises<'b>>;

pub fn nfc(parts: Parts<'_>, clock: Clock) -> Nfc<'_> {
    let Parts { spi: mut port, spi_clock, spi_in, spi_out, select, interrupt, line, line_interrupt } = parts;
    // Whoever had it before may have left it on.
    reset(&mut port);
    let mut config = Config::default();
    config.mode = MODE_1;
    // The chip takes 10 MHz, and this is the next lower one that comes out of 64 MHz.
    config.frequency = Hertz::mhz(8);
    let spi = Spi::new_blocking(port, spi_clock, spi_out, spi_in, config);
    // Embassy only does it with the first transfer.
    SPI1.cr1().modify(|w| w.set_spe(true));
    Radio::new(Bus { _spi: spi, select }, Rises::new(clock, interrupt, line, line_interrupt))
}

/// The SPI, while the chip has it for itself. An answer of a card takes a dozen short transfers, and Embassy spends more on
/// starting one than it takes on the wire, so the bytes go through the registers here.
pub struct Bus<'b> {
    /// It keeps the clock of the part and the pins.
    _spi: Spi<'b, Blocking, Master>,
    select: &'b mut Output<'static>,
}

impl Bus<'_> {
    /// Sends one byte for each that it takes in, without a gap in between, and is over with the last bit.
    fn pass(&mut self, length: usize, next: impl Fn(usize) -> u8, mut take: impl FnMut(usize, u8)) {
        /// What the part keeps until it is read.
        const ROOM: usize = 4;
        let (mut sent, mut taken) = (0, 0);
        while taken < length {
            let state = SPI1.sr().read();
            if state.txe() && sent < length && sent - taken < ROOM {
                SPI1.dr8().write_value(next(sent));
                sent += 1;
            }
            if state.rxne() {
                take(taken, SPI1.dr8().read());
                taken += 1;
            }
        }
    }
}

impl ErrorType for Bus<'_> {
    type Error = Infallible;
}

impl SpiDevice for Bus<'_> {
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Infallible> {
        self.select.set_low();
        for operation in operations {
            match operation {
                Operation::Read(bytes) => self.pass(bytes.len(), |_| 0, |at, byte| bytes[at] = byte),
                Operation::Write(bytes) => self.pass(bytes.len(), |at| bytes[at], |_, _| {}),
                Operation::Transfer(read, write) => self.pass(
                    read.len().max(write.len()),
                    |at| write.get(at).copied().unwrap_or(0),
                    |at, byte| {
                        if let Some(room) = read.get_mut(at) {
                            *room = byte;
                        }
                    },
                ),
                Operation::TransferInPlace(bytes) => {
                    let bytes = Cell::from_mut(&mut **bytes).as_slice_of_cells();
                    self.pass(bytes.len(), |at| bytes[at].get(), |at, byte| bytes[at].set(byte));
                }
                Operation::DelayNs(nanoseconds) => cortex_m::asm::delay(nanoseconds.div_ceil(15)),
            }
        }
        // The last bit is in, and this is the rest of its beat.
        while SPI1.sr().read().bsy() {}
        self.select.set_high();
        Ok(())
    }
}

const LINE: usize = 2;

/// How many cycles of the field pass in how many beats of the core.
pub(super) const CYCLES: u64 = 339;
pub(super) const BEATS: u64 = 1600;
const SECOND: u64 = Cycles::millis(1000).0 as u64;
const _: () = assert!(64_000_000 * CYCLES == SECOND * BEATS);

/// Counts the cycles of a field, whoever makes it.
#[derive(Clone, Copy)]
pub struct Clock {
    /// The moments count from here.
    start: Time,
}

impl Clock {
    pub fn new() -> Self {
        Self { start: edges::now() }
    }

    pub(super) fn now(self) -> Moment {
        let now = edges::now();
        self.at(now.beats, now)
    }

    /// The moment of these beats, which were not long ago.
    pub(super) fn moment(self, beats: u32) -> Moment {
        self.at(beats, edges::now())
    }

    /// The beats of a moment that is not far from now.
    pub(super) fn beats(self, moment: Moment) -> u32 {
        let now = edges::now();
        let ahead = moment.since(self.at(now.beats, now)).0 as i32;
        now.beats.wrapping_add((i64::from(ahead) * BEATS as i64 / CYCLES as i64) as u32)
    }

    fn at(self, beats: u32, now: Time) -> Moment {
        let ago = now.beats.wrapping_sub(beats);
        let beats = now.beats_since(self.start).saturating_sub(ago.into());
        // What does not fit is a round of the moments.
        Moment((beats * CYCLES / BEATS) as u32)
    }
}

/// When the line last rose, in beats of the core.
static ROSE: AtomicU32 = AtomicU32::new(0);
static RISEN: AtomicWaker = AtomicWaker::new();

/// Runs in the interrupt.
fn note() {
    ROSE.store(DWT::cycle_count(), Relaxed);
    EXTI.pr(0).write_value(Lines(1 << LINE));
    RISEN.wake();
}

/// The interrupt line of the chip, with the moments when it rose.
pub struct Rises<'b> {
    clock: Clock,
    // Before the pin, which rises when it is given back.
    _running: Running<'b, vector::EXTI2>,
    _line: Peri<'b, EXTI2>,
    _pin: Pin<'b>,
}

impl<'b> Rises<'b> {
    fn new(clock: Clock, pin: Peri<'b, PA2>, line: Peri<'b, EXTI2>, interrupt: &'b mut Direct<vector::EXTI2>) -> Self {
        const PORT_A: u8 = 0;
        let pin = Pin::new(pin);
        // For a line that is high already, and does not rise.
        ROSE.store(DWT::cycle_count(), Relaxed);
        cortex_m::interrupt::free(|_| {
            // The keys are in the same registers.
            SYSCFG.exticr(LINE / 4).modify(|w| w.set_exti(LINE % 4, PORT_A));
            EXTI.rtsr(0).modify(|w| w.set_line(LINE, true));
            EXTI.ftsr(0).modify(|w| w.set_line(LINE, false));
            EXTI.pr(0).write_value(Lines(1 << LINE));
            EXTI.cpu(0).imr(0).modify(|w| w.set_line(LINE, true));
        });
        Self { clock, _running: interrupt.run(note), _line: line, _pin: pin }
    }
}

impl Line for Rises<'_> {
    fn now(&self) -> Moment {
        self.clock.now()
    }

    async fn rise(&mut self, until: Option<Moment>) -> Option<Moment> {
        let rise = poll_fn(|context| {
            RISEN.register(context.waker());
            if is_high() { Poll::Ready(ROSE.load(Relaxed)) } else { Poll::Pending }
        });
        let beats = match until {
            None => rise.await,
            Some(until) => match select(rise, sleep(self.now(), until)).await {
                Either::First(beats) => beats,
                Either::Second(()) => return None,
            },
        };
        Some(self.clock.moment(beats))
    }

    async fn wait(&mut self, until: Moment) {
        sleep(self.now(), until).await;
    }
}

pub(super) async fn sleep(now: Moment, until: Moment) {
    if now.has_reached(until) {
        return;
    }
    let ticks = (u64::from(until.since(now).0) * TICK_HZ).div_ceil(SECOND);
    // One more, because the one that goes on now is not whole.
    Timer::after(Duration::from_ticks(ticks + 1)).await;
}

fn is_high() -> bool {
    GPIOA.idr().read().idr(LINE).to_bits() != 0
}

/// It pulls at the antenna of RFID while nobody else has it, as the bench leaves it.
struct Pin<'b>(Peri<'b, PA2>);

impl<'b> Pin<'b> {
    fn new(mut pin: Peri<'b, PA2>) -> Self {
        // It stays an input until this is dropped.
        core::mem::forget(Input::new(pin.reborrow(), Pull::Down));
        Self(pin)
    }
}

impl Drop for Pin<'_> {
    fn drop(&mut self) {
        hold(self.0.reborrow(), Level::High);
    }
}
