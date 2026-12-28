// SPDX-License-Identifier: GPL-3.0-only

//! The antenna of RFID as a coil.

#![expect(dead_code, reason = "no job reads a card yet")]

use core::task::{Context, Poll, ready};

use embassy_stm32::{
    Peri,
    peripherals::{COMP1, PA2, PA15, PB13, PB14, PC5, TIM1, TIM2},
};
use embassy_time::Duration;
use oxiflipper_edges::{PER_MICRO, field::Watch};
use oxiflipper_ports::{Coil, Heard, Late};
use oxiflipper_signal::{Carrier, Pulse};

use crate::{
    bench::Silent,
    header::scope,
    signals::{
        Dma, Ear, Lane, Listener, Taken, now,
        rfid::{Card, Field, Gaps},
        wake_after,
    },
};

/// In microseconds. A card never stops, so this is when there is none.
const NO_CARD: u32 = 50_000;

/// What the bench has for it.
pub struct Parts<'b> {
    pub timer_1: Peri<'b, TIM1>,
    pub timer_2: Peri<'b, TIM2>,
    pub out: &'b mut Silent<PB13>,
    pub pull: Peri<'b, PA2>,
    /// The contact of the iButton, which is on the same antenna.
    pub contact: Peri<'b, PB14>,
    /// The waves of a reader's field.
    pub clock: Peri<'b, PA15>,
    pub comparator: Peri<'b, COMP1>,
    pub input: Peri<'b, PC5>,
}

/// Reads and writes cards in a field of its own, and is a card in the field of a reader. The field is on from `listen` or
/// `start_write` to `rest`, and at no other time.
///
/// It can have any carrier from 10 kHz to 1 MHz that is off for a part of each wave. With another one there is no field, so
/// it hears nothing, and says [`Late`] to the first gaps. It says that too while another port of the same job has the lane, and
/// a card waits for it.
///
/// After [`Late`] it can go on: the next pulses are a new start, and the field stayed on.
///
/// A reader is told from its waves, which are counted while this is a card, whether it talks or not. While its own field is
/// on, nothing else can be felt, so there it says that there is none.
pub struct RfidCoil<'b> {
    parts: Parts<'b>,
    lane: &'b Lane<'b>,
    doing: Doing<'b>,
}

#[expect(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
enum Doing<'b> {
    Nothing,
    Raised(Raised<'b>),
    Loading {
        /// The first of the two goes first. None while somebody else has the lane.
        card: Option<(Card<'b>, Taken<'b>)>,
        watch: Watch,
        /// Pulses came too late, and whoever gives them does not know yet.
        was_late: bool,
    },
}

/// With a field of its own.
struct Raised<'b> {
    /// It goes before the field, and the first of the two goes first.
    work: Option<(Work<'b>, Taken<'b>)>,
    /// While it hears.
    copy: Option<scope::Heard>,
    field: Field<'b>,
}

#[expect(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
enum Work<'b> {
    Hearing(Listener<'b>),
    Writing(Gaps<'b>),
}

impl<'b> RfidCoil<'b> {
    /// The rings of the lane need 1024 places. A card that turns the phase of a field fills half of one every 16 us, so they
    /// last for 32 ms, and the longest picture fits in between.
    pub fn new(parts: Parts<'b>, lane: &'b Lane<'b>) -> Self {
        Self { parts, lane, doing: Doing::Nothing }
    }

    fn raise(&mut self, carrier: Carrier) {
        self.rest();
        // SAFETY: nothing of the last time is left.
        let field = unsafe { self.parts.field(carrier) };
        self.have(field);
    }

    fn have(&mut self, field: Option<Field<'b>>) {
        self.doing = field.map_or(Doing::Nothing, |field| Doing::Raised(Raised { work: None, copy: None, field }));
    }

    fn begin_card(&mut self) {
        let Self { parts, lane, doing: Doing::Loading { card: card @ None, .. } } = self else { return };
        // SAFETY: this is the only one, and it gives the lane back last.
        *card = unsafe { lane.take().map(|(dma, taken)| (parts.card(dma), taken)) };
    }

    fn begin_card_again(&mut self) {
        if let Doing::Loading { card, .. } = &mut self.doing {
            *card = None;
        }
        self.begin_card();
    }
}

/// # Safety
///
/// What each of these makes has to be gone before the same one makes another, and `card` goes with neither of the others.
impl<'b> Parts<'b> {
    unsafe fn field(&mut self, carrier: Carrier) -> Option<Field<'b>> {
        let out: *mut _ = self.out;
        // SAFETY: the caller sees to it.
        unsafe {
            let (pull, contact) = (self.pull.clone_unchecked(), self.contact.clone_unchecked());
            Field::new(self.timer_1.clone_unchecked(), &mut *out, pull, contact, carrier)
        }
    }

    unsafe fn bare(&mut self) -> Option<Field<'b>> {
        let out: *mut _ = self.out;
        // SAFETY: the caller sees to it.
        unsafe {
            let (pull, contact) = (self.pull.clone_unchecked(), self.contact.clone_unchecked());
            Field::bare(self.timer_1.clone_unchecked(), &mut *out, pull, contact)
        }
    }

    unsafe fn listener(&self, dma: Dma<'b>) -> Listener<'b> {
        // SAFETY: the caller sees to it.
        let ear = unsafe {
            Ear {
                timer: self.timer_2.clone_unchecked(),
                dma,
                comparator: self.comparator.clone_unchecked(),
                pin: self.input.clone_unchecked(),
            }
        };
        ear.listen(NO_CARD)
    }

    unsafe fn card(&self, dma: Dma<'b>) -> Card<'b> {
        // SAFETY: the caller sees to it.
        unsafe {
            let (clock, pull) = (self.clock.clone_unchecked(), self.pull.clone_unchecked());
            Card::new(self.timer_2.clone_unchecked(), dma, clock, pull, self.contact.clone_unchecked())
        }
    }
}

impl<'b> Raised<'b> {
    /// None while somebody else has the lane.
    fn hearing(&mut self, parts: &Parts<'b>, lane: &'b Lane<'b>) -> Option<&mut Listener<'b>> {
        if !matches!(self.work, Some((Work::Hearing(_), _))) {
            self.work = None;
            self.field.set_writing(false);
            self.copy = scope::Heard::new();
            // SAFETY: only `work` has any of it, which is empty, and gives the lane back last.
            self.work = unsafe { lane.take().map(|(dma, taken)| (Work::Hearing(parts.listener(dma)), taken)) };
        }
        match &mut self.work {
            Some((Work::Hearing(listener), _)) => Some(listener),
            _ => None,
        }
    }

    /// The same.
    fn writing(&mut self, lane: &'b Lane<'b>) -> Option<&mut Gaps<'b>> {
        if !matches!(self.work, Some((Work::Writing(_), _))) {
            (self.work, self.copy) = (None, None);
            // SAFETY: as above.
            self.work = unsafe { lane.take() }.map(|(dma, taken)| (Work::Writing(self.field.gaps(dma)), taken));
        }
        match &mut self.work {
            Some((Work::Writing(gaps), _)) => Some(gaps),
            _ => None,
        }
    }
}

impl Coil for RfidCoil<'_> {
    fn listen(&mut self, field: Carrier) {
        self.raise(field);
        self.read_on();
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        let Self { parts, lane, doing: Doing::Raised(raised) } = self else { return Poll::Pending };
        if let Some(listener) = raised.hearing(parts, lane) {
            return listener.poll_hear(cx, into);
        }
        lane.wake_when_free(cx);
        Poll::Pending
    }

    fn start_write(&mut self, field: Carrier) {
        self.raise(field);
        if let Doing::Raised(raised) = &mut self.doing {
            raised.field.set_writing(true);
        }
    }

    fn start_bare(&mut self) -> bool {
        self.rest();
        // SAFETY: nothing of the last time is left.
        let field = unsafe { self.parts.bare() };
        self.have(field);
        if let Doing::Raised(raised) = &mut self.doing {
            raised.field.set_writing(true);
        }
        matches!(self.doing, Doing::Raised(_))
    }

    fn poll_write(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        let Doing::Raised(raised) = &mut self.doing else { return Poll::Ready(Err(Late)) };
        let Some(gaps) = raised.writing(self.lane) else { return Poll::Ready(Err(Late)) };
        let taken = ready!(gaps.poll_write(cx, pulses));
        if taken.is_err() {
            raised.work = None;
        }
        Poll::Ready(taken)
    }

    fn poll_written(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Late>> {
        let Doing::Raised(raised) = &mut self.doing else { return Poll::Ready(Err(Late)) };
        let Some((Work::Writing(gaps), _)) = &mut raised.work else { return Poll::Ready(Ok(())) };
        let written = ready!(gaps.poll_over(cx));
        raised.work = None;
        Poll::Ready(written)
    }

    fn read_on(&mut self) {
        // Not only when it is asked, because the comparator needs a while.
        if let Self { parts, lane, doing: Doing::Raised(raised) } = self {
            raised.hearing(parts, lane);
        }
    }

    fn start_load(&mut self) {
        self.rest();
        self.doing = Doing::Loading { card: None, watch: Watch::new(now()), was_late: false };
        self.begin_card();
    }

    fn poll_load(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.begin_card();
        let Doing::Loading { card: Some((loading, _)), was_late, .. } = &mut self.doing else {
            // Nobody hears a card while the lane is with somebody else, so it is not late either.
            self.lane.wake_when_free(cx);
            return Poll::Pending;
        };
        if core::mem::take(was_late) {
            return Poll::Ready(Err(Late));
        }
        let taken = ready!(loading.poll_load(cx, pulses));
        if taken.is_err() {
            self.begin_card_again();
        }
        Poll::Ready(taken)
    }

    fn poll_reader(&mut self, cx: &mut Context<'_>, known: bool) -> Poll<bool> {
        self.begin_card();
        let is_there = match &mut self.doing {
            Doing::Loading { card: Some((card, _)), watch, was_late } => {
                let now = now();
                let is_there = watch.look(card.waves(), now);
                let left = watch.next_look().saturating_sub(now);
                wake_after(cx, Duration::from_micros(left / u64::from(PER_MICRO)));
                // The timer goes round without a pulse then, and its count says nothing.
                if card.is_late(cx) {
                    *was_late = true;
                    self.begin_card_again();
                }
                is_there
            }
            Doing::Loading { card: None, .. } => {
                self.lane.wake_when_free(cx);
                return Poll::Pending;
            }
            Doing::Nothing | Doing::Raised(_) => false,
        };
        if is_there == known { Poll::Pending } else { Poll::Ready(is_there) }
    }

    fn frequency(&self) -> Option<u32> {
        match &self.doing {
            Doing::Loading { watch, .. } => watch.frequency(),
            Doing::Nothing | Doing::Raised(_) => None,
        }
    }

    fn rest(&mut self) {
        self.doing = Doing::Nothing;
    }
}
