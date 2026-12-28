// SPDX-License-Identifier: GPL-3.0-only

/// A color of a light: how much of each, from 0 to 255 of the brightness that the person chose.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Rgb {
    /// The light is dark, and does not say that the battery charges either.
    pub const BLACK: Self = Self::new(0, 0, 0);
    pub const WHITE: Self = Self::new(255, 255, 255);
    pub const RED: Self = Self::new(255, 0, 0);
    pub const GREEN: Self = Self::new(0, 255, 0);
    pub const BLUE: Self = Self::new(0, 0, 255);

    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    /// `level` is how much is left of it, from 0 to 255.
    pub fn dimmed(self, level: u8) -> Self {
        let part = |full: u8| (u16::from(full) * u16::from(level) / 255) as u8;
        Self::new(part(self.red), part(self.green), part(self.blue))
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

/// The same as its place in the rainbow, for a light that goes through all of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hsv {
    /// All the way round is 256: 0 is red, 85 green and 171 blue.
    pub hue: u8,
    /// 0 is white, and 255 has no white in it.
    pub strength: u8,
    pub level: u8,
}

/// Six parts, and in each one color comes or goes.
const PART: u8 = 43;

/// With the whole numbers of upstream's `lib/toolbox/colors.c`, as the way back.
impl From<Hsv> for Rgb {
    fn from(Hsv { hue, strength, level }: Hsv) -> Self {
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
        Self { red, green, blue }
    }
}

impl From<Rgb> for Hsv {
    fn from(color: Rgb) -> Self {
        let [red, green, blue] = [color.red, color.green, color.blue].map(i32::from);
        let level = red.max(green).max(blue);
        let range = level - red.min(green).min(blue);
        let strength = (255 * range).checked_div(level).unwrap_or(0) as u8;
        let (start, ahead) = match level {
            _ if level == red => (0, green - blue),
            _ if level == green => (85, blue - red),
            _ => (171, red - green),
        };
        let part = i32::from(PART);
        // A gray has no place in the rainbow. The end of the round is the start of the next.
        let hue = if strength == 0 { 0 } else { (start + part * ahead / range) as u8 };
        Self { hue, strength, level: level as u8 }
    }
}
