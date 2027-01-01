// SPDX-License-Identifier: GPL-3.0-only

//! The two lines of the NFC chip as plain wires, for what it has no words for: a card of ISO15693, or one of type A with a
//! parity of its own.
//!
//! TIM2 does both sides, one at a time. It takes the time at which the interrupt line rises, and DMA puts it in a ring. Then
//! it makes the edges of an answer: each time it goes around, one channel of DMA gives it the time to the next edge, and
//! another one changes the data line, which no timer reaches. So no edge waits for the core, and a pause of a reader is
//! neither late nor lost while the core is busy. TIM1, TIM16 and TIM17 are left alone, and the speaker with them.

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
    dma::{Channel as Dma, Priority, Transfer, TransferOptions},
    pac::{
        GPIOA, GPIOB, TIM2 as TIMER,
        gpio::{regs::Bsrr, vals::Moder},
        timer::vals::CcmrInputCcs,
    },
    peripherals::TIM2,
    rcc,
    timer::{Ch3, Dma as CaptureDma, UpDma},
};
use embassy_time::{Duration, Timer, with_timeout};
use oxiflipper_nfc::Cycles;
use oxiflipper_st25r3916::{Load, Moment};

use super::nfc::{BEATS, CYCLES, Clock, sleep};
use crate::{bench::Rise, interrupts::Interrupts, signals, turns::reset};

/// Pin 5 of port B, the data line to the chip.
const OUT: usize = 5;
/// Pin 2 of port A, the interrupt line of the chip. It is the third input of the timer, by this number.
const IN: usize = 2;
const THIRD: usize = 2;
const TIMER_2: u8 = 1;

/// What the wires take of the bench.
pub struct Parts<'b> {
    pub timer: Peri<'b, TIM2>,
    pub dma: signals::Dma<'b>,
    /// The same as [`nfc`](super::nfc::nfc) has.
    pub rise: &'b Rise,
}

/// When the line rose, in counts of the timer. DMA puts them in the ring. Two are 19 microseconds apart or more, so one of
/// 512 places is not full for 10 milliseconds.
struct Pauses<'b> {
    ring: &'b [AtomicU32],
    catching: Transfer<'b>,
    /// The next one to be told.
    at: usize,
}

impl Pauses<'_> {
    fn next(&mut self) -> Option<u32> {
        let written = (self.ring.len() - self.catching.get_remaining_transfers() as usize) % self.ring.len();
        if self.at == written {
            return None;
        }
        let count = self.ring.get(self.at)?.load(Relaxed);
        self.at = (self.at + 1) % self.ring.len();
        Some(count)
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
    /// While they are open and nothing is played.
    pauses: Option<Pauses<'b>>,
    timer: Peri<'b, TIM2>,
    dma: signals::Dma<'b>,
    rise: &'b Rise,
    has_copy: bool,
}

impl<'b> Wires<'b> {
    pub fn new(parts: Parts<'b>, clock: Clock) -> Self {
        let Parts { mut timer, dma, rise } = parts;
        reset(&mut timer);
        Self { clock, zero: 0, pauses: None, timer, dma, rise, has_copy: false }
    }

    /// Whether B3 gets what the data line gets. Whoever says so has that pin.
    pub fn copy(&mut self, has_copy: bool) {
        self.has_copy = has_copy;
    }

    fn catch(&mut self) -> Pauses<'b> {
        let mut options = TransferOptions::default();
        options.circular = true;
        options.priority = Priority::VeryHigh;
        // Who waits is woken by the line itself.
        options.complete_transfer_ir = false;
        let ring = self.dma.rings.first();
        let request = CaptureDma::<TIM2, Ch3>::request(&*self.dma.first);
        // SAFETY: only one of the two is used at a time, because whoever plays lets go of this one first. The memory is there
        // for ever, and nobody else writes to it while this has the channel.
        let catching = unsafe {
            let channel = Dma::new(self.dma.first.clone_unchecked(), Interrupts);
            signals::read(channel, request, TIMER.ccr(THIRD), ring, options)
        };
        Pauses { ring, catching, at: 0 }
    }
}

impl oxiflipper_st25r3916::Wires for Wires<'_> {
    // The start of an answer has to be worked out by then. In the emulator, 77 microseconds pass from the last pause of a
    // question until the timer runs, and this is only the end of them.
    const LEAD: Cycles = Cycles::micros(60);

    fn open(&mut self) {
        start_again(&mut self.timer);
        // The one before has to let go of the channel first.
        self.pauses = None;
        self.pauses = Some(self.catch());
        TIMER.arr().write_value(u32::MAX);
        TIMER.egr().write(|w| w.set_ug(true));
        // The name is of the last input. For the third one it is its own too.
        TIMER.ccmr_input(THIRD / 2).write(|w| w.set_ccs(THIRD % 2, CcmrInputCcs::Ti4));
        TIMER.ccer().write(|w| w.set_cce(THIRD, true));
        TIMER.dier().write(|w| w.set_ccde(THIRD, true));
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
        self.pauses = None;
    }

    async fn pause(&mut self, until: Moment) -> Option<Moment> {
        let pauses = self.pauses.as_mut()?;
        // The interrupt of the line wakes this. By the time that it is polled the ring has the pause, which takes a few
        // beats to get there.
        let next = poll_fn(|context| {
            self.rise.waits.register(context.waker());
            pauses.next().map_or(Poll::Pending, Poll::Ready)
        });
        let count = match select(next, sleep(self.clock.now(), until)).await {
            Either::First(count) => count,
            Either::Second(()) => pauses.next()?,
        };
        Some(self.clock.moment(self.zero.wrapping_add(count)))
    }

    async fn play(&mut self, at: Moment, load: Load<'_>) {
        let start = self.clock.beats(at);
        self.pauses = None;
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
        let ring = self.dma.rings.first();
        let mut score = Score::new(load);
        score.fill(ring, 0);
        let edges = if self.has_copy { &EDGES_TWICE } else { &EDGES };
        // SAFETY: none of the memory is ever freed. Nobody else has the ring while this has the channels, nor the timer,
        // and the last register changes no other pin, but for the copy, which is this one's too.
        let (gaps, _edges) = unsafe {
            (
                channels.0.write_raw(requests.0, ring as *const _ as *const [u32], TIMER.arr().as_ptr(), waking),
                channels.1.write_raw(requests.1, edges, GPIOB.bsrr().as_ptr().cast::<u32>(), turning),
            )
        };
        let mut playing = Playing { gaps, length: ring.len() };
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
                score.fill(ring, piece);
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
/// The same with the copy, on pin 3 of the same port.
static EDGES_TWICE: [u32; 2] = [1 << OUT | 1 << 3, LOW.0 | 1 << (16 + 3)];

/// The ring has the gaps after each edge, a beat shorter, as the timer wants them. It is
/// written in pieces, and behind the last one is a gap without an end. A timer that is faster than the core stops there,
/// with the line low.
const PIECES: usize = 8;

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
    fn fill(&mut self, ring: &[AtomicU32], piece: usize) {
        let length = ring.len() / PIECES;
        let [first, others @ ..] = &ring[piece * length..][..length] else { return };
        let gap = self.gap();
        others.iter().for_each(|place| place.store(self.gap(), Relaxed));
        ring[(piece + 1) % PIECES * length].store(ENDLESS, Relaxed);
        fence(SeqCst);
        first.store(gap, Relaxed);
    }
}

/// The timer at work. The line is low and stays low after it.
struct Playing<'a> {
    gaps: Transfer<'a>,
    /// Of the ring.
    length: usize,
}

impl Playing<'_> {
    /// The one that the next gap is in.
    fn piece(&self) -> usize {
        (self.length - self.gaps.get_remaining_transfers() as usize) % self.length / (self.length / PIECES)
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
