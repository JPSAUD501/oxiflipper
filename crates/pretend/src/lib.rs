// SPDX-License-Identifier: GPL-3.0-only

//! A whole device in memory: every port of `oxiflipper-ports`, with hardware that is made up and a clock that is moved by
//! hand. The files are real, as [`Card`] is only the blocks of an SD card under `oxiflipper-storage`.
//!
//! It is for the tests of jobs, and for a computer without a Flipper. A part is a handle, and its clones are the same
//! part. So one goes to who is tested, and the other pulls the card out, gives pulses, or looks at what was sent.
//!
//! ```
//! use oxiflipper_ports::Clock;
//! use oxiflipper_pretend::{Device, Tasks};
//!
//! let device = Device::new();
//! let clock: &dyn Clock = &device.clock;
//! let mut tasks = Tasks::new();
//! let nap = tasks.add(clock.sleep(500));
//! tasks.run_for(&device.clock, 499);
//! assert!(!tasks.is_over(nap));
//! tasks.run_for(&device.clock, 1);
//! assert!(tasks.is_over(nap));
//! ```

#![forbid(unsafe_code)]

mod air;
mod card;
mod clock;
mod disk;
mod header;
mod tasks;
mod things;

pub use air::{Ear, Emitter, Play};
pub use card::Card;
pub use clock::Clock;
pub use disk::Disk;
pub use header::{Bridge, DoorReader, Header, Modules, Pins, Power, SerialEar, Wires};
pub use tasks::{Pause, Tasks, run};
pub use things::{Battery, Person, Random, Said, Store};

/// All the parts of a device, with a card that has a file system and no files.
#[derive(Clone)]
pub struct Device {
    pub clock: Clock,
    pub card: Card,
    pub ear: Ear,
    pub emitter: Emitter,
    pub store: Store,
    pub random: Random,
    pub person: Person,
    pub battery: Battery,
    pub disk: Disk,
    pub header: Header,
}

impl Device {
    pub fn new() -> Self {
        let clock = Clock::new();
        Self {
            card: Card::new(),
            ear: Ear::new(),
            emitter: Emitter::new(clock.clone()),
            store: Store::new(),
            random: Random::new(),
            person: Person::new(),
            battery: Battery::new(),
            disk: Disk::new(),
            header: Header::default(),
            clock,
        }
    }
}

impl Default for Device {
    fn default() -> Self {
        Self::new()
    }
}
