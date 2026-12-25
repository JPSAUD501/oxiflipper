// SPDX-License-Identifier: GPL-3.0-only

//! How two that need the same part take turns with it. The rules are in docs/architecture/hardware.md.

use core::ops::{Deref, DerefMut};

use embassy_futures::yield_now;
use embassy_stm32::{
    Peri, PeripheralType,
    pac::bdma::{Dma, regs::Cr},
    rcc::{self, RccPeripheral},
};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    mutex::{Mutex, MutexGuard},
    semaphore::{FairSemaphore, Semaphore, SemaphoreReleaser},
};

/// A part that can be left ready for anybody, whatever its last user was in the middle of.
pub trait Rest {
    fn rest(&mut self);
}

/// More can wait for a part, but only this many keep their place.
const PLACES: usize = 8;

/// A part that one has at a time, in the order in which they asked.
pub struct Turns<T: Rest> {
    /// Embassy's mutex remembers only one that waits, and two would wake each other without end.
    queue: FairSemaphore<CriticalSectionRawMutex, PLACES>,
    part: Mutex<CriticalSectionRawMutex, T>,
}

impl<T: Rest> Turns<T> {
    pub const fn new(part: T) -> Self {
        Self { queue: FairSemaphore::new(1), part: Mutex::new(part) }
    }

    pub async fn take(&self) -> Turn<'_, T> {
        loop {
            if let Ok(place) = self.queue.acquire(1).await
                && let Ok(part) = self.part.try_lock()
            {
                return Turn { part, _place: place };
            }
            yield_now().await;
        }
    }

    /// There is none while somebody has it or waits for it.
    pub fn try_take(&self) -> Option<Turn<'_, T>> {
        let place = self.queue.try_acquire(1)?;
        Some(Turn { part: self.part.try_lock().ok()?, _place: place })
    }
}

/// The part, until this is dropped. Then it rests, and is the next one's.
pub struct Turn<'t, T: Rest> {
    part: MutexGuard<'t, CriticalSectionRawMutex, T>,
    /// Dropped after the part, so that whoever comes next finds it free.
    _place: SemaphoreReleaser<'t, FairSemaphore<CriticalSectionRawMutex, PLACES>>,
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

impl<T: Rest> Drop for Turn<'_, T> {
    fn drop(&mut self) {
        self.part.rest();
    }
}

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
