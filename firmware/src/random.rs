// SPDX-License-Identifier: GPL-3.0-only

//! Real random numbers, from the noise that the chip listens to. The second core uses the same part, so it is asked for
//! with a semaphore, and both leave it off. Whoever cannot wait takes them from the pool that `ports/random.rs` fills.

use embassy_futures::yield_now;
use embassy_stm32::{Peri, pac, peripherals::RNG, rcc};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex};
use embassy_time::{Duration, Timer, with_timeout};
use oxiflipper_bluetooth::RootKeys;
use oxiflipper_second_core::Code;

use crate::semaphore::{Held, Semaphore};

/// The second core needs it for a few numbers at a time, which takes microseconds. A starting point.
const FREE_WITHIN: Duration = Duration::from_secs(1);
/// A number is there after some microseconds, also when the ones after a trouble were thrown away. A starting point.
const WORD_WITHIN: Duration = Duration::from_millis(10);

/// Why there are no random numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, defmt::Format)]
pub enum Fault {
    /// The second core does not give the part back, as when it stopped by a mistake of its own.
    Busy,
    /// What the chip hears is not random enough, or it hears nothing.
    NoNoise,
}

pub struct Random(Mutex<CriticalSectionRawMutex, Peri<'static, RNG>>);

/// Turns it off however this ends, before the semaphore goes back.
struct On;

impl Drop for On {
    fn drop(&mut self) {
        pac::RNG.cr().modify(|w| w.set_rngen(false));
    }
}

impl Random {
    pub fn new(part: Peri<'static, RNG>) -> Self {
        // Its clock stays on, because a reset now could be in the middle of what the other core does.
        rcc::enable_and_reset::<RNG>();
        Self(Mutex::new(part))
    }

    /// After a fault, what is there is not random, or not all of it.
    pub async fn fill(&self, bytes: &mut [u8]) -> Result<(), Fault> {
        let _turn = self.0.lock().await;
        let _held = with_timeout(FREE_WITHIN, semaphore()).await.map_err(|_| Fault::Busy)?;
        let _on = On;
        pac::RNG.cr().modify(|w| w.set_rngen(true));
        for chunk in bytes.chunks_mut(4) {
            let word = with_timeout(WORD_WITHIN, word()).await.map_err(|_| Fault::NoNoise)?;
            chunk.copy_from_slice(&word.to_le_bytes()[..chunk.len()]);
        }
        Ok(())
    }

    /// The six digits that prove who holds both devices.
    pub async fn code(&self) -> Result<Code, Fault> {
        loop {
            let mut bits = [0; 4];
            self.fill(&mut bits).await?;
            if let Some(code) = Code::from_random(u32::from_le_bytes(bits)) {
                return Ok(code);
            }
        }
    }

    /// For a device that nobody is paired with yet, or not any more.
    pub async fn root_keys(&self) -> Result<RootKeys, Fault> {
        let mut keys = RootKeys { encryption: [0; 16], identity: [0; 16] };
        self.fill(&mut keys.encryption).await?;
        self.fill(&mut keys.identity).await?;
        Ok(keys)
    }
}

async fn semaphore() -> Held {
    loop {
        match Semaphore::Random.try_take() {
            Some(held) => return held,
            None => Timer::after_millis(1).await,
        }
    }
}

async fn word() -> u32 {
    /// What upstream throws away after the noise was not good enough, as it read in RM0434.
    const STALE: usize = 12;
    loop {
        let status = pac::RNG.sr().read();
        if status.cecs() || status.seis() || status.secs() {
            // A flag goes away when a zero is written there.
            pac::RNG.sr().modify(|w| {
                w.set_ceis(false);
                w.set_seis(false);
            });
            for _ in 0..STALE {
                pac::RNG.dr().read();
            }
        } else if status.drdy() {
            let word = pac::RNG.dr().read();
            // One that is zero is most likely one that was not ready.
            if word != 0 {
                return word;
            }
        }
        yield_now().await;
    }
}
