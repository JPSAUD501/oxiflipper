// SPDX-License-Identifier: GPL-3.0-only

//! The infrared light as an emitter.

#![expect(dead_code, reason = "no job sends yet")]

use core::task::{Context, Poll};

use embassy_stm32::{
    Peri,
    peripherals::{PA7, PB9, TIM1},
};
use oxiflipper_ports::{Emitter, Late};
use oxiflipper_signal::{Carrier, Pulse};

use crate::{
    bench::Silent,
    signals::{
        Lane, Taken,
        infrared::{Light, Sending},
    },
};

/// Which light the person chose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lamp {
    /// The LEDs of the device.
    Inside,
    /// The module on the header. Whoever says so looked whether there is one, and gave it the 5 V.
    Module,
}

/// The light sends nothing before `start`, and nothing after `rest`. If it cannot send at all, it says [`Late`] to the first
/// pulses: when the ear of the same job still listens, when there is no such carrier, and when the module is asked for and
/// somebody else has its pin.
pub struct InfraredLight<'b> {
    timer: Peri<'b, TIM1>,
    inside: &'b mut Silent<PB9>,
    module: Option<Peri<'b, PA7>>,
    lane: &'b Lane<'b>,
    lamp: &'b dyn Fn() -> Lamp,
    /// The first of the two goes first.
    sending: Option<(Sending<'b>, Taken<'b>)>,
}

impl<'b> InfraredLight<'b> {
    /// `lamp` is asked each time that a signal starts.
    pub fn new(
        timer: Peri<'b, TIM1>,
        inside: &'b mut Silent<PB9>,
        module: Option<Peri<'b, PA7>>,
        lane: &'b Lane<'b>,
        lamp: &'b dyn Fn() -> Lamp,
    ) -> Self {
        Self { timer, inside, module, lane, lamp, sending: None }
    }

    fn begin(&mut self, carrier: Carrier) -> Option<(Sending<'b>, Taken<'b>)> {
        let inside: *mut _ = self.inside;
        // SAFETY: only what is made here has any of them. It is dropped before what gives the lane back, and before this
        // makes another one, so nobody else has them meanwhile.
        unsafe {
            let light = match (self.lamp)() {
                Lamp::Inside => Light::Inside(&mut *inside),
                Lamp::Module => Light::Module(self.module.as_ref()?.clone_unchecked()),
            };
            let (dma, taken) = self.lane.take()?;
            Some((Sending::new(self.timer.clone_unchecked(), dma, light, carrier)?, taken))
        }
    }
}

impl Emitter for InfraredLight<'_> {
    fn start(&mut self, carrier: Carrier) {
        self.rest();
        self.sending = self.begin(carrier);
    }

    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.sending.as_mut().map_or(Poll::Ready(Err(Late)), |(sending, _)| sending.poll_play(cx, pulses))
    }

    fn poll_left(&mut self, cx: &mut Context<'_>, microseconds: u32) -> Poll<Result<(), Late>> {
        self.sending.as_mut().map_or(Poll::Ready(Err(Late)), |(sending, _)| sending.poll_left(cx, microseconds))
    }

    fn rest(&mut self) {
        self.sending = None;
    }
}
