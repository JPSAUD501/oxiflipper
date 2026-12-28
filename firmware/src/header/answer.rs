// SPDX-License-Identifier: GPL-3.0-only

//! What answers somebody who asks on 1-Wire, whatever it is and wherever the wire is. It works in the interrupts of the
//! wire and of an alarm, because a reader looks 15 us after it asks. At overdrive speed that is 2 us, and then it stays in
//! the one of the wire until the reader is done.
//!
//! Both interrupts have to be as urgent as each other, so that one never comes in the middle of the other.

use embassy_stm32::{
    Peri,
    interrupt::typelevel::TIM1_UP_TIM16,
    pac::{self, timer::vals::Urs},
    peripherals::TIM1,
};
use oxiflipper_edges::{Action, Contact, Key, PER_MICRO, Responder};

use crate::{interrupts::Running, turns::Clocked};

/// TIM1, which rings once after as many microseconds as it is told.
pub struct Alarm<'b> {
    // Nothing rings any more once it stops.
    _rings: Running<'b, TIM1_UP_TIM16>,
    _timer: Clocked<'b, TIM1>,
}

impl<'b> Alarm<'b> {
    /// `rings` begins to run the code of the interrupt, which asks whether it [has rung](Self::has_rung).
    pub fn new(timer: Peri<'b, TIM1>, rings: impl FnOnce() -> Running<'b, TIM1_UP_TIM16>) -> Self {
        let timer = Clocked::new(timer);
        pac::TIM1.psc().write_value(PER_MICRO as u16 - 1);
        pac::TIM1.cr1().write(|w| {
            w.set_opm(true);
            // Only the end of the time asks for the interrupt, and not the start.
            w.set_urs(Urs::CounterOnly);
        });
        pac::TIM1.egr().write(|w| w.set_ug(true));
        pac::TIM1.dier().write(|w| w.set_uie(true));
        Self { _rings: rings(), _timer: timer }
    }

    /// For its interrupt, which others can ask for too.
    pub fn has_rung() -> bool {
        let has_rung = pac::TIM1.sr().read().uif();
        if has_rung {
            Self::forget();
        }
        has_rung
    }

    fn forget() {
        pac::TIM1.sr().write(|w| w.0 = !1);
    }

    fn stop() {
        pac::TIM1.cr1().modify(|w| w.set_cen(false));
    }

    fn ring_after(time: u32) {
        Self::stop();
        pac::TIM1.cnt().write(|w| w.set_cnt(0));
        pac::TIM1.arr().write(|w| w.set_arr((time as u16).max(2) - 1));
        pac::TIM1.cr1().modify(|w| w.set_cen(true));
    }
}

/// A key on a wire. It is there with an [`Alarm`], and lets go of the wire when that is.
pub struct Device<K, C> {
    responder: Responder<K>,
    contact: C,
}

impl<K: Key, C: Contact> Device<K, C> {
    pub fn new(key: K, contact: C) -> Self {
        Self { responder: Responder::new(key), contact }
    }

    #[allow(dead_code, reason = "a key of the iButton is told of nothing")]
    pub const fn key(&mut self) -> &mut K {
        self.responder.key()
    }

    /// For the interrupt of the wire.
    pub fn moved(&mut self) {
        // A reader may leave a microsecond between two edges, which is less than an interrupt needs to begin.
        while let Some(is_high) = self.contact.moved() {
            let mut action = self.responder.moved(is_high, self.contact.now());
            if self.responder.is_fast() {
                // What rings from here on is not this timer.
                Alarm::stop();
                Alarm::forget();
                action = self.responder.stay(&mut self.contact, action);
            }
            self.act(action);
        }
    }

    /// For the interrupt of the alarm.
    pub fn ring(&mut self) {
        let action = self.responder.ring();
        self.act(action);
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::LetGo => self.contact.let_go(),
            Action::Pull(time) => {
                self.contact.pull();
                Alarm::ring_after(time);
            }
            Action::Wait(time) => Alarm::ring_after(time),
        }
    }
}
