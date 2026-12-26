// SPDX-License-Identifier: GPL-3.0-only

//! The 5 V on pin 1, which the charger makes out of the battery. Nobody looks at it while nobody wants them.
//!
//! The 3.3 V on pin 9 have none of this. They are the same as the SD card's, and nothing on the board tells when too much
//! is drawn from them: the card is the first to notice.

use core::cell::RefCell;

use embassy_futures::select::select;
use embassy_stm32::i2c::Error;
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::Timer;
use oxiflipper_header::{Do, FiveVolts, Seen, Share, State};
use oxiflipper_parts::charger::{self, ADDRESS, Change};

use crate::bus::Bus;

static FIVE_VOLTS: CriticalSectionMutex<RefCell<FiveVolts>> = CriticalSectionMutex::new(RefCell::new(FiveVolts::new()));
static ASKED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// The person's switch. They stay on after this for as long as somebody has a [`Feed`].
pub fn switch(is_on: bool) {
    FIVE_VOLTS.lock(|five| five.borrow_mut().switch(is_on));
    ASKED.signal(());
}

/// Keeps them on for a module or a job until it is dropped. After a fault it does nothing, and whoever wants them again
/// takes a new one.
pub struct Feed(Option<Share>);

impl Feed {
    pub fn new() -> Self {
        let share = FIVE_VOLTS.lock(|five| five.borrow_mut().share());
        ASKED.signal(());
        Self(Some(share))
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        if let Some(share) = self.0.take() {
            FIVE_VOLTS.lock(|five| five.borrow_mut().give_back(share));
            ASKED.signal(());
        }
    }
}

pub fn state() -> State {
    FIVE_VOLTS.lock(|five| five.borrow().state())
}

/// How often to look while they are on, in milliseconds. The charger stops by itself at a fault, so this is only how soon
/// the person hears of it.
const OFTEN: u64 = 500;
/// How long the charger takes to do what it was told, in milliseconds (Assumed. If it takes longer, we tell it again).
const SOON: u64 = 50;
/// For how long what is plugged in may draw more, to fill up its capacitors, in milliseconds. As upstream does it.
const START: u64 = 30;

#[embassy_executor::task]
pub async fn run(bus: &'static Bus) {
    loop {
        ASKED.wait().await;
        while !FIVE_VOLTS.lock(|five| five.borrow().is_done()) {
            let seen = look(bus).await.inspect_err(|error| defmt::warn!("the charger does not answer: {}", error));
            let told = FIVE_VOLTS.lock(|five| five.borrow_mut().look(seen.ok()));
            if let Some(what) = told
                && let Err(error) = tell(bus, what).await
            {
                defmt::warn!("the charger does not answer: {}", error);
            }
            let wait = if told.is_some() || seen.is_err() { SOON } else { OFTEN };
            select(Timer::after_millis(wait), ASKED.wait()).await;
        }
    }
}

async fn look(bus: &Bus) -> Result<Seen, Error> {
    let [feed] = bus.read(ADDRESS, charger::FEED).await?;
    let [battery] = bus.read(ADDRESS, charger::BATTERY).await?;
    let [cable] = bus.read(ADDRESS, charger::CABLE).await?;
    // Reading the faults forgets them, and says those since the last time.
    let [faults] = bus.read(ADDRESS, charger::FAULTS).await?;
    let feeds = charger::is_feeding(feed);
    Ok(Seen {
        feeds,
        has_cable: !feeds && charger::has_cable(cable),
        has_fault: charger::has_feed_fault(faults),
        millivolts: charger::battery_millivolts(battery),
    })
}

async fn tell(bus: &Bus, what: Do) -> Result<(), Error> {
    if what == Do::Stop {
        return change(bus, charger::feed(false)).await;
    }
    // An old fault is not one of these 5 V.
    bus.read::<1>(ADDRESS, charger::FAULTS).await?;
    change(bus, charger::feed_limit(true)).await?;
    let fed = change(bus, charger::feed(true)).await;
    Timer::after_millis(START).await;
    // Also when the other one failed: the higher limit is not for longer.
    change(bus, charger::feed_limit(false)).await.and(fed)
}

async fn change(bus: &Bus, change: Change) -> Result<(), Error> {
    let [old] = bus.read(ADDRESS, change.register).await?;
    bus.write(ADDRESS, &[change.register, change.over(old)]).await
}
