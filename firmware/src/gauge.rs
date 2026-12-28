// SPDX-License-Identifier: GPL-3.0-only

//! The gauge of the battery. The datasheet is wrong about how to write to it, so the order and the waits are upstream's,
//! from `lib/drivers/bq27220.c`.

use embassy_stm32::i2c::Error;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_parts::{
    charger::State,
    gauge::{
        ADDRESS, Access, BATTERY, CHARGE, CONTROL, CURRENT, DATA, Entry, FITS, FLAGS, Flags, Gauging, HEALTH, LEFT,
        NEVER, NUMBER, OPERATION, Operation, SELECT, TEMPERATURE, UNTIL_EMPTY, UNTIL_FULL, VOLTAGE, celsius,
        is_first_battery, order,
    },
};
use oxiflipper_services::{battery::Reading, log::Level};

use crate::{bus::Bus, log};

/// How long it takes to have an answer ready. Upstream gives it 1 ms, and `after_millis(1)` can be a little less.
const ANSWER: Duration = Duration::from_millis(2);

#[derive(Debug)]
#[allow(dead_code, reason = "the log prints what is inside")]
pub enum Fault {
    Bus(Error),
    /// Something else answers at its address.
    IsNot(u16),
    /// It did not get there in time.
    Late(Step),
    /// It has other values than the ones it was just given.
    Forgot,
}

/// Where it has to get to before it hears more.
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Unsealed,
    Open,
    Started,
    Updating,
    Updated,
    Sealed,
}

impl Step {
    /// How long it may take, in milliseconds.
    const fn time(self) -> u64 {
        match self {
            Self::Unsealed | Self::Open | Self::Sealed => 20,
            Self::Started => 4000,
            Self::Updating | Self::Updated => 2000,
        }
    }

    fn is_there(self, now: Operation) -> bool {
        match self {
            Self::Unsealed => now.access() == Some(Access::Unsealed),
            Self::Open => now.access() == Some(Access::Full),
            Self::Started => now.has_started(),
            Self::Updating => now.is_updating(),
            Self::Updated => !now.is_updating(),
            Self::Sealed => now.access() == Some(Access::Sealed),
        }
    }
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        Self::Bus(error)
    }
}

/// All that it knows about the battery, together with what the charger just said.
pub async fn read(bus: &Bus, charger: State) -> Result<Reading, Error> {
    const WHAT: [u8; 10] = [CHARGE, HEALTH, VOLTAGE, CURRENT, TEMPERATURE, LEFT, FITS, UNTIL_EMPTY, UNTIL_FULL, FLAGS];
    let words = words(bus, WHAT).await?;
    let [level, health, millivolts, current, temperature, left, fits, until_empty, until_full, flags] = words;
    let milliamperes = current.cast_signed();
    Ok(Reading {
        level: level.min(100) as u8,
        health: health.min(100) as u8,
        millivolts,
        milliamperes,
        temperature: celsius(temperature),
        left,
        fits,
        minutes: Some(if milliamperes > 0 { until_full } else { until_empty }).filter(|minutes| *minutes != NEVER),
        is_empty: Flags(flags).is_empty(),
        charger,
    })
}

/// What these registers have.
pub async fn words<const COUNT: usize>(bus: &Bus, registers: [u8; COUNT]) -> Result<[u16; COUNT], Error> {
    let mut words = [0; COUNT];
    // In one place, because each place that waits for the bus takes 300 bytes.
    for (to, register) in words.iter_mut().zip(registers) {
        *to = word(bus, register).await?;
    }
    Ok(words)
}

/// Makes sure that it knows the battery. It nearly always does, because it stays on with the device off.
pub async fn start(bus: &Bus) -> Result<(), Fault> {
    let number = ask(bus, order::NUMBER).await?;
    if number != NUMBER {
        return Err(Fault::IsNot(number));
    }

    if access(bus).await? == Some(Access::Sealed) {
        open(bus, order::UNSEAL).await?;
        until(bus, Step::Unsealed).await?;
    }
    if !knows_battery(bus).await? {
        log::say!(Level::Info, "power", "the gauge learns the battery");
        teach(bus).await?;
        if !has_battery(bus).await? {
            return Err(Fault::Forgot);
        }
    }
    let gauging = Gauging(ask(bus, order::GAUGING).await?);
    log::say!(Level::Debug, "power", "the gauge: {gauging:?}");
    order(bus, order::SEAL).await?;
    until(bus, Step::Sealed).await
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
    until(bus, Step::Started).await?;
    if access(bus).await? != Some(Access::Full) {
        open(bus, order::OPEN_ALL).await?;
        until(bus, Step::Open).await?;
    }

    let [low, high] = order::BEGIN_UPDATE.to_le_bytes();
    bus.write(ADDRESS, &[SELECT, low, high]).await?;
    until(bus, Step::Updating).await?;
    for entry in BATTERY {
        change(bus, entry).await?;
    }
    order(bus, order::END_UPDATE).await?;
    // What it says before this makes no sense.
    Timer::after_secs(2).await;
    until(bus, Step::Updated).await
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

/// It may not answer while it changes, so an error only counts at the end of the time.
async fn until(bus: &Bus, step: Step) -> Result<(), Fault> {
    let end = Instant::now() + Duration::from_millis(step.time());
    loop {
        match word(bus, OPERATION).await {
            Ok(now) if step.is_there(Operation(now)) => return Ok(()),
            Err(error) if Instant::now() >= end => return Err(error.into()),
            _ if Instant::now() >= end => return Err(Fault::Late(step)),
            _ => Timer::after_millis(5).await,
        }
    }
}

async fn order(bus: &Bus, order: u16) -> Result<(), Error> {
    let [low, high] = order.to_le_bytes();
    bus.write(ADDRESS, &[CONTROL, low, high]).await
}

/// An order with an answer.
async fn ask(bus: &Bus, what: u16) -> Result<u16, Error> {
    order(bus, what).await?;
    Timer::after(ANSWER).await;
    word(bus, DATA).await
}

async fn word(bus: &Bus, register: u8) -> Result<u16, Error> {
    bus.read(ADDRESS, register).await.map(u16::from_le_bytes)
}
