// SPDX-License-Identifier: GPL-3.0-only

use core::future::pending;

use oxiflipper_app::Needs;
use oxiflipper_device::{
    Still,
    buzzer::{Buzzer, BuzzerCommands, Run},
};
use oxiflipper_ports::{Clock, Sounding, Speaker, Tone};
use oxiflipper_ui::Ending;

use crate::{Doing, Station, Takes};

/// The speaker, as the commands ask for it.
pub struct BuzzerDoor<'s> {
    station: &'s Station,
}

impl<'s> BuzzerDoor<'s> {
    pub const fn new(station: &'s Station) -> Self {
        Self { station }
    }
}

impl Buzzer for BuzzerDoor<'_> {
    fn still(&self) -> Option<Still> {
        let settings = self.station.settings();
        if settings.is_silent { Some(Still::Silent) } else { (settings.volume == 0).then_some(Still::TurnedOff) }
    }

    fn sound(&mut self, frequency: Option<u32>) {
        match frequency {
            Some(pitch) => self.station.start(Tone { pitch, volume: self.station.settings().volume }),
            None => self.station.stop(),
        }
    }
}

impl Takes for BuzzerCommands<BuzzerDoor<'_>> {
    fn needs(_: &Run) -> Option<Needs> {
        Some(Needs::SPEAKER)
    }
}

impl Doing<'_, Tone> {
    pub async fn run(&self, speaker: &mut dyn Speaker, clock: &dyn Clock) {
        self.go(clock, || async {
            let _sounds = Sounding::new(speaker, self.work);
            let _ = self.stop().race(pending::<()>).await;
            Ending::Stopped
        })
        .await;
    }
}
