// SPDX-License-Identifier: GPL-3.0-only

//! The charger, and how full the battery is.

use embassy_stm32::i2c::Error;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_parts::charger::{self, ADDRESS};

use crate::{bus::Bus, gauge};

pub struct Battery {
    /// From 0 to 100.
    pub level: u8,
    /// The same, of what it held when it was new.
    pub health: u8,
    pub is_charging: bool,
}

static NEWEST: Signal<CriticalSectionRawMutex, Option<Battery>> = Signal::new();

/// How it is, when that was read again since the last time. Inside is none when it did not answer.
pub fn news() -> Option<Option<Battery>> {
    NEWEST.try_take()
}

/// How often to try to start each part, as upstream does. After that something is broken.
const TRIES: usize = 2;

#[embassy_executor::task]
pub async fn run(bus: &'static Bus) {
    for _ in 0..TRIES {
        let Err(error) = start_charger(bus).await else { break };
        defmt::warn!("the charger does not answer: {}", error);
        Timer::after_secs(2).await;
    }
    let mut left = TRIES;
    while let Err(fault) = gauge::start(bus).await {
        defmt::warn!("the gauge is not ready: {}", fault);
        left -= 1;
        if left == 0 {
            // A gauge that does not know the battery says any number, so the person sees none.
            return;
        }
        // Upstream found that it does not answer for as long as this after something went wrong.
        Timer::after_secs(4).await;
    }
    loop {
        let battery = read(bus).await;
        if let Err(error) = &battery {
            defmt::warn!("the battery could not be read: {}", error);
        }
        NEWEST.signal(battery.ok());
        Timer::after_secs(2).await;
    }
}

async fn start_charger(bus: &Bus) -> Result<(), Error> {
    bus.write(ADDRESS, &charger::RESET).await?;
    for change in charger::START {
        let [old] = bus.read(ADDRESS, change.register).await?;
        bus.write(ADDRESS, &[change.register, change.over(old)]).await?;
    }
    Ok(())
}

async fn read(bus: &Bus) -> Result<Battery, Error> {
    let (level, health) = (gauge::level(bus).await?, gauge::health(bus).await?);
    let [status] = bus.read(ADDRESS, charger::STATUS).await?;
    Ok(Battery { level, health, is_charging: charger::is_charging(status) })
}
