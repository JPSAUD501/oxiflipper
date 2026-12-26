// SPDX-License-Identifier: GPL-3.0-only

//! How the person likes light, vibration, sound and the display.

use oxiflipper_services::{colors::Look, glow};

use crate::{
    display,
    feedback::{self, Touch},
    light,
};

/// All that the person can choose about them, by what the drivers take.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Comfort {
    /// Volume, brightness and vibration, as if there were sound.
    pub likes: glow::Comfort,
    /// Nothing is heard and nothing vibrates, except for an alarm.
    pub is_silent: bool,
    /// From -8 to 8, and more is darker.
    pub contrast: i8,
    pub keys: Touch,
    /// What the lights of any color show, on a device that has them in the place of its own.
    pub colors: Option<Look>,
}

impl Default for Comfort {
    /// As a new device is.
    fn default() -> Self {
        Self {
            likes: glow::Comfort::default(),
            is_silent: false,
            contrast: 0,
            keys: Touch::default(),
            colors: None,
        }
    }
}

/// Makes all of it so, at the start and after each change.
pub fn apply(comfort: &Comfort) {
    let Comfort { likes, is_silent, contrast, keys, colors } = *comfort;
    let silence = glow::Comfort { volume: 0, vibrates: false, ..likes };
    light::set_comfort(if is_silent { silence } else { likes });
    light::set_colors(colors);
    display::set_contrast(contrast);
    feedback::set_touch(keys);
}
