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

use critical_section as _;

mod air;
mod bench;
mod boxes;
mod cable;
mod card;
mod chip;
mod clock;
mod coil;
mod computer;
mod contacts;
mod disk;
mod files;
mod gps;
mod header;
mod key_chip;
mod keyboard;
mod links;
mod machine;
mod memory;
mod mods;
mod near;
mod packets;
mod parts;
mod radio;
mod served;
mod standing;
mod tasks;
mod theme;
mod things;

pub use air::{Ear, Emitter, Play};
pub use bench::{Bench, Did};
pub use boxes::Boxes;
pub use cable::Cable;
pub use card::Card;
pub use chip::{Chip, Em4305, T5577};
pub use clock::Clock;
pub use coil::{Coil, Write};
pub use computer::{Computer, Other, Told};
pub use contacts::{AtPins, Contacts, HeldKey};
pub use disk::{Disk, Files};
pub use files::serve_with_images;
pub use gps::Gps;
pub use header::{Bridge, DoorReader, Header, Modules, Pins, Power, SerialEar, Wires};
pub use key_chip::KeyChip;
pub use keyboard::Keyboard;
pub use links::Links;
pub use machine::Machine;
pub use memory::{Heap, Small};
pub use mods::Mods;
pub use near::Near;
pub use parts::Parts;
pub use radio::Radio;
pub use served::Served;
pub use standing::{Standing, standing};
pub use tasks::{Pause, Tasks, run};
pub use theme::{ThemePages, ThemeShop};
pub use things::{Backlight, Battery, Beacons, Person, Random, Said, Speaker, Store};

/// All the parts of a device, with a card that has a file system and no files.
#[derive(Clone)]
pub struct Device {
    pub clock: Clock,
    pub card: Card,
    pub ear: Ear,
    pub emitter: Emitter,
    pub coil: Coil,
    pub contacts: Contacts,
    pub computer: Computer,
    pub keyboard: Keyboard,
    pub near: Near,
    pub radio: Radio,
    pub gps: Gps,
    pub store: Store,
    pub random: Random,
    pub person: Person,
    pub battery: Battery,
    pub disk: Disk,
    pub cable: Cable,
    pub machine: Machine,
    pub parts: Parts,
    pub beacons: Beacons,
    pub header: Header,
    pub backlight: Backlight,
    pub speaker: Speaker,
    pub links: Links,
    pub bench: Bench,
    pub theme_pages: ThemePages,
}

impl Device {
    pub fn new() -> Self {
        let (clock, card, lane, store) = (Clock::new(), Card::new(), air::Lane::default(), Store::new());
        let (ear, random, battery) = (Ear::new(lane.clone()), Random::new(), Battery::new());
        Self {
            parts: Parts::new(card.clone()),
            card,
            contacts: Contacts::new(ear.clone()),
            ear,
            // What the timer behind the infrared light can make.
            emitter: Emitter::new(clock.clone(), lane, |carrier| {
                (10_000..=1_000_000).contains(&carrier.frequency) && (1..=1_000_000).contains(&carrier.duty)
            }),
            coil: Coil::new(clock.clone()),
            computer: Computer::new(clock.clone()),
            keyboard: Keyboard::new(clock.clone()),
            near: Near::new(clock.clone(), random.clone()),
            radio: Radio::new(clock.clone()),
            gps: Gps::default(),
            random,
            person: Person::new(),
            beacons: Beacons::new(store.clone(), clock.clone(), battery.clone()),
            battery,
            disk: Disk::new(),
            cable: Cable::new(clock.clone()),
            machine: Machine::new(clock.clone()),
            store,
            header: Header::default(),
            backlight: Backlight::new(),
            speaker: Speaker::new(),
            links: Links::new(),
            bench: Bench::new(clock.clone()),
            theme_pages: ThemePages::new(),
            clock,
        }
    }
}

impl Default for Device {
    fn default() -> Self {
        Self::new()
    }
}
