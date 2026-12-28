// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::poll_fn,
    sync::atomic::AtomicU32,
    task::{Context, Poll},
};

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
use embassy_time::Duration;
use oxiflipper_edges::{self as edges, Edges, Inbox};
use oxiflipper_ports::Heard;
use oxiflipper_signal::{Level, Pulse};

use super::{Clocked, Dma, wake_after};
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
/// There is room for as many of each as a ring has places. If whoever listens comes back too late for that, it hears
/// [`Heard::Lost`] and then what follows.
pub struct Recorder<'b> {
    _pin: Flex<'b>,
    rose: ReadableRingBuffer<'b, u32>,
    fell: ReadableRingBuffer<'b, u32>,
    /// It stops after the rings.
    _timer: Clocked<'b, TIM2>,
    channel: usize,
    /// Of a ring.
    half: usize,
    edges: Edges,
    patience: u32,
    /// All edges up to this time are in `edges` or still in the rings.
    now: u32,
    /// None of them is in the rings.
    has_all: bool,
    /// Since the last look at the rings.
    had_others_a_turn: bool,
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
        let Dma { first, second, rings } = dma;
        let (rose, fell) = ((rose, request(rose, &first)), (fell, request(fell, &first)));
        // SAFETY: whoever has the channels has the rings, and their memory is there for ever.
        let mut recorder = unsafe {
            Self {
                _pin: pin,
                rose: ring(rings.first, Channel::new(first, Interrupts), rose),
                fell: ring(rings.second, Channel::new(second, Interrupts), fell),
                _timer: timer,
                channel,
                half: rings.length() / 2,
                edges: Edges::new(),
                patience,
                now: 0,
                has_all: false,
                had_others_a_turn: false,
            }
        };
        recorder.rose.start();
        recorder.fell.start();
        registers.cr1().modify(|w| w.set_cen(true));
        recorder.listen(true);
        recorder
    }

    /// What comes next. Dropped halfway, it loses nothing.
    pub async fn hear(&mut self) -> edges::Heard {
        let mut pulse = [Pulse::low(0)];
        match poll_fn(|cx| self.poll_hear(cx, &mut pulse)).await {
            Heard::Pulses(_) => edges::Heard::Pulse(pulse[0]),
            Heard::Silence => edges::Heard::Silence,
            Heard::Lost => edges::Heard::Lost,
        }
    }

    /// What was heard since the last time, or it wakes the task when there may be more. No time passes in it: it copies
    /// at most 32 edges of each ring.
    pub fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        let known = self.tell(into);
        if known > 0 || into.is_empty() {
            return Poll::Ready(Heard::Pulses(known));
        }
        // A signal without an end keeps nobody else waiting.
        if !self.had_others_a_turn {
            self.had_others_a_turn = true;
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        self.had_others_a_turn = false;
        if !self.look() {
            self.lose();
            return Poll::Ready(Heard::Lost);
        }
        let count = self.tell(into);
        if count > 0 {
            return Poll::Ready(Heard::Pulses(count));
        }
        if self.edges.is_silence(self.now, self.patience) {
            return Poll::Ready(Heard::Silence);
        }
        self.wake_when_more(cx);
        self.had_others_a_turn = true;
        Poll::Pending
    }

    /// Takes what there is room for out of the rings. Whether they still had all that came.
    fn look(&mut self) -> bool {
        // The rings can only have more than what there was until now.
        self.now = pac::TIM2.cnt().read().wrapping_sub(2);
        let rose = take(&mut self.rose, &mut self.edges.rose);
        let fell = take(&mut self.fell, &mut self.edges.fell);
        self.has_all = rose == Some(0) && fell == Some(0);
        rose.is_some() && fell.is_some()
    }

    /// The pulses that need no other look, and how many they are.
    fn tell(&mut self, into: &mut [Pulse]) -> usize {
        let mut count = 0;
        for place in into {
            // While there are more in a ring, the next edge can only be told from the first of both.
            let next = if self.has_all || !self.edges.is_hungry() { self.edges.next(self.now) } else { None };
            let Some(pulse) = next else { break };
            *place = pulse;
            count += 1;
        }
        count
    }

    /// Before a ring can be full.
    fn wake_when_more(&mut self, cx: &mut Context<'_>) {
        self.rose.set_waker(cx.waker());
        self.fell.set_waker(cx.waker());
        let half = self.half;
        let is_filling = |ring: &mut ReadableRingBuffer<'_, u32>| ring.len().is_ok_and(|length| length < half);
        if is_filling(&mut self.rose) && is_filling(&mut self.fell) {
            wake_after(cx, Duration::from_millis(5));
        } else {
            // DMA was at the half before it knew whom to wake.
            cx.waker().wake_by_ref();
        }
    }

    /// Starts again with nothing, and with both rings at the same edge.
    pub(super) fn lose(&mut self) {
        self.listen(false);
        self.rose.clear();
        self.fell.clear();
        // As in a look, so that the next one is not before it.
        self.edges.lose(pac::TIM2.cnt().read().wrapping_sub(2));
        self.listen(true);
    }

    fn listen(&mut self, is_on: bool) {
        pac::TIM2.ccer().modify(|w| {
            w.set_cce(self.channel, is_on);
            w.set_cce(self.channel ^ 1, is_on);
        });
    }
}

/// How many more there are, or none if the ring does not have all that came.
fn take(ring: &mut ReadableRingBuffer<'_, u32>, inbox: &mut Inbox) -> Option<usize> {
    let (count, more) = ring.read(inbox.space()).ok()?;
    inbox.came(count);
    Some(more)
}

/// # Safety
///
/// Only for whoever has the memory, which has to be there for as long as DMA goes on.
unsafe fn ring<'b>(
    memory: &'b [AtomicU32],
    dma: Channel<'b>,
    (channel, request): (usize, Request),
) -> ReadableRingBuffer<'b, u32> {
    let from = pac::TIM2.ccr(channel).as_ptr();
    // SAFETY: it is this one's, and an atomic number can be written to.
    unsafe {
        let ring = core::slice::from_raw_parts_mut(memory.as_ptr().cast_mut().cast(), memory.len());
        // It has no size, so it is nowhere.
        let table = core::ptr::NonNull::dangling().as_mut();
        ReadableRingBuffer::new(dma, request, from, ring, table, TransferOptions::default())
    }
}

pub(super) fn request(channel: usize, dma: &Peri<'_, DMA2_CH1>) -> Request {
    match channel {
        0 => TimerDma::<TIM2, Ch1>::request(&**dma),
        1 => TimerDma::<TIM2, Ch2>::request(&**dma),
        2 => TimerDma::<TIM2, Ch3>::request(&**dma),
        _ => TimerDma::<TIM2, Ch4>::request(&**dma),
    }
}
