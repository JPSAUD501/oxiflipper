// SPDX-License-Identifier: GPL-3.0-only

//! What the lights show when more than one thing has something to say, and how bright, how loud and how strong the person
//! wants it.

use oxiflipper_design::{Color, Light, Pattern};
use oxiflipper_parts::light::Way;

use crate::{battery::Use, colors::Rgb};

/// How the person likes light, vibration and sound. All of them from 0 to 100.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Comfort {
    pub display: u8,
    /// The light of three colors.
    pub status: u8,
    pub volume: u8,
    pub vibrates: bool,
    pub night: Option<Night>,
}

/// A part of the day when the display is darker.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Night {
    /// Minutes since midnight. It may end on the next day.
    pub from: u16,
    pub to: u16,
    /// What is left of the light of the display, from 0 to 100.
    pub display: u8,
}

impl Default for Comfort {
    /// All of it, which is what upstream starts with.
    fn default() -> Self {
        Self::MOST
    }
}

impl Comfort {
    /// For an alarm, which has to wake the person whatever they chose.
    pub const MOST: Self = Self { display: 100, status: 100, volume: 100, vibrates: true, night: None };

    /// How bright the display is, from 0 to 255. `minute` is since midnight, for a device that knows the time.
    pub fn display(&self, minute: Option<u16>) -> u8 {
        let night = self.night.filter(|night| minute.is_some_and(|minute| night.has(minute)));
        let percent = u32::from(self.display) * night.map_or(100, |night| night.display.min(100).into()) / 100;
        (percent.min(100) * 255 / 100) as u8
    }

    /// How long the speaker pushes in each wave, where `most` is half a wave, and the loudest. The cube is upstream's:
    /// the steps sound even that way.
    pub fn push(&self, most: u16) -> u16 {
        self.push_part(1000, most)
    }

    /// The same for something that is less loud than the person allows, in thousandths of that.
    pub fn push_part(&self, strength: u16, most: u16) -> u16 {
        let volume = u64::from(self.volume.min(100)) * u64::from(strength.min(1000)) / 100;
        (volume.pow(3) * u64::from(most) / 1_000_000_000) as u16
    }
}

impl Night {
    const fn has(self, minute: u16) -> bool {
        if self.from <= self.to {
            self.from <= minute && minute < self.to
        } else {
            self.from <= minute || minute < self.to
        }
    }
}

/// Everyone who has something to say with the lights.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Layers {
    /// What the screen says.
    pub screen: Option<Saying>,
    pub is_display_lit: bool,
    /// The light of the display goes on and off to call the person.
    pub is_calling: bool,
    pub guest: Guest,
    pub battery: Option<Use>,
    /// Whether the lights of a ringing alarm are on right now.
    pub alarm: Option<bool>,
    /// The device is about to turn off.
    pub is_dark: bool,
}

/// How an app sets both lights while it is on the screen, or a test of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Guest {
    /// It covers what the battery says, and what the screen says covers it.
    pub color: Option<Rgb>,
    /// How bright the display is, from 0 to 255 of what the person chose.
    pub display: Option<u8>,
    /// Nobody else says anything meanwhile, and what the person chose does not count.
    pub is_alone: bool,
    /// The part blinks the color by itself, while this is alone.
    pub blinks: bool,
}

/// A pattern of the light, and when it began, so that the same one can begin again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Saying {
    pub color: Color,
    pub light: Light,
    /// In milliseconds.
    pub since: u32,
}

impl Saying {
    /// What insists begins again with each of its rounds, so that all that it says stays together.
    pub const fn of(pattern: &Pattern, since: u32) -> Self {
        let light = if pattern.insists { pattern.light.once() } else { pattern.light };
        Self { color: pattern.color, light, since }
    }
}

/// How the light of three colors is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Glow {
    #[default]
    Dark,
    Still(Rgb),
    /// Short, about ten times a second.
    Blinks(Rgb),
    Says(Saying),
}

/// What both lights show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shown {
    pub glow: Glow,
    /// From 0 to 255 of what the person chose.
    pub display: u8,
    pub way: Way,
    /// As bright as they get, whatever the person chose.
    pub is_forced: bool,
}

impl Layers {
    /// What a screen says covers what the battery says, which comes back after it.
    pub fn shown(&self) -> Shown {
        const FULL: u8 = u8::MAX;
        let quick = Shown { glow: Glow::Dark, display: 0, way: Way::Quick, is_forced: false };
        if self.is_dark {
            return quick;
        }
        let Guest { color: guest, display, is_alone, blinks } = self.guest;
        let guest = guest.map(|color| match color {
            color if color == Rgb::default() => Glow::Dark,
            color if blinks && is_alone => Glow::Blinks(color),
            color => Glow::Still(color),
        });
        if is_alone && self.alarm.is_none() {
            let glow = guest.unwrap_or_default();
            return Shown { glow, display: display.unwrap_or(FULL), is_forced: true, ..quick };
        }
        let battery = match self.battery {
            Some(Use::Charging) => Some(Saying { color: Color::Red, light: Light::CHARGING, since: 0 }),
            Some(Use::Full) => Some(Saying { color: Color::Green, light: Light::Steady, since: 0 }),
            _ => None,
        };
        let is_lit = self.alarm.unwrap_or(self.is_display_lit);
        let display = display.filter(|_| self.alarm.is_none()).unwrap_or(FULL);
        let goes_out = !is_lit && self.alarm.is_none() && !self.is_calling;
        Shown {
            glow: self.screen.map(Glow::Says).or(guest).or(battery.map(Glow::Says)).unwrap_or_default(),
            display: if is_lit { display } else { 0 },
            way: if goes_out { Way::Slow } else { Way::Quick },
            is_forced: self.alarm.is_some(),
        }
    }
}

/// Keeps each color of the light for long enough to be seen, however soon the next one or none is wanted. What comes and
/// goes while another is kept has its turn after it, and only the last of these.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen {
    shown: Option<Saying>,
    /// Since when, in milliseconds.
    since: u64,
    waits: Option<Saying>,
}

impl Seen {
    pub const NOTHING: Self = Self { shown: None, since: 0, waits: None };

    /// In milliseconds. Upstream has it as `minimal_delay` in `notification_app.c`.
    const LEAST: u64 = 100;

    /// What to show, and when to ask again if that is not what is wanted.
    pub fn next(&mut self, wanted: Option<Saying>, now: u64) -> (Option<Saying>, Option<u64>) {
        if wanted.is_some() && wanted != self.shown {
            self.waits = wanted;
        }
        let end = self.since + Self::LEAST;
        if self.shown.is_none() || now >= end {
            let next = self.waits.take().or(wanted);
            if next != self.shown {
                (self.shown, self.since) = (next, now);
            }
        }
        let ends = (self.shown != wanted || self.waits.is_some()).then_some(self.since + Self::LEAST);
        (self.shown, ends)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_color_stays_long_enough_to_be_seen() {
        const GREEN: Option<Saying> = Some(Saying { color: Color::Green, light: Light::Steady, since: 0 });
        const RED: Option<Saying> = Some(Saying { color: Color::Red, light: Light::Steady, since: 0 });
        let mut seen = Seen::NOTHING;
        // When, what is wanted from then on, what is shown, and when to ask again.
        let steps = [
            (1000, GREEN, GREEN, None),
            (1001, None, GREEN, Some(1100)),
            (1050, RED, GREEN, Some(1100)),
            (1060, None, GREEN, Some(1100)),
            (1100, None, RED, Some(1200)),
            (1200, None, None, None),
            (1210, GREEN, GREEN, None),
            (9000, RED, RED, None),
            (9100, GREEN, GREEN, None),
        ];
        for (now, wanted, shown, again) in steps {
            assert_eq!(seen.next(wanted, now), (shown, again), "at {now} ms");
        }
    }

    #[test]
    fn the_night_goes_over_midnight_and_dims_what_the_person_chose() {
        let night = Night { from: 22 * 60, to: 6 * 60, display: 50 };
        let comfort = Comfort { display: 40, night: Some(night), ..Comfort::default() };
        let (day, dimmed) = (102, 51);
        for (minute, level) in [(1319, day), (1320, dimmed), (0, dimmed), (359, dimmed), (360, day)] {
            assert_eq!(comfort.display(Some(minute)), level, "at minute {minute}");
        }
        assert_eq!(comfort.display(None), day);
    }

    /// Upstream has `volume * volume * volume * ARR / 2` in `furi_hal_speaker.c`, with a volume from 0 to 1.
    #[test]
    fn the_volume_follows_upstreams_curve() {
        let push = |volume| Comfort { volume, ..Comfort::default() }.push(1000);
        assert_eq!([push(0), push(50), push(80), push(100), push(200)], [0, 125, 512, 1000, 1000]);
    }
}
