// SPDX-License-Identifier: GPL-3.0-only

//! A setting of the light, the vibration or the sound shows what it is as the person changes it. The light of the
//! display and its contrast need nothing here: the person is looking at them.

use oxiflipper_design::{Color, Light, Pattern, Rhythm};

use crate::settings::{KEYS_VIBRATE, Settings};

const STILL: Pattern =
    Pattern { color: Color::White, light: Light::Once(&[]), vibration: &[], tones: &[], insists: false };

/// How loud it is now.
pub(super) const NOTE: Pattern = Pattern { tones: &[(523, 80)], ..STILL };
const LAMP: Pattern = Pattern { light: Light::Once(&[400]), ..STILL };
const SHAKE: Pattern = Pattern { vibration: &[100], ..STILL };

/// What a key does with each strength.
const KEYS: [[u16; 1]; KEYS_VIBRATE.len()] = {
    let mut keys = [[0]; KEYS_VIBRATE.len()];
    let mut at = 0;
    while at < keys.len() {
        keys[at] = [KEYS_VIBRATE[at] as u16];
        at += 1;
    }
    keys
};

/// What can only be known by hearing, feeling or looking away from the display.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Felt {
    volume: i32,
    status_light: i32,
    vibrates: bool,
    keys: i32,
}

impl Felt {
    pub fn of(settings: &Settings) -> Self {
        Self {
            volume: settings.speaker.volume.get(),
            status_light: settings.display.status_light.get(),
            vibrates: settings.vibration.on,
            keys: settings.vibration.keys.get(),
        }
    }

    /// What shows this one to whoever had `before`. What is off now has nothing to show.
    pub fn shows(self, before: Self) -> Option<Pattern> {
        if self.volume != before.volume {
            return (self.volume > 0).then_some(NOTE);
        }
        if self.status_light != before.status_light {
            return (self.status_light > 0).then_some(LAMP);
        }
        if self.vibrates != before.vibrates {
            return self.vibrates.then_some(SHAKE);
        }
        let keys = usize::try_from(self.keys).ok().filter(|_| self.keys != before.keys);
        let rhythm: Rhythm = KEYS.get(keys?.checked_sub(1)?)?;
        Some(Pattern { vibration: rhythm, ..STILL })
    }
}
