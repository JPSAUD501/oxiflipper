// SPDX-License-Identifier: GPL-3.0-only

//! Turns with a part of the chip, and what it takes to leave one at rest.

use core::ops::{Deref, DerefMut};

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
use embassy_sync::blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex};

pub use oxiflipper_turns::Rest;

use crate::{held::Held, sleep};

pub struct Turns<T: Rest> {
    turns: oxiflipper_turns::Turns<CriticalSectionRawMutex, T>,
    /// What a person calls whoever has it. Empty when that one did not say.
    who: CriticalSectionMutex<&'static str>,
}

impl<T: Rest> Turns<T> {
    pub fn new(part: T) -> Self {
        Self { turns: oxiflipper_turns::Turns::new(part), who: CriticalSectionMutex::new("") }
    }

    /// Waits until it is free.
    pub async fn take(&self) -> Turn<'_, T> {
        self.turn(self.turns.take().await)
    }

    /// The same for who only waits for something with it. Whoever turns it on then holds [`sleep::stay_awake`] too.
    #[allow(dead_code, reason = "only the cable waits like that, and an example may be without it")]
    pub async fn take_asleep(&self) -> oxiflipper_turns::Turn<'_, CriticalSectionRawMutex, T> {
        self.turns.take().await
    }

    /// There is none while somebody else has it.
    pub fn try_take(&self) -> Option<Turn<'_, T>> {
        self.turns.try_take().map(|part| self.turn(part))
    }

    /// The name that whoever has it [gave](Turn::is_for).
    #[allow(dead_code, reason = "an example may ask nobody")]
    pub fn who(&self) -> &'static str {
        self.who.lock(|who| *who)
    }

    fn turn<'t>(&'t self, part: oxiflipper_turns::Turn<'t, CriticalSectionRawMutex, T>) -> Turn<'t, T> {
        Turn { part, who: Who(&self.who), _awake: sleep::stay_awake() }
    }

    /// See [`oxiflipper_turns::Turns::wanted`].
    #[allow(dead_code, reason = "most trials have nobody who gives way")]
    pub async fn wanted(&self) {
        self.turns.wanted().await;
    }
}

/// The part, and the clocks that it needs, until this is dropped.
pub struct Turn<'t, T: Rest> {
    /// First, because it takes the clocks to leave the part at rest.
    part: oxiflipper_turns::Turn<'t, CriticalSectionRawMutex, T>,
    who: Who<'t>,
    _awake: Held,
}

/// The name goes with the turn, because it may be in code that does too.
struct Who<'t>(&'t CriticalSectionMutex<&'static str>);

impl Drop for Who<'_> {
    fn drop(&mut self) {
        self.0.lock(|who| *who = "");
    }
}

impl<T: Rest> Turn<'_, T> {
    /// Says what a person calls whoever has it, for who finds it in use.
    #[allow(dead_code, reason = "an example may have no job")]
    pub fn is_for(&self, who: &'static str) {
        self.who.0.lock(|name| *name = who);
    }
}

impl<T: Rest> Deref for Turn<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.part
    }
}

impl<T: Rest> DerefMut for Turn<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.part
    }
}

/// Every register as after a reset of the chip, and the clock off. Embassy does not reset a peripheral whose clock it
/// finds on, so that goes off first.
pub fn reset<T: PeripheralType + RccPeripheral>(part: &mut Peri<'_, T>) {
    reset_shared(part);
}

/// The same for who has it in a place that several look at.
pub fn reset_shared<T: PeripheralType + RccPeripheral>(_: &Peri<'_, T>) {
    rcc::disable::<T>();
    rcc::enable_and_reset::<T>();
    rcc::disable::<T>();
}

/// A timer that starts from nothing, and is off again when this is dropped.
#[allow(dead_code, reason = "an example takes only the drivers that it tries")]
pub struct Clocked<'b, T: PeripheralType + RccPeripheral>(Peri<'b, T>);

#[allow(dead_code, reason = "an example takes only the drivers that it tries")]
impl<'b, T: PeripheralType + RccPeripheral> Clocked<'b, T> {
    pub fn new(mut timer: Peri<'b, T>) -> Self {
        reset(&mut timer);
        rcc::enable_and_reset::<T>();
        Self(timer)
    }
}

impl<T: PeripheralType + RccPeripheral> Drop for Clocked<'_, T> {
    fn drop(&mut self) {
        reset(&mut self.0);
    }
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
