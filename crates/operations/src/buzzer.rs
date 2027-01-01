// SPDX-License-Identifier: GPL-3.0-only

use core::{convert::Infallible, future::pending};

use oxiflipper_app::Needs;
use oxiflipper_console::Effect;
use oxiflipper_device::{
    Still,
    buzzer::{Buzzer, BuzzerCommands, Run},
};
use oxiflipper_ports::{Clock, Sounding, Speaker, Tone};
use oxiflipper_ui::Ending;

use crate::{
    Calls, Takes,
    station::{self, Does},
};

type Station<'s> = station::Station<'s, Tone, Infallible>;

impl Does for Tone {
    fn effect(&self) -> Effect {
        Effect::Changes
    }
}

/// What a job of these commands gets from the device.
pub struct BuzzerDrivers<'d> {
    pub speaker: &'d mut dyn Speaker,
    pub clock: &'d dyn Clock,
}

/// The commands of the speaker, for as long as this is there. Without drivers they only read a line.
pub async fn serve_buzzer(calls: &Calls, mut drivers: Option<BuzzerDrivers<'_>>) -> ! {
    let station = Station::new(&calls.turns);
    let does = async |doing: &station::Doing<'_, Tone, Infallible>| {
        let Some(BuzzerDrivers { speaker, clock }) = &mut drivers else { return };
        doing
            .go(*clock, || async {
                let _sounds = Sounding::new(&mut **speaker, doing.work);
                let _ = doing.stop().race(pending::<()>).await;
                Ending::Stopped
            })
            .await;
    };
    station.serve(calls, BuzzerCommands::new(BuzzerDoor::new(&station)), does).await
}

/// The speaker, as the commands ask for it.
struct BuzzerDoor<'s> {
    station: &'s Station<'s>,
}

impl<'s> BuzzerDoor<'s> {
    const fn new(station: &'s Station<'s>) -> Self {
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
