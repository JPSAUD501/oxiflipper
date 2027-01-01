// SPDX-License-Identifier: GPL-3.0-only

/// A clock of the chip that TX can give to something outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Source {
    /// The slow crystal, at 32,768 Hz.
    Crystal,
    /// The one of the core, at 64 MHz.
    Core,
    /// This and all that follow are an oscillator inside the chip, which is only about right.
    Khz100,
    Khz200,
    Khz400,
    Khz800,
    Mhz1,
    Mhz2,
    Mhz4,
    Mhz8,
    Mhz16,
    Mhz24,
    Mhz32,
    Mhz48,
}

impl Source {
    pub const ALL: [Self; 14] = [
        Self::Crystal,
        Self::Core,
        Self::Khz100,
        Self::Khz200,
        Self::Khz400,
        Self::Khz800,
        Self::Mhz1,
        Self::Mhz2,
        Self::Mhz4,
        Self::Mhz8,
        Self::Mhz16,
        Self::Mhz24,
        Self::Mhz32,
        Self::Mhz48,
    ];

    pub const fn hertz(self) -> u32 {
        match self {
            Self::Crystal => 32_768,
            Self::Core => 64_000_000,
            Self::Khz100 => 100_000,
            Self::Khz200 => 200_000,
            Self::Khz400 => 400_000,
            Self::Khz800 => 800_000,
            Self::Mhz1 => 1_000_000,
            Self::Mhz2 => 2_000_000,
            Self::Mhz4 => 4_000_000,
            Self::Mhz8 => 8_000_000,
            Self::Mhz16 => 16_000_000,
            Self::Mhz24 => 24_000_000,
            Self::Mhz32 => 32_000_000,
            Self::Mhz48 => 48_000_000,
        }
    }

    /// MSIRANGE, for those that need the oscillator inside.
    pub const fn range(self) -> Option<u8> {
        (self as u8).checked_sub(Self::Khz100 as u8)
    }
}

/// By what a [`Source`] is divided on its way out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Divider {
    One,
    Two,
    Four,
    Eight,
    Sixteen,
}

/// The clock that comes nearest to so many hertz.
pub fn nearest(hertz: u32) -> (Source, Divider) {
    let all = Source::ALL.into_iter().flat_map(|source| Divider::ALL.map(|divider| (source, divider)));
    all.min_by_key(|(source, divider)| (source.hertz() / divider.by()).abs_diff(hertz))
        .unwrap_or((Source::Crystal, Divider::One))
}

impl Divider {
    pub const ALL: [Self; 5] = [Self::One, Self::Two, Self::Four, Self::Eight, Self::Sixteen];

    pub const fn by(self) -> u32 {
        1 << self as u8
    }
}
