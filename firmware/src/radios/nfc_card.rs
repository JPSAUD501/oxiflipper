// SPDX-License-Identifier: GPL-3.0-only

//! The two lines of the NFC chip as plain wires, for what it has no words for: a card of ISO15693, or one of type A with a
//! parity of its own.
//!
//! TIM2 does both sides, one at a time. It takes down when the interrupt line rises, and it makes the edges of an answer:
//! each time it goes around, one channel of DMA gives it the time to the next edge, and another one changes the data line,
//! which no timer reaches. So no edge waits for the core. TIM1, TIM16 and TIM17 are left alone, and the speaker with them.

use core::{
    future::{Future, poll_fn},
    pin::Pin,
    sync::atomic::{
        AtomicU32,
        Ordering::{Relaxed, SeqCst},
        fence,
    },
    task::Poll,
};

use cortex_m::{interrupt, peripheral::DWT};
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    Peri,
    dma::{Channel as Dma, Transfer, TransferOptions},
    interrupt::typelevel as vector,
    pac::{
        GPIOA, GPIOB, TIM2 as TIMER,
        gpio::{regs::Bsrr, vals::Moder},
        timer::vals::CcmrInputCcs,
    },
    peripherals::TIM2,
    rcc,
    timer::UpDma,
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};
use embassy_time::{Duration, Timer, with_timeout};
use oxiflipper_nfc::Cycles;
use oxiflipper_st25r3916::{Load, Moment};

use super::nfc::{BEATS, CYCLES, Clock, sleep};
use crate::{
    interrupts::{Direct, Interrupts, Running},
    signals,
    turns::reset,
};

/// Pin 5 of port B, the data line to the chip.
const OUT: usize = 5;
/// Pin 2 of port A, the interrupt line of the chip. It is the third input of the timer, by this number.
const IN: usize = 2;
const THIRD: usize = 2;
const TIMER_2: u8 = 1;

/// What the wires take of the bench.
pub struct Parts<'b> {
    pub timer: Peri<'b, TIM2>,
    pub timer_interrupt: &'b mut Direct<vector::TIM2>,
    pub dma: signals::Dma<'b>,
}

/// When the line rose, in counts of the timer. Two pauses are 19 microseconds apart, so there is time for 300.
static PAUSES: Channel<CriticalSectionRawMutex, u32, 16> = Channel::new();

/// Runs in the interrupt.
fn catch() {
    if TIMER.sr().read().ccif(THIRD) {
        // Reading it clears the flag. A pause without a place is one that is missing in the question, which is none then.
        let _ = PAUSES.try_send(TIMER.ccr(THIRD).read());
    }
}

/// The timer as after a reset, with its clock.
fn start_again(timer: &mut Peri<'_, TIM2>) {
    reset(timer);
    rcc::enable_and_reset::<TIM2>();
}

/// The other half of what [`nfc`](super::nfc::nfc) gives, and they need the same clock.
pub struct Wires<'b> {
    clock: Clock,
    /// The beat of the core at which the timer began.
    zero: u32,
    // Before the timer, which it looks at.
    _running: Running<'b, vector::TIM2>,
    timer: Peri<'b, TIM2>,
    dma: signals::Dma<'b>,
}

impl<'b> Wires<'b> {
    pub fn new(parts: Parts<'b>, clock: Clock) -> Self {
        let Parts { mut timer, timer_interrupt, dma } = parts;
        reset(&mut timer);
        Self { clock, zero: 0, _running: timer_interrupt.run(catch), timer, dma }
    }
}

impl oxiflipper_st25r3916::Wires for Wires<'_> {
    // The start of an answer has to be worked out by then. In the emulator, 77 microseconds pass from the last pause of a
    // question until the timer runs, and this is only the end of them.
    const LEAD: Cycles = Cycles::micros(60);

    fn open(&mut self) {
        start_again(&mut self.timer);
        PAUSES.clear();
        TIMER.arr().write_value(u32::MAX);
        TIMER.egr().write(|w| w.set_ug(true));
        // The name is of the last input. For the third one it is its own too.
        TIMER.ccmr_input(THIRD / 2).write(|w| w.set_ccs(THIRD % 2, CcmrInputCcs::Ti4));
        TIMER.ccer().write(|w| w.set_cce(THIRD, true));
        TIMER.dier().write(|w| w.set_ccie(THIRD, true));
        GPIOB.bsrr().write_value(LOW);
        self.zero = interrupt::free(|_| {
            // Who has the SPI and the line cannot use them now, and other pins are in the same registers.
            GPIOB.moder().modify(|w| w.set_moder(OUT, Moder::Output));
            GPIOA.afr(IN / 8).modify(|w| w.set_afr(IN % 8, TIMER_2));
            GPIOA.moder().modify(|w| w.set_moder(IN, Moder::Alternate));
            TIMER.cr1().write(|w| w.set_cen(true));
            DWT::cycle_count().wrapping_sub(TIMER.cnt().read())
        });
    }

    fn close(&mut self) {
        interrupt::free(|_| {
            GPIOB.moder().modify(|w| w.set_moder(OUT, Moder::Alternate));
            GPIOA.moder().modify(|w| w.set_moder(IN, Moder::Input));
        });
        reset(&mut self.timer);
    }

    async fn pause(&mut self, until: Moment) -> Option<Moment> {
        match select(PAUSES.receive(), sleep(self.clock.now(), until)).await {
            Either::First(count) => Some(self.clock.moment(self.zero.wrapping_add(count))),
            Either::Second(()) => None,
        }
    }

    async fn play(&mut self, at: Moment, load: Load<'_>) {
        let start = self.clock.beats(at);
        let requests = (UpDma::<TIM2>::request(&*self.dma.first), UpDma::<TIM2>::request(&*self.dma.second));
        let mut channels =
            (Dma::new(self.dma.first.reborrow(), Interrupts), Dma::new(self.dma.second.reborrow(), Interrupts));
        let mut turning = TransferOptions::default();
        turning.circular = true;
        turning.complete_transfer_ir = false;
        let mut waking = turning;
        waking.half_transfer_ir = true;
        waking.complete_transfer_ir = true;

        // The timer is for the answer now, and hears no pause any more.
        start_again(&mut self.timer);
        let mut score = Score::new(load);
        score.fill(0);
        // SAFETY: none of the memory is ever freed. Nobody else has the ring while this has the channels, nor the timer,
        // and the last register changes no other pin.
        let (gaps, _edges) = unsafe {
            (
                channels.0.write_raw(requests.0, ring() as *const _ as *const [u32], TIMER.arr().as_ptr(), waking),
                channels.1.write_raw(requests.1, &EDGES, GPIOB.bsrr().as_ptr().cast::<u32>(), turning),
            )
        };
        let mut playing = Playing { gaps };
        TIMER.dier().write(|w| w.set_ude(true));
        interrupt::free(|_| {
            // Too late is now. The first round of the timer ends with the first edge, and each edge brings the length of
            // the round that began with it, long before that is over.
            let lead = (start.wrapping_sub(DWT::cycle_count()) as i32 - TO_START).max(1) as u32;
            TIMER.arr().write_value(lead);
            TIMER.cr1().write(|w| w.set_cen(true));
        });

        let mut piece = 1;
        loop {
            while !score.is_over && playing.has_room(piece) {
                score.fill(piece);
                piece = (piece + 1) % PIECES;
            }
            if score.is_over {
                break;
            }
            // The ring is over in little more than a millisecond, unless the timer stopped. Then the reader asks again.
            if with_timeout(Duration::from_millis(2), playing.room(piece)).await.is_err() {
                return;
            }
        }
        let end = start.wrapping_add(score.length);
        while let left @ 1.. = end.wrapping_sub(DWT::cycle_count()) as i32 {
            Timer::after_micros(left as u64 / 64 + 1).await;
        }
    }
}

/// About as many beats as it takes to start the timer.
const TO_START: i32 = 24;

const LOW: Bsrr = Bsrr(1 << (16 + OUT));
/// What DMA writes to the data line at the edges, in turn.
static EDGES: [u32; 2] = [1 << OUT, LOW.0];

/// The ring has the gaps after each edge, a beat shorter, as the timer wants them. It is
/// written in pieces, and behind the last one is a gap without an end. A timer that is faster than the core stops there,
/// with the line low.
const PIECES: usize = 8;

/// It belongs to the first of the two channels.
fn ring() -> &'static [AtomicU32] {
    &signals::RINGS[0]
}

const ENDLESS: u32 = u32::MAX;

/// A length that is no whole number of beats. The rest is in parts of [`CYCLES`].
#[derive(Clone, Copy)]
struct Length {
    beats: u32,
    rest: u32,
}

impl Length {
    const fn of(cycles: Cycles) -> Self {
        let parts = cycles.0 * BEATS as u32;
        Self { beats: parts / CYCLES as u32, rest: parts % CYCLES as u32 }
    }
}

/// An answer as gaps between its edges. The timer needs one every 38 beats in type A, so they are made with as little work
/// as it can be.
struct Score<'a> {
    load: Load<'a>,
    pulse: Length,
    half: Length,
    /// How many edges a half of a bit has that is not silent.
    edges: u32,
    /// The next half of a bit.
    at: usize,
    /// How many edges are left in this one.
    left: u32,
    /// What did not make a whole beat until now, in the same parts.
    rest: u32,
    /// In beats, of all gaps until now.
    length: u32,
    is_over: bool,
}

impl<'a> Score<'a> {
    /// The first half of an answer is never silent, and its first edge is the start.
    fn new(load: Load<'a>) -> Self {
        let (pulse, half) = (load.pulse(), load.half_length());
        let edges = half.0 / pulse.0;
        Self {
            load,
            pulse: Length::of(pulse),
            half: Length::of(half),
            edges,
            at: 1,
            left: edges - 1,
            rest: 0,
            length: 0,
            is_over: false,
        }
    }

    /// The next gap, or the endless one after the last edge.
    fn gap(&mut self) -> u32 {
        let mut beats = self.pulse.beats;
        self.rest += self.pulse.rest;
        if self.left == 0 {
            loop {
                match self.load.half(self.at) {
                    None => {
                        self.is_over = true;
                        return ENDLESS;
                    }
                    Some(true) => break,
                    Some(false) => {
                        beats += self.half.beats;
                        self.rest += self.half.rest;
                    }
                }
                self.at += 1;
            }
            self.at += 1;
            self.left = self.edges;
        }
        self.left -= 1;
        while let Some(rest) = self.rest.checked_sub(CYCLES as u32) {
            self.rest = rest;
            beats += 1;
        }
        self.length += beats;
        beats - 1
    }

    /// Writes a piece, so that the timer sees all of it or nothing.
    fn fill(&mut self, piece: usize) {
        let length = ring().len() / PIECES;
        let [first, others @ ..] = &ring()[piece * length..][..length] else { return };
        let gap = self.gap();
        others.iter().for_each(|place| place.store(self.gap(), Relaxed));
        ring()[(piece + 1) % PIECES * length].store(ENDLESS, Relaxed);
        fence(SeqCst);
        first.store(gap, Relaxed);
    }
}

/// The timer at work. The line is low and stays low after it.
struct Playing<'a> {
    gaps: Transfer<'a>,
}

impl Playing<'_> {
    /// The one that the next gap is in.
    fn piece(&self) -> usize {
        let length = ring().len();
        (length - self.gaps.get_remaining_transfers() as usize) % length / (length / PIECES)
    }

    /// Whether this piece can be written. One stays free, because its first gap is where the timer would stop.
    fn has_room(&self, piece: usize) -> bool {
        (piece + 1) % PIECES != self.piece()
    }

    /// Waits for that. It is looked at when DMA gets to the middle of the ring, and to its end.
    async fn room(&mut self, piece: usize) {
        poll_fn(|context| {
            // It never ends. This is how it wakes a task.
            let _ = Pin::new(&mut self.gaps).poll(context);
            if self.has_room(piece) { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }
}

impl Drop for Playing<'_> {
    fn drop(&mut self) {
        TIMER.cr1().write_value(Default::default());
        TIMER.dier().write_value(Default::default());
        GPIOB.bsrr().write_value(LOW);
    }
}
