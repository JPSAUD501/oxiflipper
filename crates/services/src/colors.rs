// SPDX-License-Identifier: GPL-3.0-only

//! The light behind the display of a person who put three LEDs of any color in its place. How bright it is comes from
//! [`glow`](crate::glow), as for the light that the Flipper has.

pub use oxiflipper_design::Rgb;

use oxiflipper_design::Hsv;

/// How many LEDs there are, from one side of the display to the other.
pub const LIGHTS: usize = 3;

/// What upstream starts with, close to the light that the Flipper has.
pub const ORANGE: Rgb = Rgb { red: 255, green: 69, blue: 0 };

/// What the three of them show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Still([Rgb; LIGHTS]),
    Moves(Rainbow),
}

/// Goes through all the colors, and begins again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rainbow {
    /// Each LED is ahead of the one before it. Otherwise all have the same color.
    pub is_wave: bool,
    /// How far it moves each time. All the way round is 256.
    pub step: u8,
    /// How long it stays, in milliseconds.
    pub every: u16,
    /// 0 is white, and 255 has no white in it.
    pub strength: u8,
}

impl Rainbow {
    /// The shortest that upstream takes, in milliseconds.
    const SHORTEST: u16 = 100;
    /// How far each LED is ahead of the first one in a wave, as upstream has it.
    const AHEAD: [u8; LIGHTS] = [0, 50, 150];

    /// How long it stays, in milliseconds.
    pub fn stays(&self) -> u64 {
        self.every.max(Self::SHORTEST).into()
    }

    /// The next place in the round.
    pub const fn after(&self, hue: u8) -> u8 {
        hue.wrapping_add(self.step)
    }
}

impl Look {
    /// `hue` is the place of a rainbow in its round, and `level` how bright the display is, from 0 to 255.
    pub fn shown(&self, hue: u8, level: u8) -> [Rgb; LIGHTS] {
        match self {
            Self::Still(lights) => lights.map(|light| dimmed(light, level)),
            Self::Moves(rainbow) => Rainbow::AHEAD.map(|ahead| {
                let ahead = if rainbow.is_wave { ahead } else { 0 };
                Hsv { hue: hue.wrapping_add(ahead), strength: rainbow.strength, level }.into()
            }),
        }
    }
}

fn dimmed(light: Rgb, level: u8) -> Rgb {
    let part = |full: u8| (u16::from(full) * u16::from(level) / 255) as u8;
    Rgb { red: part(light.red), green: part(light.green), blue: part(light.blue) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Worked out by hand from `hsv2rgb` in upstream's `lib/toolbox/colors.c`, and from the places that
    /// `rgb_backlight.c` gives the three LEDs.
    #[test]
    fn a_wave_has_upstreams_colors() {
        let wave = Rainbow { is_wave: true, step: 5, every: 250, strength: 255 };
        let color = |red, green, blue| Rgb { red, green, blue };
        assert_eq!(Look::Moves(wave).shown(0, 255), [color(255, 0, 0), color(213, 255, 0), color(0, 129, 255)]);
        let one = Look::Moves(Rainbow { is_wave: false, strength: 0, ..wave });
        assert_eq!(one.shown(200, 80), [color(80, 80, 80); LIGHTS]);
        assert_eq!(wave.after(254), 3);
    }

    #[test]
    fn a_still_color_gets_darker_as_a_whole() {
        let look = Look::Still([ORANGE; LIGHTS]);
        assert_eq!(look.shown(0, 255), [ORANGE; LIGHTS]);
        assert_eq!(look.shown(0, 128), [Rgb { red: 128, green: 34, blue: 0 }; LIGHTS]);
        assert_eq!(look.shown(0, 0), [Rgb::default(); LIGHTS]);
    }
}
