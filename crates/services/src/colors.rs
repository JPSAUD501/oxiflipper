// SPDX-License-Identifier: GPL-3.0-only

//! The light behind the display of a person who put three LEDs of any color in its place. How bright it is comes from
//! [`glow`](crate::glow), as for the light that the Flipper has.

/// How many LEDs there are, from one side of the display to the other.
pub const LIGHTS: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Rgb {
    /// What upstream starts with, close to the light that the Flipper has.
    pub const ORANGE: Self = Self { red: 255, green: 69, blue: 0 };

    /// `level` is how much is left of it, from 0 to 255.
    pub fn dimmed(self, level: u8) -> Self {
        let part = |full: u8| (u16::from(full) * u16::from(level) / 255) as u8;
        Self { red: part(self.red), green: part(self.green), blue: part(self.blue) }
    }
}

impl From<[u8; 3]> for Rgb {
    fn from([red, green, blue]: [u8; 3]) -> Self {
        Self { red, green, blue }
    }
}

impl From<Rgb> for [u8; 3] {
    fn from(Rgb { red, green, blue }: Rgb) -> Self {
        [red, green, blue]
    }
}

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
    /// How far it moves each time. All the way round is 256, and below 0 it goes the other way.
    pub step: i8,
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
        hue.wrapping_add_signed(self.step)
    }
}

impl Look {
    /// `hue` is the place of a rainbow in its round, and `level` how bright the display is, from 0 to 255.
    pub fn shown(&self, hue: u8, level: u8) -> [Rgb; LIGHTS] {
        match self {
            Self::Still(lights) => lights.map(|light| light.dimmed(level)),
            Self::Moves(rainbow) => Rainbow::AHEAD.map(|ahead| {
                let ahead = if rainbow.is_wave { ahead } else { 0 };
                mix(hue.wrapping_add(ahead), rainbow.strength, level)
            }),
        }
    }
}

/// The color at this place of the round, with the whole numbers of upstream's `lib/toolbox/colors.c`.
fn mix(hue: u8, strength: u8, level: u8) -> Rgb {
    /// Six parts, and in each one color comes or goes.
    const PART: u8 = 43;
    let times = |one: u8, other: u8| ((u16::from(one) * u16::from(other)) >> 8) as u8;
    let (which, along) = (hue / PART, hue % PART * 6);
    let least = times(level, 255 - strength);
    let goes = times(level, 255 - times(strength, along));
    let comes = times(level, 255 - times(strength, 255 - along));
    let (red, green, blue) = match which {
        _ if strength == 0 => (level, level, level),
        0 => (level, comes, least),
        1 => (goes, level, least),
        2 => (least, level, comes),
        3 => (least, goes, level),
        4 => (comes, least, level),
        _ => (level, least, goes),
    };
    Rgb { red, green, blue }
}

/// What the LEDs were told last. They keep it by themselves, also while the device starts again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Told(Option<[Rgb; LIGHTS]>);

impl Told {
    /// What is left to tell them. `wanted` is none for a person who has no such LEDs. Then nothing is ever sent, because
    /// their wire is another thing's. Only who had them a moment ago has them turned off first.
    pub fn lacks(self, wanted: Option<[Rgb; LIGHTS]>) -> Option<[Rgb; LIGHTS]> {
        let wanted = wanted.or(self.0.map(|_| Default::default()))?;
        (self.0 != Some(wanted)).then_some(wanted)
    }

    pub fn tell(&mut self, lights: [Rgb; LIGHTS]) {
        self.0 = Some(lights);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_who_has_the_leds_sends_them_anything() {
        let (dark, lit) = ([Rgb::default(); LIGHTS], [Rgb::ORANGE; LIGHTS]);
        let mut told = Told::default();
        assert_eq!(told.lacks(None), None);
        // They may be lit since before the start.
        assert_eq!(told.lacks(Some(dark)), Some(dark));
        told.tell(lit);
        assert_eq!(told.lacks(Some(lit)), None);
        assert_eq!(told.lacks(None), Some(dark));
        told.tell(dark);
        assert_eq!(told.lacks(None), None);
    }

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
        assert_eq!(Rainbow { step: -5, ..wave }.after(3), 254);
    }

    #[test]
    fn a_still_color_gets_darker_as_a_whole() {
        let look = Look::Still([Rgb::ORANGE; LIGHTS]);
        assert_eq!(look.shown(0, 255), [Rgb::ORANGE; LIGHTS]);
        assert_eq!(look.shown(0, 128), [Rgb { red: 128, green: 34, blue: 0 }; LIGHTS]);
        assert_eq!(look.shown(0, 0), [Rgb::default(); LIGHTS]);
    }
}
