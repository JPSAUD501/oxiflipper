// SPDX-License-Identifier: GPL-3.0-only

//! What this core and the one of the radio stack take turns with. The hardware has 32 of them, and the numbers are part of
//! the contract with ST's binary, so they are the ones of its `hsem_map.h`. Their clock is on from the reset (RM0434,
//! 6.4.19).

use core::sync::atomic::{AtomicU32, Ordering};

use embassy_stm32::pac::HSEM;

#[expect(dead_code, reason = "public keys, the deep sleeps and Thread have no driver")]
#[derive(Clone, Copy, PartialEq, Eq, Debug, defmt::Format)]
#[repr(u8)]
pub enum Semaphore {
    /// The peripheral that makes random numbers.
    Random = 0,
    /// The one for public keys.
    PublicKey = 1,
    /// The registers of the flash.
    Flash = 2,
    /// The clocks.
    Clocks = 3,
    /// The clocks around the deepest sleep.
    Sleep = 4,
    /// Whether the 48 MHz are on.
    Clock48 = 5,
    /// This core keeps the other one from the flash, because its time counts.
    FlashNotForRadio = 6,
    /// The other core keeps this one from the flash.
    FlashNotForUs = 7,
    /// The settings that Bluetooth keeps in shared memory.
    BluetoothStorage = 8,
    /// The ones of Thread.
    ThreadStorage = 9,
    /// Standby.
    Standby = 10,
}

/// The core that runs this firmware.
const CORE: u8 = 4;

/// The hardware gives a core again what it already has, so this says which are taken.
static TAKEN: AtomicU32 = AtomicU32::new(0);

/// It is given back when this is dropped.
#[derive(defmt::Format)]
pub struct Held(Semaphore);

impl Semaphore {
    /// There is none while the other core, or something else here, has it.
    pub fn try_take(self) -> Option<Held> {
        if TAKEN.fetch_or(self.bit(), Ordering::Acquire) & self.bit() != 0 {
            return None;
        }
        // Reading it here takes it, in one step.
        let lock = HSEM.rlr(self as usize).read();
        if lock.lock() && lock.coreid() == CORE {
            Some(Held(self))
        } else {
            TAKEN.fetch_and(!self.bit(), Ordering::Release);
            None
        }
    }

    /// Whether neither core has it. For the one that this core only looks at.
    pub fn is_free(self) -> bool {
        !HSEM.r(self as usize).read().lock()
    }

    const fn bit(self) -> u32 {
        1 << self as u32
    }
}

impl Drop for Held {
    #[inline(never)]
    fn drop(&mut self) {
        HSEM.r(self.0 as usize).write(|w| w.set_coreid(CORE));
        TAKEN.fetch_and(!self.0.bit(), Ordering::Release);
    }
}
