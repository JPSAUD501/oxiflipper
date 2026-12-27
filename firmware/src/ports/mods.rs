// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ports::mods::Shelf;
use oxiflipper_sandbox::Counters;

/// Who may ask for the mods on the card at the same time. `platform::app` answers them, one after the other.
pub struct Shelves {
    /// The job of the screen that is on.
    pub front: &'static dyn Shelf,
    /// What an operation without a screen does.
    pub asked: &'static dyn Shelf,
}

/// There is one set of them, and only the first call gets it.
#[inline(never)]
pub fn shelves() -> (Shelves, &'static Counters) {
    let counters: &'static Counters = defmt::unwrap!(cortex_m::singleton!(: Counters = Counters::new()));
    (Shelves { front: &counters.front, asked: &counters.asked }, counters)
}
