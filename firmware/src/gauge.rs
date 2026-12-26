// SPDX-License-Identifier: GPL-3.0-only

//! The gauge of the battery. The datasheet is wrong about how to write to it, so the order and the waits are upstream's,
//! from `lib/drivers/bq27220.c`.

use embassy_stm32::i2c::Error;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_parts::gauge::{
    ADDRESS, Access, BATTERY, CHARGE, CONTROL, DATA, Entry, HEALTH, NUMBER, OPERATION, Operation, SELECT,
    is_first_battery, order,
};

use crate::bus::Bus;

/// How long it takes to have an answer ready. Upstream gives it 1 ms, and `after_millis(1)` can be a little less.
const ANSWER: Duration = Duration::from_millis(2);

#[derive(defmt::Format)]
pub enum Fault {
    Bus(Error),
    /// Something else answers at its address.
    IsNot(u16),
    /// It did not get there in time.
    Late(&'static str),
    /// It has other values than the ones it was just given.
    Forgot,
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        Self::Bus(error)
    }
}

/// How full the battery is, from 0 to 100.
pub async fn level(bus: &Bus) -> Result<u8, Error> {
    Ok(word(bus, CHARGE).await?.min(100) as u8)
}

/// How much the battery still holds of what it held when it was new, from 0 to 100.
pub async fn health(bus: &Bus) -> Result<u8, Error> {
    Ok(word(bus, HEALTH).await?.min(100) as u8)
}

/// Makes sure that it knows the battery. It nearly always does, because it stays on with the device off.
pub async fn start(bus: &Bus) -> Result<(), Fault> {
    order(bus, order::NUMBER).await?;
    Timer::after(ANSWER).await;
    let number = word(bus, DATA).await?;
    if number != NUMBER {
        return Err(Fault::IsNot(number));
    }

    if access(bus).await? == Some(Access::Sealed) {
        open(bus, order::UNSEAL).await?;
        until(bus, "unsealed", 20, |now| now.access() == Some(Access::Unsealed)).await?;
    }
    if !knows_battery(bus).await? {
        defmt::info!("the gauge learns the battery");
        teach(bus).await?;
        if !has_battery(bus).await? {
            return Err(Fault::Forgot);
        }
    }
    order(bus, order::SEAL).await?;
    until(bus, "sealed", 20, |now| now.access() == Some(Access::Sealed)).await
}

async fn knows_battery(bus: &Bus) -> Result<bool, Error> {
    let now = Operation(word(bus, OPERATION).await?);
    Ok(now.has_started()
        && !now.is_updating()
        && is_first_battery(word(bus, CONTROL).await?)
        && has_battery(bus).await?)
}

async fn has_battery(bus: &Bus) -> Result<bool, Error> {
    for entry in BATTERY {
        bus.write(ADDRESS, &entry.select()).await?;
        Timer::after(ANSWER).await;
        let data = bus.read(ADDRESS, DATA).await?;
        Timer::after(ANSWER).await;
        if !entry.is(data) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// It starts again first, and takes all the values or none: with only some of them, it takes forever to go on.
async fn teach(bus: &Bus) -> Result<(), Fault> {
    order(bus, order::RESET).await?;
    // Time to forget that it had started before.
    Timer::after_millis(10).await;
    until(bus, "started", 4000, |now| now.has_started()).await?;
    if access(bus).await? != Some(Access::Full) {
        open(bus, order::OPEN_ALL).await?;
        until(bus, "open", 20, |now| now.access() == Some(Access::Full)).await?;
    }

    let [low, high] = order::BEGIN_UPDATE.to_le_bytes();
    bus.write(ADDRESS, &[SELECT, low, high]).await?;
    until(bus, "updating", 2000, Operation::is_updating).await?;
    for entry in BATTERY {
        change(bus, entry).await?;
    }
    order(bus, order::END_UPDATE).await?;
    // What it says before this makes no sense.
    Timer::after_secs(2).await;
    until(bus, "updated", 2000, |now| !now.is_updating()).await
}

async fn change(bus: &Bus, entry: Entry) -> Result<(), Error> {
    let (change, length, end) = entry.change();
    bus.write(ADDRESS, &change[..length]).await?;
    // Upstream waits a fourth of this. The clock of the tasks is too coarse for it.
    Timer::after_millis(1).await;
    bus.write(ADDRESS, &end).await?;
    Timer::after_millis(10).await;
    Ok(())
}

async fn open(bus: &Bus, keys: [u16; 2]) -> Result<(), Error> {
    for key in keys {
        order(bus, key).await?;
        Timer::after_millis(5).await;
    }
    Ok(())
}

async fn access(bus: &Bus) -> Result<Option<Access>, Error> {
    Ok(Operation(word(bus, OPERATION).await?).access())
}

/// It may not answer while it changes, so an error only counts at the end of the time, in milliseconds.
async fn until(bus: &Bus, what: &'static str, time: u64, is_done: impl Fn(Operation) -> bool) -> Result<(), Fault> {
    let end = Instant::now() + Duration::from_millis(time);
    loop {
        match word(bus, OPERATION).await {
            Ok(now) if is_done(Operation(now)) => return Ok(()),
            Err(error) if Instant::now() >= end => return Err(error.into()),
            _ if Instant::now() >= end => return Err(Fault::Late(what)),
            _ => Timer::after_millis(5).await,
        }
    }
}

async fn order(bus: &Bus, order: u16) -> Result<(), Error> {
    let [low, high] = order.to_le_bytes();
    bus.write(ADDRESS, &[CONTROL, low, high]).await
}

async fn word(bus: &Bus, register: u8) -> Result<u16, Error> {
    bus.read(ADDRESS, register).await.map(u16::from_le_bytes)
}
