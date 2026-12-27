// SPDX-License-Identifier: GPL-3.0-only

//! In which country the device is, and so what it may send. There is one [`Law`] for the device, for both radios, whatever
//! asks: an area, a command or an agent. It comes from the number of the factory, the file that the phone's app or qFlipper
//! writes, and the two switches of the person.
//!
//! A card without that file is of a device that nobody told where it is, so the factory counts again, as it would after a
//! restart. A card that is pulled out says nothing, and neither does a file that cannot be read.

use core::cell::Cell;

use embassy_time::Instant;
use oxiflipper_cc1101::{Airtime, Law, Region, Switches};
use oxiflipper_parts::identity;
use oxiflipper_services::log::Level;
use oxiflipper_storage::Error;
use oxiflipper_ui::{App, Shell};

use crate::log;

pub struct Country {
    law: Law,
    /// The log has it that the file cannot be read. A card is read again and again, and once is enough.
    is_said: Cell<bool>,
}

/// There is one, for as long as the device is on.
pub fn start(factory: Option<identity::Region>) -> &'static Country {
    defmt::unwrap!(cortex_m::singleton!(: Country = Country { law: law(factory), is_said: Cell::new(false) }))
}

/// Without a file and with both switches off.
pub const fn law(factory: Option<identity::Region>) -> Law {
    let region = match factory {
        None => Some(Region::UNMARKED),
        Some(identity::Region::Europe) => Some(Region::EUROPE),
        Some(identity::Region::America) => Some(Region::AMERICA),
        Some(identity::Region::Japan) => Some(Region::JAPAN),
        Some(identity::Region::World) => None,
    };
    Law::new(region, Airtime::new(|| Instant::now().as_millis()))
}

impl Country {
    #[allow(dead_code, reason = "no job that sends runs yet")]
    pub const fn law(&self) -> &Law {
        &self.law
    }

    /// Takes what a card has: the file, nothing, or why the card did not give it.
    pub fn take(&self, file: Result<Option<&[u8]>, Error>) {
        let is_followed = match file {
            Ok(file) => self.law.follow(file).is_ok(),
            Err(_) => false,
        };
        if !self.is_said.replace(!is_followed) && !is_followed {
            let why = file.err();
            log::say!(
                Level::Error,
                "region",
                "the file of the region cannot be used, and the last one counts: {why:?}"
            );
        }
    }

    /// Follows the two switches, at the start and after each change. A build without Sub-GHz has none, and they are off.
    pub fn follow<A: App>(&self, shell: &Shell<A>) {
        let mut switches = Switches::default();
        shell.each_setting(&mut |group, setting| match (group, setting.key) {
            ("subghz", "beyond") => switches.beyond = setting.now == "on",
            ("subghz", "wider") => switches.wider = setting.now == "on",
            _ => {}
        });
        self.law.switch(switches);
    }
}
