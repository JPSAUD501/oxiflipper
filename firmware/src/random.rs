// SPDX-License-Identifier: GPL-3.0-only

//! Real random numbers, from the noise that the chip listens to. The second core uses the same part, so it is asked for
//! with a semaphore, and both leave it off. Whoever cannot wait takes them from the pool that `ports/random.rs` fills.

use embassy_futures::yield_now;
use embassy_stm32::{Peri, pac, peripherals::RNG, rcc};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, mutex::Mutex};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_bluetooth::RootKeys;
use oxiflipper_second_core::Code;

use crate::semaphore::Semaphore;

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
        let until = Instant::now() + FREE_WITHIN;
        let _held = loop {
            match Semaphore::Random.try_take() {
                Some(held) => break held,
                None if Instant::now() >= until => return Err(Fault::Busy),
                None => Timer::after_millis(1).await,
            }
        };
        let _on = On;
        pac::RNG.cr().modify(|w| w.set_rngen(true));
        for chunk in bytes.chunks_mut(4) {
            let until = Instant::now() + WORD_WITHIN;
            let word = loop {
                match word() {
                    Some(word) => break word,
                    None if Instant::now() >= until => return Err(Fault::NoNoise),
                    None => yield_now().await,
                }
            };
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

/// None when there is none yet.
fn word() -> Option<u32> {
    /// What upstream throws away after the noise was not good enough, as it read in RM0434.
    const STALE: usize = 12;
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
        return None;
    }
    // One that is zero is most likely one that was not ready.
    Some(status).filter(|status| status.drdy()).map(|_| pac::RNG.dr().read()).filter(|word| *word != 0)
}
