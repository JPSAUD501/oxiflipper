// SPDX-License-Identifier: GPL-3.0-only

//! Weather sensors, tires and pages. As with the codes of remotes, the flash holds the receivers once, and whoever starts
//! a job makes the value that listens beside it.

pub use oxiflipper_ears::Listener as Ears;

/// What a job pays for it.
const MOST_RAM: usize = 1_024;
const _: () = assert!(size_of::<Ears>() <= MOST_RAM, "the receivers remember too much for a job to hold them");
