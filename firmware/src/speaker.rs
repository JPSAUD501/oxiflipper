// SPDX-License-Identifier: GPL-3.0-only

use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, OutputType, Speed},
    pac::timer::vals::Ocm1ch,
    peripherals::{PB8, TIM16},
    time::Hertz,
    timer::low_level::{RoundTo, Timer},
};

/// Plays tones, with the parts of whoever has the speaker.
pub struct Tones<'s> {
    timer: Timer<'s, TIM16>,
    pin: Flex<'s>,
}

impl<'s> Tones<'s> {
    pub fn new(timer: Peri<'s, TIM16>, pin: Peri<'s, PB8>) -> Self {
        let mut tones = Self { timer: Timer::new(timer), pin: Flex::new(pin) };
        tones.stop();
        let timer = tones.timer.regs_1ch_cmp();
        timer.ccmr_output(0).modify(|w| {
            w.set_ocm(0, Ocm1ch::PwmMode1);
            w.set_ocpe(0, true);
        });
        timer.ccer().modify(|w| w.set_cce(0, true));
        tones.timer.set_moe(true);
        tones
    }

    /// Plays this one until the next. `push` says how long to push in each wave, from the longest that makes sense, which
    /// is half a wave and the loudest.
    pub fn play(&mut self, hertz: u16, push: impl FnOnce(u16) -> u16) {
        /// The timer, on this pin.
        const TIMER_16: u8 = 14;
        if self.timer.try_set_frequency(Hertz(hertz.into()), RoundTo::Slower).is_err() {
            return self.stop();
        }
        let timer = self.timer.regs_1ch_cmp();
        let half = timer.arr().read().arr() / 2;
        timer.ccr(0).write(|w| w.set_ccr(push(half)));
        self.timer.generate_update_event();
        self.timer.start();
        self.pin.set_as_af_unchecked(TIMER_16, AfType::output(OutputType::PushPull, Speed::Low));
    }

    fn stop(&mut self) {
        self.pin.set_low();
        self.pin.set_as_output(Speed::Low);
        self.timer.stop();
    }
}
