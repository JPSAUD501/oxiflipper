// SPDX-License-Identifier: GPL-3.0-only

use embassy_stm32::pac::{
    self,
    common::Reg,
    timer::{
        TimBasicNoCr2,
        vals::{Etp, Ocm},
    },
};
use oxiflipper_edges::{Levels, PER_MICRO, Tick};

use super::player::Registers;

/// The outputs of TIM2 that make levels.
#[derive(Clone, Copy)]
pub(super) enum Output {
    Two = 1,
    Three = 2,
}

/// Has TIM2 ready to make the levels of [`Waves`](oxiflipper_edges::Waves). Nothing in it waits for the timer to go
/// around, because it already did when DMA writes.
pub(super) fn wave(output: Output, tick: Tick) -> Registers {
    let timer = pac::TIM2;
    let channel = output as usize;
    match tick {
        Tick::Microsecond => timer.psc().write_value(PER_MICRO as u16 - 1),
        // The external clock counts at the end of each wave, as upstream has it.
        Tick::FieldWave => timer.smcr().write(|w| {
            w.set_ece(true);
            w.set_etp(Etp::Inverted);
        }),
    }
    // At rest, until the first entry is there.
    timer.ccr(channel).write_value(u32::MAX);
    timer.ccmr_output(channel / 2).write(|w| w.set_ocm(channel % 2, Ocm::PwmMode2));
    timer.ccer().write(|w| w.set_cce(channel, true));
    // SAFETY: the first registers are the same in every timer.
    let basic = unsafe { TimBasicNoCr2::from_ptr(timer.as_ptr()) };
    // SAFETY: both are registers of this timer.
    let of = |register: Reg<u32, _>| unsafe { Reg::from_ptr(register.as_ptr()) };
    Registers { timer: basic, time: of(timer.arr()), pin: of(timer.ccr(channel)) }
}

/// Has TIM2 ready to time the [`Levels`] of B2, which is no output of any timer: DMA writes them to the port. `others` are
/// the pins of that port that do the same.
pub(super) fn levels_of_b2(others: u32) -> (Registers, Levels) {
    let high = 1 << 2 | others;
    let timer = pac::TIM2;
    timer.psc().write_value(PER_MICRO as u16 - 1);
    // SAFETY: the first registers are the same in every timer.
    let basic = unsafe { TimBasicNoCr2::from_ptr(timer.as_ptr()) };
    // SAFETY: one is a register of this timer. In the other, a word touches no pin but those that it names, so it is as
    // good as a register of this pin.
    let (time, pin) =
        unsafe { (Reg::from_ptr(timer.arr().as_ptr()), Reg::from_ptr(pac::GPIOB.bsrr().as_ptr().cast())) };
    (Registers { timer: basic, time, pin }, Levels::new(high << 16, high))
}
