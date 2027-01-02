// SPDX-License-Identifier: GPL-3.0-only

//! Keeps some random numbers ready, because whoever asks through a port cannot wait, and the second core may have the
//! part that makes them.

use embassy_time::{Duration, Timer};
use oxiflipper_ports::Pool;

use crate::random::Random;

/// How long the chip has rest after it gave none. A starting point.
const AGAIN_AFTER: Duration = Duration::from_secs(2);
/// How many are drawn at once.
const PIECE: usize = 32;

#[embassy_executor::task(name = "random", embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(pool: &'static Pool, random: &'static Random) -> ! {
    loop {
        let mut fresh = [0; PIECE];
        let fresh = &mut fresh[..pool.wants().await.min(PIECE)];
        match random.fill(fresh).await {
            Ok(()) => pool.add(fresh),
            Err(fault) => {
                defmt::warn!("there are no random numbers: {}", fault);
                Timer::after(AGAIN_AFTER).await;
            }
        }
    }
}
