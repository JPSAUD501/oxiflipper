// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use embassy_stm32::{
    Peri,
    peripherals::{PA1, PB2, TIM2},
};
use oxiflipper_ports::{Copies, Ear, Heard, Late};
use oxiflipper_signal::Pulse;

use crate::signals::{
    Comparator, Dma, Lane, Pin17, Taken,
    subghz::{Air, Pin, Quiet, Sender},
};

/// Where a signal can go beside the radio, when the job asks for it.
#[derive(Default)]
pub struct Outlets<'b> {
    /// None while the speaker is somebody else's. Whoever runs the job takes the bench first and the speaker then, and
    /// has [`Hears::tend`](crate::speaker::Hears::tend) go on beside the job.
    pub speaker: Option<&'b dyn Fn(Pulse)>,
    pub pin_17: Option<Pin17<'b>>,
}

/// The processor's end of the data pin of a chip, and what hears and drives it: TIM2 and the channels of the bench. As an
/// ear it only reads the pin.
///
/// To send goes `ready`, the order to the chip, `drive`, pulses, `leave`, the end of the order, and `Ear::rest`. So the pin
/// always has one who holds it low when the chip is on the air, and never two who drive it.
pub struct DataWire<'b> {
    timer: Peri<'b, TIM2>,
    pin: Pin<'b>,
    lane: &'b Lane<'b>,
    outlets: &'b Outlets<'b>,
    copies: Copies,
    /// How many microseconds of nothing are a silence, while somebody listens.
    silence: Option<u32>,
    doing: Doing<'b>,
}

/// In each, what gives the lane back goes last.
#[allow(clippy::large_enum_variant, reason = "there is no heap, and one job has it")]
enum Doing<'b> {
    Nothing,
    Listening(Air<'b>, Taken<'b>),
    Ready(Quiet<'b>, Dma<'b>, Taken<'b>),
    Sending(Sender<'b>, Taken<'b>),
    Leaving(#[expect(dead_code, reason = "it holds the pin low")] Quiet<'b>, #[expect(dead_code)] Taken<'b>),
}

impl<'b> DataWire<'b> {
    /// Of the chip inside.
    pub fn new(timer: Peri<'b, TIM2>, pin: Peri<'b, PA1>, lane: &'b Lane<'b>, outlets: &'b Outlets<'b>) -> Self {
        Self::of(timer, Pin::Inside(pin), lane, outlets)
    }

    /// The one of a module on the header, beside this one. Only one of the two listens or sends at a time.
    pub fn beside(&self, pin: Peri<'b, PB2>, comparator: &'b Comparator<'b>) -> Self {
        // SAFETY: each uses the timer only while it has the lane, which one of them has at a time.
        let timer = unsafe { self.timer.clone_unchecked() };
        Self::of(timer, Pin::Header(pin, comparator), self.lane, self.outlets)
    }

    /// Of the chip inside, and of a module on the header.
    pub fn both(
        timer: Peri<'b, TIM2>,
        inside: Peri<'b, PA1>,
        (outside, comparator): (Peri<'b, PB2>, &'b Comparator<'b>),
        lane: &'b Lane<'b>,
        outlets: &'b Outlets<'b>,
    ) -> (Self, Self) {
        let inside = Self::new(timer, inside, lane, outlets);
        let outside = inside.beside(outside, comparator);
        (inside, outside)
    }

    fn of(timer: Peri<'b, TIM2>, pin: Pin<'b>, lane: &'b Lane<'b>, outlets: &'b Outlets<'b>) -> Self {
        Self { timer, pin, lane, outlets, copies: Copies::default(), silence: None, doing: Doing::Nothing }
    }

    fn speaker(&self) -> Option<&'b dyn Fn(Pulse)> {
        self.outlets.speaker.filter(|_| self.copies.on_speaker)
    }

    /// # Safety
    ///
    /// Only what is in `doing` may have them, and with it the lane.
    unsafe fn pin_17(&self) -> Option<Pin17<'b>> {
        let Pin17 { pin, high, low } = self.outlets.pin_17.as_ref().filter(|_| self.copies.on_pin)?;
        // SAFETY: the caller sees to it.
        unsafe { Some(Pin17 { pin: pin.clone_unchecked(), high: high.clone_unchecked(), low: low.clone_unchecked() }) }
    }

    fn begin(&mut self) {
        let (Doing::Nothing, Some(silence)) = (&self.doing, self.silence) else { return };
        // SAFETY: only what is in `doing` has the timer and the pin, and there is nothing in it. It is dropped before what
        // gives the lane back.
        unsafe {
            if let Some((dma, taken)) = self.lane.take() {
                let (timer, pin) = (self.timer.clone_unchecked(), self.pin.clone_unchecked());
                let air = Air::new(timer, dma, pin, silence, self.pin_17());
                self.doing = Doing::Listening(air, taken);
            }
        }
    }

    fn take(&mut self) -> Doing<'b> {
        core::mem::replace(&mut self.doing, Doing::Nothing)
    }
}

impl Ear for DataWire<'_> {
    fn listen(&mut self, silence: u32) {
        self.rest();
        self.silence = Some(silence);
        self.begin();
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        self.begin();
        let Doing::Listening(air, _) = &mut self.doing else {
            self.lane.wake_when_free(cx);
            return Poll::Pending;
        };
        let heard = air.poll_hear(cx, into);
        if let (Poll::Ready(Heard::Pulses(count)), Some(speaker)) = (&heard, self.speaker()) {
            into[..*count].iter().copied().for_each(speaker);
        }
        heard
    }

    fn rest(&mut self) {
        (self.silence, self.doing) = (None, Doing::Nothing);
    }
}

impl DataWire<'_> {
    /// Where the signal goes as well from the next time on that it listens or sends.
    pub fn copy_to(&mut self, copies: Copies) {
        self.copies = copies;
    }

    /// Stops to listen, and holds the pin low, but so weakly that the chip can still drive it. False when somebody else has
    /// what it takes to send.
    pub fn ready(&mut self) -> bool {
        self.rest();
        // SAFETY: as in `begin`.
        unsafe {
            if let Some((dma, taken)) = self.lane.take() {
                self.doing = Doing::Ready(Quiet::new(self.pin.clone_unchecked()), dma, taken);
            }
        }
        matches!(self.doing, Doing::Ready(..))
    }

    /// The chip is on the air, and has let go of the pin.
    pub fn drive(&mut self) {
        self.doing = match self.take() {
            // SAFETY: as in `begin`, and one that is ready has no timer.
            Doing::Ready(quiet, dma, taken) => unsafe {
                let sender = Sender::new(quiet, self.timer.clone_unchecked(), dma, self.speaker(), self.pin_17());
                Doing::Sending(sender, taken)
            },
            other => other,
        };
    }

    /// As [`Emitter::poll_play`](oxiflipper_ports::Emitter::poll_play).
    pub fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        match &mut self.doing {
            Doing::Sending(sender, _) => sender.poll_play(cx, pulses),
            _ => Poll::Ready(Err(Late)),
        }
    }

    /// As [`Emitter::poll_left`](oxiflipper_ports::Emitter::poll_left).
    pub fn poll_left(&mut self, cx: &mut Context<'_>, micros: u32) -> Poll<Result<(), Late>> {
        match &mut self.doing {
            Doing::Sending(sender, _) => sender.poll_left(cx, micros),
            _ => Poll::Ready(Err(Late)),
        }
    }

    /// Ends the signal, also in the middle of a pulse, and holds the pin as `ready` does.
    pub fn leave(&mut self) {
        self.doing = match self.take() {
            Doing::Sending(sender, taken) => Doing::Leaving(sender.stop(), taken),
            other => other,
        };
    }
}
