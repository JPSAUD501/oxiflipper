// SPDX-License-Identifier: GPL-3.0-only

//! What a person chose for the colors of the light, as whoever has the light takes it. How the colors come out of that is
//! in [`oxiflipper_services::colors`], for the light and for what a page shows of it.

use oxiflipper_services::colors::{self, Look as Shows};
use oxiflipper_ui::{
    options::Rgb,
    settings::{Look, Rainbow},
};

/// What the three lights show by the settings, and nothing while there are none in the device.
pub fn light(look: &Look) -> Option<Shows> {
    let moves = |is_wave| {
        let step = look.step.get() as i8;
        Shows::Moves(colors::Rainbow {
            is_wave,
            step: if look.reversed { -step } else { step },
            every: look.every.milliseconds() as u16,
            strength: look.strength.get() as u8,
        })
    };
    look.has_color.then(|| match look.rainbow {
        Rainbow::Off => Shows::Still(look.lights().map(|Rgb(color)| color.into())),
        Rainbow::Wave => moves(true),
        Rainbow::OneColor => moves(false),
    })
}

/// The first color of the rainbow at this strength, on all three.
pub(crate) fn at_strength(strength: u8) -> [Rgb; 3] {
    let rainbow = colors::Rainbow { is_wave: false, step: 0, every: 0, strength };
    Shows::Moves(rainbow).shown(0, 255).map(|color| Rgb(color.into()))
}
