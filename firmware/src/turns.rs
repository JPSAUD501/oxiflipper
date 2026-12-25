// SPDX-License-Identifier: GPL-3.0-only

//! Turns with a part of the chip, and what it takes to leave one at rest.

use embassy_stm32::{
    Peri, PeripheralType,
    gpio::{Level, Output, Pin, Speed},
    pac::{
        EXTI,
        bdma::{Dma, regs::Cr},
        exti::regs::Lines,
    },
    rcc::{self, RccPeripheral},
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

pub use oxiflipper_turns::Rest;

pub type Turns<T> = oxiflipper_turns::Turns<CriticalSectionRawMutex, T>;
pub type Turn<'t, T> = oxiflipper_turns::Turn<'t, CriticalSectionRawMutex, T>;

/// Every register as after a reset of the chip, and the clock off. Embassy does not reset a peripheral whose clock it
/// finds on, so that goes off first.
pub fn reset<T: PeripheralType + RccPeripheral>(_: &mut Peri<'static, T>) {
    rcc::disable::<T>();
    rcc::enable_and_reset::<T>();
    rcc::disable::<T>();
}

/// Stops these channels, counted from 0, wherever they are.
pub fn stop(dma: Dma, channels: impl IntoIterator<Item = usize>) {
    for channel in channels {
        dma.ch(channel).cr().write_value(Cr(0));
    }
}

/// Nothing comes from these lines any more, and what came is forgotten.
pub fn close(lines: impl IntoIterator<Item = usize>) {
    let lines = lines.into_iter().fold(0, |lines, line| lines | 1 << line);
    // The keys are in the same registers.
    cortex_m::interrupt::free(|_| {
        EXTI.cpu(0).imr(0).modify(|w| w.0 &= !lines);
        EXTI.pr(0).write_value(Lines(lines));
    });
}

/// The pin stays like this after the borrow ends, because nothing lets go of it.
pub fn hold(pin: Peri<'_, impl Pin>, level: Level) {
    core::mem::forget(Output::new(pin, level, Speed::Low));
}
