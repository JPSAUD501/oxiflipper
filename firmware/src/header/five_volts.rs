// SPDX-License-Identifier: GPL-3.0-only

//! The 5 V on pin 1, which the charger makes out of the battery: who wants them, and how that went. `power.rs` tells the
//! charger.
//!
//! The 3.3 V on pin 9 have none of this. They are the same as the SD card's, and nothing on the board tells when too much
//! is drawn from them: the card is the first to notice.

use core::{
    cell::RefCell,
    future::poll_fn,
    task::{Poll, Waker},
};

use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
    waitqueue::MultiWakerRegistration,
};
use oxiflipper_header::{Do, FiveVolts, Seen, Share, State, Why};
use oxiflipper_ports::Fault;

use super::owner;

/// How many can wait to hear how it went: the loans that need them, a module on each port, and the ports of who works in
/// front and beside.
const WAITING: usize = 8;

struct Watched {
    five: FiveVolts,
    /// What is on pin 1, in millivolts, as of the last look. It is the pin of the cable too.
    millivolts: Option<u16>,
    waiting: MultiWakerRegistration<WAITING>,
}

static WATCHED: CriticalSectionMutex<RefCell<Watched>> = CriticalSectionMutex::new(RefCell::new(Watched {
    five: FiveVolts::new(),
    millivolts: None,
    waiting: MultiWakerRegistration::new(),
}));
static ASKED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

fn with<R>(act: impl FnOnce(&mut Watched) -> R) -> R {
    WATCHED.lock(|watched| act(&mut watched.borrow_mut()))
}

/// The person's switch. They stay on after this for as long as somebody has a [`Feed`], and with it they stay on whatever
/// ends, until the person turns them off or there is a fault.
pub fn switch(is_on: bool) {
    with(|watched| watched.five.switch(is_on));
    ASKED.signal(());
}

/// Whether the person has them on, so that a screen can show it wherever it is.
pub fn is_switched_on() -> bool {
    with(|watched| watched.five.is_on())
}

/// Keeps them on for a module or a job until it is dropped. After a fault it does nothing, and whoever wants them again
/// takes a new one. A job on the header has it [with its loan](owner::Ask::fed).
pub struct Feed(Option<Share>);

impl Feed {
    pub fn new() -> Self {
        let share = with(|watched| watched.five.share());
        ASKED.signal(());
        Self(Some(share))
    }

    /// Whether they are there. If not, the waker hears of the next change, whatever that is.
    pub fn is_there(&self, waker: Option<&Waker>) -> bool {
        with(|watched| {
            let is_there = matches!(watched.five.state(), State::FromBattery | State::FromCable);
            if let Some(waker) = waker.filter(|_| !is_there) {
                watched.waiting.register(waker);
            }
            is_there
        })
    }

    /// Why this one counts for nothing any more. If it still does, the waker hears of the next change, whatever that is.
    pub fn look(&self, waker: Option<&Waker>) -> Option<Why> {
        with(|watched| {
            let lost = self.0.as_ref().and_then(|share| watched.five.lost(share));
            if let Some(waker) = waker.filter(|_| lost.is_none()) {
                watched.waiting.register(waker);
            }
            lost
        })
    }

    /// Waits until there is a fault, which ends it.
    pub async fn lost(&self) -> Why {
        poll_fn(|context| self.look(Some(context.waker())).map_or(Poll::Pending, Poll::Ready)).await
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        if let Some(share) = self.0.take() {
            with(|watched| watched.five.give_back(share));
            ASKED.signal(());
        }
    }
}

pub fn state() -> State {
    with(|watched| watched.five.state())
}

/// How they are for somebody who wants to know what a person asked for: off as soon as nobody wants them, also while a cable
/// has some there.
pub fn supply() -> State {
    with(|watched| match watched.five.state() {
        failed @ State::Failed(_) => failed,
        state if watched.five.is_wanted() => state,
        _ => State::Off,
    })
}

/// Whether somebody wants them and they are not there yet, or not any more until the battery takes over from a cable.
pub fn is_coming() -> bool {
    with(|watched| watched.five.is_wanted() && watched.five.state() == State::Off)
}

/// As a job hears it. The charger that does not do it is the one that cannot, whatever it is busy with.
pub const fn fault(why: Why) -> Fault {
    match why {
        Why::TooMuchCurrent => Fault::TooMuchCurrent,
        Why::BatteryLow => Fault::BatteryLow,
        Why::Charger => Fault::Charging,
    }
}

/// What is on pin 1, in millivolts. Nobody looks while nobody wants them.
pub fn millivolts() -> Option<u16> {
    with(|watched| watched.millivolts.filter(|_| watched.five.is_wanted()))
}

/// Whether nobody has to look, because nobody wants them and they are off.
pub fn is_done() -> bool {
    with(|watched| watched.five.is_done())
}

/// What to tell the charger, which said this, with what is on the pin, or did not answer. Only `power.rs` asks: it is the
/// one that talks to it.
pub fn look(seen: Option<Seen>, millivolts: Option<u16>) -> Option<Do> {
    let (told, news) = with(|watched| {
        let before = watched.five.state();
        let told = watched.five.look(seen);
        watched.millivolts = millivolts;
        let now = watched.five.state();
        if now != before {
            watched.waiting.wake();
        }
        (told, (now != before).then_some(now))
    });
    if let Some(State::Failed(why)) = news {
        owner::no_power(why);
    }
    told
}

/// Waits until somebody wants something else.
pub async fn asked() {
    ASKED.wait().await;
}
