// SPDX-License-Identifier: GPL-3.0-only

//! What the lights show when more than one thing has something to say, and how bright, how loud and how strong the person
//! wants it.

use oxiflipper_design::Color;

use crate::battery::Use;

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
        let volume = u64::from(self.volume.min(100));
        (volume.pow(3) * u64::from(most) / 1_000_000) as u16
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
    pub screen: Option<Color>,
    pub is_display_lit: bool,
    pub battery: Option<Use>,
    /// Whether the lights of a ringing alarm are on right now.
    pub alarm: Option<bool>,
    /// The device is about to turn off.
    pub is_dark: bool,
}

/// What both lights show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shown {
    pub color: Option<Color>,
    pub is_display_lit: bool,
    /// As bright as they get, whatever the person chose.
    pub is_forced: bool,
}

impl Layers {
    /// What a screen says covers what the battery says, which comes back after it.
    pub fn shown(&self) -> Shown {
        if self.is_dark {
            return Shown { color: None, is_display_lit: false, is_forced: false };
        }
        let battery = match self.battery {
            Some(Use::Charging) => Some(Color::Red),
            Some(Use::Full) => Some(Color::Green),
            _ => None,
        };
        Shown {
            color: self.screen.or(battery),
            is_display_lit: self.alarm.unwrap_or(self.is_display_lit),
            is_forced: self.alarm.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
