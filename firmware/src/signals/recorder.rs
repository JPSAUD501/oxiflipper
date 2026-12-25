// SPDX-License-Identifier: GPL-3.0-only

use core::{future::poll_fn, task::Poll};

use embassy_futures::{select::select, yield_now};
use embassy_stm32::{
    Peri,
    dma::{Channel, ReadableRingBuffer, Request, TransferOptions},
    gpio::Flex,
    pac::{
        self,
        timer::vals::{CcmrInputCcs, Ckd, FilterValue},
    },
    peripherals::{DMA2_CH1, TIM2},
    timer::{Ch1, Ch2, Ch3, Ch4, Dma as TimerDma},
};
use embassy_time::Timer;
use oxiflipper_edges::{Edges, Heard, Inbox};
use oxiflipper_signal::Level;

use super::{Clocked, Dma, LENGTH, RINGS};
use crate::interrupts::Interrupts;

/// Which input of TIM2 a signal comes in on, and how.
pub(super) struct Input {
    /// Counted from 0. The channel of the same number takes the time when the input rises, and its neighbor when it falls.
    pub channel: usize,
    /// The level of the input when the light is on, the radio hears something, or the field is loaded.
    pub high: Level,
    pub filter: Filter,
    /// The register that says what is behind an input, if it is no pin.
    pub remap: u32,
}

pub(super) enum Filter {
    None,
    /// A level that is shorter is no level. Both ends of a longer one come this much later, so its length is right.
    Micros16,
}

/// Takes down when a pin rises and falls, and tells it as pulses.
///
/// There is room for 128 of each. If whoever listens comes back too late for that, it hears [`Heard::Lost`] and then what
/// follows.
pub struct Recorder<'b> {
    _pin: Flex<'b>,
    rose: ReadableRingBuffer<'b, u32>,
    fell: ReadableRingBuffer<'b, u32>,
    /// It stops after the rings.
    _timer: Clocked<'b, TIM2>,
    channel: usize,
    edges: Edges,
    patience: u32,
    /// All edges up to this time are in `edges`.
    now: u32,
}

impl<'b> Recorder<'b> {
    /// `patience` is how many microseconds of nothing are a silence.
    pub(super) fn new(timer: Peri<'b, TIM2>, dma: Dma<'b>, pin: Flex<'b>, input: Input, patience: u32) -> Self {
        let timer = Clocked::new(timer);
        let Input { channel, high, filter, remap } = input;
        let neighbor = channel ^ 1;
        let registers = pac::TIM2;
        registers.psc().write_value(63);
        registers.arr().write_value(u32::MAX);
        registers.or().write_value(remap);
        registers.egr().write(|w| w.set_ug(true));
        registers.ccmr_input(channel / 2).write(|w| {
            // The names are of the last two channels: its own input, and the one of its neighbor.
            w.set_ccs(channel % 2, CcmrInputCcs::Ti4);
            w.set_ccs(neighbor % 2, CcmrInputCcs::Ti3);
            if let Filter::Micros16 = filter {
                w.set_icf(channel % 2, FilterValue::FdtsDiv32N8);
            }
        });
        registers.cr1().write(|w| w.set_ckd(Ckd::Div4));
        registers.ccer().write(|w| w.set_ccp(neighbor, true));
        registers.dier().write(|w| {
            w.set_ccde(channel, true);
            w.set_ccde(neighbor, true);
        });

        let (rose, fell) = match high {
            Level::High => (channel, neighbor),
            Level::Low => (neighbor, channel),
        };
        let (rose, fell) = ((rose, request(rose, &dma.first)), (fell, request(fell, &dma.first)));
        // SAFETY: the rings are never freed, and nobody else has the channels that they belong to.
        let mut recorder = unsafe {
            Self {
                _pin: pin,
                rose: ring(0, Channel::new(dma.first, Interrupts), rose),
                fell: ring(1, Channel::new(dma.second, Interrupts), fell),
                _timer: timer,
                channel,
                edges: Edges::new(),
                patience,
                now: 0,
            }
        };
        recorder.rose.start();
        recorder.fell.start();
        registers.cr1().modify(|w| w.set_cen(true));
        recorder.listen(true);
        recorder
    }

    /// What comes next. Dropped halfway, it loses nothing.
    pub async fn hear(&mut self) -> Heard {
        loop {
            if !self.edges.is_hungry()
                && let Some(pulse) = self.edges.next(self.now)
            {
                return Heard::Pulse(pulse);
            }
            // A signal without an end keeps nobody else waiting.
            yield_now().await;
            // The rings can only have more than what there was until now.
            self.now = pac::TIM2.cnt().read().wrapping_sub(2);
            let is_whole = take(&mut self.rose, &mut self.edges.rose) && take(&mut self.fell, &mut self.edges.fell);
            if !is_whole {
                self.lose();
                return Heard::Lost;
            }
            if let Some(pulse) = self.edges.next(self.now) {
                return Heard::Pulse(pulse);
            }
            if self.edges.is_silence(self.now, self.patience) {
                return Heard::Silence;
            }
            self.more().await;
        }
    }

    /// Comes back when there may be more, and before a ring can be full.
    async fn more(&mut self) {
        let mut is_new = true;
        let half = poll_fn(|context| {
            self.rose.set_waker(context.waker());
            self.fell.set_waker(context.waker());
            let is_filling = |ring: &mut ReadableRingBuffer<'_, u32>| ring.len().is_ok_and(|len| len < LENGTH / 2);
            let has_time = is_filling(&mut self.rose) && is_filling(&mut self.fell);
            if core::mem::take(&mut is_new) && has_time { Poll::Pending } else { Poll::Ready(()) }
        });
        select(half, Timer::after_millis(5)).await;
    }

    /// Starts again with nothing, and with both rings at the same edge.
    fn lose(&mut self) {
        self.listen(false);
        self.rose.clear();
        self.fell.clear();
        self.edges.lose();
        self.listen(true);
    }

    fn listen(&mut self, is_on: bool) {
        pac::TIM2.ccer().modify(|w| {
            w.set_cce(self.channel, is_on);
            w.set_cce(self.channel ^ 1, is_on);
        });
    }
}

/// Whether the ring still had all that came.
fn take(ring: &mut ReadableRingBuffer<'_, u32>, inbox: &mut Inbox) -> bool {
    match ring.read(inbox.space()) {
        Ok((count, _)) => {
            inbox.came(count);
            true
        }
        Err(_) => false,
    }
}

/// # Safety
///
/// Only for whoever has the DMA channel of that number.
unsafe fn ring<'b>(
    number: usize,
    dma: Channel<'b>,
    (channel, request): (usize, Request),
) -> ReadableRingBuffer<'b, u32> {
    let from = pac::TIM2.ccr(channel).as_ptr();
    // SAFETY: it is this one's while the channel is, and an atomic number can be written to.
    unsafe {
        let ring = &mut *(RINGS[number].as_ptr() as *mut [u32; LENGTH]);
        // It has no size, so it is nowhere.
        let table = core::ptr::NonNull::dangling().as_mut();
        ReadableRingBuffer::new(dma, request, from, ring, table, TransferOptions::default())
    }
}

fn request(channel: usize, dma: &Peri<'_, DMA2_CH1>) -> Request {
    match channel {
        0 => TimerDma::<TIM2, Ch1>::request(&**dma),
        1 => TimerDma::<TIM2, Ch2>::request(&**dma),
        2 => TimerDma::<TIM2, Ch3>::request(&**dma),
        _ => TimerDma::<TIM2, Ch4>::request(&**dma),
    }
}
