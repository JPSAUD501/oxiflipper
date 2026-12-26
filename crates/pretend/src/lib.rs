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
mod cable;
mod card;
mod clock;
mod computer;
mod header;
mod keyboard;
mod machine;
mod radio;
mod tasks;
mod things;

pub use air::{Ear, Emitter, Play};
pub use cable::Cable;
pub use card::Card;
pub use clock::Clock;
pub use computer::{Computer, Told};
pub use header::{Bridge, DoorReader, Header, Modules, Pins, Power, SerialEar, Wires};
pub use keyboard::Keyboard;
pub use machine::Machine;
pub use radio::Radio;
pub use tasks::{Pause, Tasks, run};
pub use things::{Backlight, Battery, Beacons, Person, Random, Said, Store};

/// All the parts of a device, with a card that has a file system and no files.
#[derive(Clone)]
pub struct Device {
    pub clock: Clock,
    pub card: Card,
    pub ear: Ear,
    pub emitter: Emitter,
    pub computer: Computer,
    pub keyboard: Keyboard,
    pub radio: Radio,
    pub store: Store,
    pub random: Random,
    pub person: Person,
    pub battery: Battery,
    pub cable: Cable,
    pub machine: Machine,
    pub beacons: Beacons,
    pub header: Header,
    pub backlight: Backlight,
}

impl Device {
    pub fn new() -> Self {
        let clock = Clock::new();
        let lane = air::Lane::default();
        Self {
            card: Card::new(),
            ear: Ear::new(lane.clone()),
            // What the timer behind the infrared light can make.
            emitter: Emitter::new(clock.clone(), lane, |carrier| {
                (10_000..=1_000_000).contains(&carrier.frequency) && (1..=1_000_000).contains(&carrier.duty)
            }),
            computer: Computer::new(clock.clone()),
            keyboard: Keyboard::new(clock.clone()),
            radio: Radio::new(clock.clone()),
            store: Store::new(),
            random: Random::new(),
            person: Person::new(),
            battery: Battery::new(),
            cable: Cable::new(),
            machine: Machine::new(clock.clone()),
            beacons: Beacons::new(),
            header: Header::default(),
            backlight: Backlight::new(),
            clock,
        }
    }
}

impl Default for Device {
    fn default() -> Self {
        Self::new()
    }
}
