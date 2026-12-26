// SPDX-License-Identifier: GPL-3.0-only

//! The 5 V on pin 1, which the charger makes out of the battery: who wants them, and how that went. `power.rs` tells the
//! charger.
//!
//! The 3.3 V on pin 9 have none of this. They are the same as the SD card's, and nothing on the board tells when too much
//! is drawn from them: the card is the first to notice.

use core::cell::RefCell;

use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use oxiflipper_header::{Do, FiveVolts, Seen, Share, State};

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

/// Whether nobody has to look, because nobody wants them and they are off.
pub fn is_done() -> bool {
    FIVE_VOLTS.lock(|five| five.borrow().is_done())
}

/// What to tell the charger, which said this, or did not answer. Only `power.rs` asks: it is the one that talks to it.
pub fn look(seen: Option<Seen>) -> Option<Do> {
    FIVE_VOLTS.lock(|five| five.borrow_mut().look(seen))
}

/// Waits until somebody wants something else.
pub async fn asked() {
    ASKED.wait().await;
}
