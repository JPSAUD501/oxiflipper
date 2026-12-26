// SPDX-License-Identifier: GPL-3.0-only

//! The infrared receiver as an ear.

#![expect(dead_code, reason = "no job listens yet")]

use core::task::{Context, Poll};

use embassy_stm32::{
    Peri,
    peripherals::{PA0, TIM2},
};
use oxiflipper_ports::{Ear, Heard};
use oxiflipper_signal::Pulse;

use crate::signals::{Lane, Recorder, Taken, infrared};

/// The same job can have the light too. While that sends, this one hears nothing, and it begins once the light is off.
pub struct InfraredEar<'b> {
    timer: Peri<'b, TIM2>,
    pin: Peri<'b, PA0>,
    lane: &'b Lane<'b>,
    /// How many microseconds of dark are a silence, while somebody listens.
    silence: Option<u32>,
    /// None while the light has the lane. The first of the two goes first.
    listening: Option<(Recorder<'b>, Taken<'b>)>,
}

impl<'b> InfraredEar<'b> {
    pub fn new(timer: Peri<'b, TIM2>, pin: Peri<'b, PA0>, lane: &'b Lane<'b>) -> Self {
        Self { timer, pin, lane, silence: None, listening: None }
    }

    fn begin(&mut self) {
        if self.listening.is_some() {
            return;
        }
        self.listening = self.silence.and_then(|silence| {
            // SAFETY: only the recorder has any of them. It is dropped before what gives the lane back, and before this makes
            // another one, so nobody else has them meanwhile.
            unsafe {
                let (dma, taken) = self.lane.take()?;
                Some((infrared::hear(self.timer.clone_unchecked(), dma, self.pin.clone_unchecked(), silence), taken))
            }
        });
    }
}

impl Ear for InfraredEar<'_> {
    fn listen(&mut self, silence: u32) {
        self.rest();
        self.silence = Some(silence);
        // Not only when it is asked, because what comes before that counts too.
        self.begin();
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        self.begin();
        if let Some((recorder, _)) = &mut self.listening {
            return recorder.poll_hear(cx, into);
        }
        self.lane.wake_when_free(cx);
        Poll::Pending
    }

    fn rest(&mut self) {
        (self.silence, self.listening) = (None, None);
    }
}
