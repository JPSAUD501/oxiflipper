// SPDX-License-Identifier: GPL-3.0-only

//! The infrared light as an emitter.

#![allow(dead_code, reason = "no task of the firmware runs a job yet")]

use core::task::{Context, Poll, ready};

use embassy_stm32::{
    Peri,
    peripherals::{PA7, PB9, TIM1},
};
use oxiflipper_ports::{Emitter, Late};
use oxiflipper_signal::{Carrier, Pulse};

use super::pins::{Kept, Shining};
use crate::{
    bench::Silent,
    header::{Lent, owner::Loan},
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
    /// The module on the header. Whoever says so took its pin, looked whether there is one, and gave it the 5 V.
    Module,
}

/// Where the pin of the module comes from.
#[derive(Clone, Copy)]
pub enum ModulePin<'b, 'p> {
    /// The job never asks for the module.
    Nowhere,
    /// Out of the pins that a job has, which can be in use for something else until a signal starts.
    Kept(&'b Kept<'p>),
    /// Of a job that wants nothing else of the header. It hears by itself that it has to let go, and drops the light then.
    Loan(&'b Loan),
}

enum Module<'b, 'p> {
    Kept(Shining<'b, 'p>),
    Loan(Lent<'static, PA7>),
}

impl<'b, 'p> ModulePin<'b, 'p> {
    fn poll(self, cx: &Context<'_>) -> Poll<Option<Module<'b, 'p>>> {
        match self {
            Self::Nowhere => Poll::Ready(None),
            Self::Kept(kept) => kept.poll_light(cx).map(|pin| pin.map(Module::Kept)),
            Self::Loan(loan) => Poll::Ready(loan.lend().ok().map(Module::Loan)),
        }
    }
}

impl Module<'_, '_> {
    fn has_pin(&mut self) -> bool {
        match self {
            Self::Kept(shining) => shining.pin().is_some(),
            Self::Loan(_) => true,
        }
    }

    fn is_over(&self, cx: &Context<'_>) -> bool {
        match self {
            Self::Kept(shining) => shining.is_over(cx),
            Self::Loan(_) => false,
        }
    }
}

/// The light sends nothing before `start`, and nothing after `rest`. If it cannot send at all, it says [`Late`] to the first
/// pulses: when the ear of the same job still listens, when there is no such carrier, and when the module is asked for and
/// the job does not have its pin. It says that also when somebody else gets the pin while it sends, and is off by then.
pub struct InfraredLight<'b, 'p> {
    timer: Peri<'b, TIM1>,
    inside: &'b mut Silent<PB9>,
    pin: ModulePin<'b, 'p>,
    lane: &'b Lane<'b>,
    lamp: &'b dyn Fn() -> Lamp,
    state: State<'b, 'p>,
}

#[expect(clippy::large_enum_variant, reason = "there is one, in the memory of its job, and no heap to put it in")]
enum State<'b, 'p> {
    Rests,
    /// Somebody still makes room on the pin.
    Waits(Carrier),
    Sends {
        /// They go in this order.
        sending: Sending<'b>,
        _lane: Taken<'b>,
        module: Option<Module<'b, 'p>>,
    },
}

impl<'b, 'p> InfraredLight<'b, 'p> {
    /// `lamp` is asked each time that a signal starts.
    pub fn new(
        timer: Peri<'b, TIM1>,
        inside: &'b mut Silent<PB9>,
        pin: ModulePin<'b, 'p>,
        lane: &'b Lane<'b>,
        lamp: &'b dyn Fn() -> Lamp,
    ) -> Self {
        Self { timer, inside, pin, lane, lamp, state: State::Rests }
    }

    /// What sends now, if anything does.
    fn poll_sending(&mut self, cx: &mut Context<'_>) -> Poll<Result<&mut Sending<'b>, Late>> {
        if let State::Waits(carrier) = self.state {
            let module = match (self.lamp)() {
                Lamp::Inside => None,
                Lamp::Module => Some(ready!(self.pin.poll(cx))),
            };
            self.state = match module {
                // The job lost the pin, or never had it.
                Some(None) => State::Rests,
                module => self.begin(carrier, module.flatten()).unwrap_or(State::Rests),
            };
        }
        if let State::Sends { module: Some(module), .. } = &self.state
            && module.is_over(cx)
        {
            self.state = State::Rests;
        }
        match &mut self.state {
            State::Sends { sending, .. } => Poll::Ready(Ok(sending)),
            State::Rests | State::Waits(_) => Poll::Ready(Err(Late)),
        }
    }

    fn begin(&mut self, carrier: Carrier, mut module: Option<Module<'b, 'p>>) -> Option<State<'b, 'p>> {
        let inside: *mut _ = self.inside;
        // SAFETY: only what is made here has any of them. It is dropped before what gives the lane and the pin back, and before
        // this makes another one, so nobody else has them meanwhile.
        unsafe {
            let light = match &mut module {
                None => Light::Inside(&mut *inside),
                Some(module) => module.has_pin().then(|| Light::Module(PA7::steal()))?,
            };
            let (dma, lane) = self.lane.take()?;
            let sending = Sending::new(self.timer.clone_unchecked(), dma, light, carrier)?;
            Some(State::Sends { sending, _lane: lane, module })
        }
    }
}

impl Emitter for InfraredLight<'_, '_> {
    fn start(&mut self, carrier: Carrier) {
        self.rest();
        self.state = State::Waits(carrier);
    }

    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        ready!(self.poll_sending(cx))?.poll_play(cx, pulses)
    }

    fn poll_left(&mut self, cx: &mut Context<'_>, microseconds: u32) -> Poll<Result<(), Late>> {
        ready!(self.poll_sending(cx))?.poll_left(cx, microseconds)
    }

    fn rest(&mut self) {
        self.state = State::Rests;
    }
}
