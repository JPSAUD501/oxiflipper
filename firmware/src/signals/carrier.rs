// SPDX-License-Identifier: GPL-3.0-only

use embassy_stm32::pac::{self, common::Reg, timer::TimBasicNoCr2};
use oxiflipper_edges::{Beat, Bursts};
use oxiflipper_signal::Level;

use super::player::Registers;

/// The complementary outputs of TIM1 that a carrier can come out of. Each is the first of the two in its mode register.
#[derive(Clone, Copy)]
pub(super) enum Output {
    One = 0,
    Three = 2,
}

/// Has TIM1 ready to make a carrier. It is on or off from the start, and what is played switches it.
///
/// The pin is what the comparison says, and not the opposite, because the plain output of the channel stays off.
pub(super) fn carry(beat: Beat, output: Output, level: Level) -> Registers {
    let timer = pac::TIM1;
    let channel = output as usize;
    timer.arr().write(|w| w.set_arr(beat.period - 1));
    timer.cr1().write(|w| w.set_arpe(true));
    timer.ccr(channel).write(|w| w.set_ccr(beat.off));
    // SAFETY: all of these are registers of this timer, and take 32 bits at once. The first ones are the same in every
    // timer.
    let registers = unsafe {
        Registers {
            timer: TimBasicNoCr2::from_ptr(timer.as_ptr()),
            time: Reg::from_ptr(timer.rcr().as_ptr().cast()),
            pin: Reg::from_ptr(timer.ccmr_output(channel / 2).as_ptr().cast()),
        }
    };
    registers.pin.write_value(Bursts::mode(level));
    timer.ccer().write(|w| w.set_ccne(channel, true));
    timer.egr().write(|w| w.set_ug(true));
    timer.bdtr().write(|w| w.set_moe(true));
    registers
}
