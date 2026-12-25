// SPDX-License-Identifier: GPL-3.0-only

//! The colors of a light that a person put in the place of the one of the display: what it shows, and when.

use core::future::pending;

use oxiflipper_ports::Backlight;
use oxiflipper_ui::{
    options::Rgb,
    settings::{Look, Rainbow},
};

/// What the light shows by the settings. Whoever has the light keeps this for as long as the device is on, so a rainbow
/// that stood still goes on from the same color.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Glow {
    /// Where on the round of colors the rainbow is.
    hue: u8,
}

impl Glow {
    /// The three colors of now, at this brightness of 255. Only a rainbow changes them with the time: see
    /// [`Glow::go_on`].
    pub fn colors(self, look: &Look, brightness: u8) -> [Rgb; 3] {
        let of = |hue| rainbow(hue, look.strength.get().clamp(0, 255) as u8, brightness);
        match look.rainbow {
            Rainbow::Off => {
                let dim = |part: u8| (u16::from(part) * u16::from(brightness) / 255) as u8;
                look.lights().map(|Rgb(color)| Rgb(color.map(dim)))
            }
            // How far each light is ahead is Momentum's.
            Rainbow::Wave => [0, 50, 150].map(|ahead| of(self.hue.wrapping_add(ahead))),
            Rainbow::OneColor => [of(self.hue); 3],
        }
    }

    /// The next color of the rainbow. It comes each [`Look::every`], and not while the light is off.
    pub fn go_on(&mut self, look: &Look) {
        self.hue = self.hue.wrapping_add(look.step.get() as u8);
    }
}

/// A color of the round, which has 256 steps. It comes out as in Momentum, to the last bit: `hsv2rgb` of its
/// `lib/toolbox/colors.c`.
pub fn rainbow(hue: u8, strength: u8, brightness: u8) -> Rgb {
    if strength == 0 {
        return Rgb([brightness; 3]);
    }
    let part = |less: u16| ((u16::from(brightness) * (255 - less)) >> 8) as u8;
    let of_strength = |rest: u8| (u16::from(strength) * u16::from(rest)) >> 8;
    let rest = hue % 43 * 6;
    let (low, falling, rising) = (part(strength.into()), part(of_strength(rest)), part(of_strength(255 - rest)));
    Rgb(match hue / 43 {
        0 => [brightness, rising, low],
        1 => [falling, brightness, low],
        2 => [low, brightness, rising],
        3 => [low, falling, brightness],
        4 => [rising, low, brightness],
        _ => [brightness, low, falling],
    })
}

/// Shows a color for as long as this goes on, and then again what the light had. Nothing is kept.
pub async fn shine(backlight: &dyn Backlight, colors: [Rgb; 3], before: [Rgb; 3]) {
    struct Back<'b>(&'b dyn Backlight, [Rgb; 3]);
    impl Drop for Back<'_> {
        fn drop(&mut self) {
            self.0.show(self.1.map(|Rgb(color)| color));
        }
    }

    let _back = Back(backlight, before);
    backlight.show(colors.map(|Rgb(color)| color));
    pending().await
}
