// SPDX-License-Identifier: GPL-3.0-only

/// What of the filter is heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mix(u8);

impl Mix {
    /// The sound does not go through the filter.
    pub const NONE: Self = Self(0);
    pub const COUNT: u8 = 8;
    /// The filter runs, and nobody hears it.
    const OTHER: Self = Self(Self::COUNT);

    /// As an instrument and a file have it: none, low, high, band, low and high, high and band, low and band, all. An
    /// effect can ask for one more than these, and with it the sound stays as it is.
    pub const fn from_byte(byte: u8) -> Self {
        if byte < Self::COUNT { Self(byte) } else { Self::OTHER }
    }

    /// Low, high and band.
    const fn parts(self) -> [bool; 3] {
        match self.0 {
            1 => [true, false, false],
            2 => [false, true, false],
            3 => [false, false, true],
            4 => [true, true, false],
            5 => [false, true, true],
            6 => [true, false, true],
            _ => [true, true, true],
        }
    }
}

#[derive(Clone, Debug)]
pub struct Filter {
    cutoff: i32,
    resonance: i32,
    low: i32,
    band: i32,
}

impl Filter {
    pub(crate) const NEW: Self = Self { cutoff: 0, resonance: 0, low: 0, band: 0 };

    /// The cutoff goes up to 0x7ff, and the resonance to 0xff.
    pub fn set(&mut self, cutoff: u16, resonance: u16) {
        self.cutoff = i32::from(cutoff) << 5;
        self.resonance = i32::from(resonance) * 11 / 6 - 200;
    }

    pub const fn clear(&mut self) {
        (self.low, self.band) = (0, 0);
    }

    /// With much resonance it can go round, as Momentum's does.
    pub(crate) fn next(&mut self, input: i32, mix: Mix) -> i32 {
        if mix == Mix::NONE {
            return input;
        }
        let part = |factor: i32, of: i32, by: u32| factor.wrapping_mul(of) >> by;
        self.low = self.low.wrapping_add(part(self.cutoff, self.band, 16));
        let high = (input / 8).wrapping_sub(self.low).wrapping_sub(part(256 - self.resonance, self.band, 8));
        self.band = self.band.wrapping_add(part(self.cutoff, high, 16));
        if mix == Mix::OTHER {
            return input;
        }
        let heard = [self.low, high, self.band].into_iter().zip(mix.parts()).filter(|(_, is_heard)| *is_heard);
        heard.fold(0i32, |sum, (part, _)| sum.wrapping_add(part.wrapping_mul(8)))
    }
}
