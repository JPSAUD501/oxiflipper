// SPDX-License-Identifier: GPL-3.0-only

//! What the battery and the alarms say over whatever the person sees. The screen says it, with the sound and the light
//! that belong to it, and what the person answers goes back to whoever counts: `power.rs` until it turns off, and
//! `calendar.rs`, which also has the melody, until the alarm is over.

use oxiflipper_design::Text;
use oxiflipper_services::battery::{Answer, Notice};
use oxiflipper_ui::{App, Arrival, Guest, Reply, Shell};

use super::condition;
use crate::{calendar, power};

/// The screens. The area that has them gives them.
pub struct Guests {
    pub low: &'static dyn Guest,
    /// A yes turns the device off. After a no it still turns off when the time is over.
    pub empty: &'static dyn Guest,
    /// A no is a little later.
    pub alarm: &'static dyn Guest,
}

pub struct Notices {
    guests: Guests,
    low: Visit,
    empty: Visit,
    alarm: Visit,
}

/// One of them. It comes once for each reason, and leaves with it.
#[derive(Default)]
struct Visit {
    reason: Option<u64>,
    /// The one of the shell, until the person answers.
    number: Option<u32>,
}

/// For what lasts, and has nothing that tells one time from the next.
const THERE_IS: u64 = 0;

impl Notices {
    pub fn new(guests: Guests) -> Self {
        Self { guests, low: Visit::default(), empty: Visit::default(), alarm: Visit::default() }
    }

    /// For each time that the shell looks at the keys.
    pub fn look<A: App>(&mut self, shell: &mut Shell<A>) {
        self.hear(shell);

        let known = power::known();
        let level = known.battery.map_or(0, |(reading, _)| reading.level);
        let low = || Arrival::new(self.guests.low).with(level.into());
        self.low.follow(shell, known.is_low.then_some(THERE_IS), low);

        let seconds = match known.empty {
            Notice::Show(seconds) => Some(seconds),
            Notice::None | Notice::TurnOff => None,
        };
        let empty = || Arrival::new(self.guests.empty).with(seconds.unwrap_or_default().into());
        self.empty.follow(shell, seconds.map(|_| THERE_IS), empty);

        let clock = &shell.settings.clock;
        let ringing =
            calendar::ringing().map(|(since, alarm)| (since, condition::face(alarm.hour, alarm.minute, clock).0));
        let alarm = || {
            let mut arrival = Arrival::new(self.guests.alarm);
            if let Some((_, time)) = &ringing {
                arrival.thing = Text::of(time.as_str());
            }
            arrival
        };
        self.alarm.follow(shell, ringing.as_ref().map(|(since, _)| *since), alarm);
    }

    fn hear<A: App>(&mut self, shell: &mut Shell<A>) {
        let numbers = [&self.low, &self.empty, &self.alarm].map(|visit| visit.number);
        while let Some((number, reply)) = shell.reply(|number| numbers.contains(&Some(number))) {
            if self.alarm.ends(number) {
                match reply {
                    Reply::No => calendar::snooze(),
                    _ => calendar::stop(),
                }
            } else if self.empty.ends(number) {
                match reply {
                    Reply::Yes(_) => power::turn_off(),
                    Reply::No => power::answer(Answer::Hide),
                    Reply::Right => power::answer(Answer::Stay),
                    // `power.rs` counts by itself.
                    Reply::NotAnswered | Reply::Locked | Reply::NotDone(_) => {}
                }
            } else {
                self.low.ends(number);
            }
        }
    }
}

impl Visit {
    fn follow<A: App>(&mut self, shell: &mut Shell<A>, reason: Option<u64>, arrival: impl FnOnce() -> Arrival) {
        if self.reason == reason {
            return;
        }
        if let Some(number) = self.number.take() {
            shell.withdraw(number);
        }
        self.reason = None;
        // With too many others there it is tried again at the next look.
        if reason.is_some()
            && let Ok(number) = shell.come(arrival())
        {
            *self = Self { reason, number: Some(number) };
        }
    }

    /// Whether this is the one that the person answered.
    fn ends(&mut self, number: u32) -> bool {
        self.number.take_if(|mine| *mine == number).is_some()
    }
}
