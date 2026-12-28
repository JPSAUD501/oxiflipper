// SPDX-License-Identifier: GPL-3.0-only

//! Pulses that go on by themselves: TIM1 makes the ones on A7, and LPTIM2 the ones on A4.

use embassy_stm32::{
    gpio::{AfType, Level, OutputType, Speed},
    pac::{self, lptim::vals::Presc, rcc::vals::Lptim2sel, timer::vals::Ocm},
    peripherals::{LPTIM2, TIM1},
    rcc,
};
use oxiflipper_header::{Beat, Duty, Parts, Pin, Pulses};

use super::{Claim, Header, Refusal, Wire, wire};
use crate::{clock, held::Held, sleep};

/// The pin has its pulses until this is dropped.
pub struct Beats<'h> {
    wire: Wire,
    pin: Pin,
    now: Pulses,
    _claims: [Claim<'h>; 2],
    _awake: Held,
}

impl<'h> Beats<'h> {
    /// Up to [`Pulses::FASTEST`]. They start at the end of this, with a whole one.
    pub fn new(header: &Header<'h>, pin: Pin, hertz: u32, duty: Duty) -> Result<Self, Refusal> {
        Self::with_timer(header, header, pin, hertz, duty)
    }

    /// The same for who has the timer in another loan than the pin.
    pub fn with_timer(
        header: &Header<'h>,
        timer: &Header<'h>,
        pin: Pin,
        hertz: u32,
        duty: Duty,
    ) -> Result<Self, Refusal> {
        let now = pulses(pin, hertz, duty)?;
        let claims = [header.claim(Parts::pin(pin))?, timer.claim(Self::timer(pin))?];
        let mut beats = Self { wire: wire(pin), pin, now, _claims: claims, _awake: sleep::stay_awake() };
        beats.start();
        Ok(beats)
    }

    /// What makes the pulses of this pin.
    pub const fn timer(pin: Pin) -> Parts {
        if matches!(pin, Pin::A7) { Parts::TIMER_1 } else { Parts::LOW_POWER_TIMER_2 }
    }

    /// Others from here on. The one that is on its way is cut short.
    pub fn change(&mut self, hertz: u32, duty: Duty) -> Result<(), Refusal> {
        self.now = pulses(self.pin, hertz, duty)?;
        self.start();
        Ok(())
    }

    /// What comes out, which can be a little off from what was asked.
    pub const fn now(&self) -> Pulses {
        self.now
    }

    fn start(&mut self) {
        if self.now.stands_still() {
            self.wire.set_level(if self.now.high == 0 { Level::Low } else { Level::High });
            self.wire.set_as_output(Speed::VeryHigh);
            self.stop();
            return;
        }
        let function = if self.pin == Pin::A7 {
            start_timer_1(self.now);
            1
        } else {
            start_low_power_timer_2(self.now);
            14
        };
        self.wire.set_as_af_unchecked(function, AfType::output(OutputType::PushPull, Speed::VeryHigh));
    }

    fn stop(&self) {
        if self.pin == Pin::A7 {
            rcc::disable::<TIM1>();
        } else {
            rcc::disable::<LPTIM2>();
        }
    }
}

impl Drop for Beats<'_> {
    fn drop(&mut self) {
        // Before the timer stops, which can be in the middle of a pulse.
        self.wire.set_as_analog();
        self.stop();
    }
}

fn pulses(pin: Pin, hertz: u32, duty: Duty) -> Result<Pulses, Refusal> {
    match pin {
        Pin::A7 => Pulses::on_a7(hertz, duty),
        Pin::A4 => Pulses::on_a4(hertz, duty),
        _ => None,
    }
    .ok_or(Refusal::Unable)
}

fn start_timer_1(pulses: Pulses) {
    rcc::enable_and_reset::<TIM1>();
    let timer = pac::TIM1;
    timer.psc().write_value((pulses.divider - 1) as u16);
    timer.arr().write(|w| w.set_arr((pulses.period - 1) as u16));
    timer.ccr(0).write(|w| w.set_ccr(pulses.high as u16));
    timer.ccmr_output(0).write(|w| w.set_ocm(0, Ocm::PwmMode1));
    // A7 is the other output of this channel. It is the same as the channel while that one is off.
    timer.ccer().write(|w| w.set_ccne(0, true));
    timer.bdtr().write(|w| w.set_moe(true));
    timer.egr().write(|w| w.set_ug(true));
    timer.cr1().write(|w| w.set_cen(true));
}

fn start_low_power_timer_2(pulses: Pulses) {
    // Its clock may only change while it is off.
    rcc::disable::<LPTIM2>();
    cortex_m::interrupt::free(|_| {
        pac::RCC.ccipr().modify(|w| {
            w.set_lptim2sel(match pulses.beat {
                Beat::Core => Lptim2sel::Pclk1,
                Beat::Crystal if clock::is_exact() => Lptim2sel::Lse,
                // It would wait for the crystal without an end.
                Beat::Crystal => Lptim2sel::Lsi,
            });
        });
    });
    rcc::enable_and_reset::<LPTIM2>();
    let timer = pac::LPTIM2;
    timer.cfgr().write(|w| {
        w.set_presc(Presc::from_bits(pulses.divider.trailing_zeros() as u8));
        // High from the start of a round to the match, as upstream has it.
        w.set_wavpol(pac::lptim::vals::Wavpol::Negative);
    });
    timer.cr().write(|w| w.set_enable(true));
    timer.arr().write(|w| w.set_arr((pulses.period - 1) as u16));
    // With the slow crystal it takes about three ticks to have them, 0.1 ms.
    while !timer.isr().read().arrok() {}
    // The pin is high until the counter is past this, so for one tick more (Read in RM0434, 30.4.9).
    timer.cmp().write(|w| w.set_cmp((pulses.high - 1) as u16));
    while !timer.isr().read().cmpok(0) {}
    timer.cr().modify(|w| w.set_cntstrt(true));
}
