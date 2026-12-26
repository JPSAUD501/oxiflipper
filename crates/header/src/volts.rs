// SPDX-License-Identifier: GPL-3.0-only

/// What the converter compares a pin with. More than that reads as that, and up to 3.3 V does no harm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// Up to 2.048 V
    Fine,
    /// Up to 2.5 V
    Wide,
}

impl Scale {
    const fn full(self) -> u32 {
        match self {
            Self::Fine => 2_048,
            Self::Wide => 2_500,
        }
    }

    /// From what the converter says, which is 4095 for all of the scale.
    pub const fn millivolts(self, steps: u16) -> u16 {
        ((steps as u32 * self.full() + 4_095 / 2) / 4_095) as u16
    }
}

/// What the factory measured on this chip and wrote into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Factory {
    /// The inner reference, compared with 3.6 V.
    pub reference: u16,
    /// The thermometer at 30 °C, compared with 3 V.
    pub cold: u16,
    /// The thermometer at 130 °C, compared with 3 V.
    pub hot: u16,
}

impl Factory {
    /// The millivolts that the converter really compares with, from what it says of the inner reference. That is how one
    /// checks a scale. There are none on a chip that the factory did not measure.
    pub fn compares_with(self, steps: u16) -> Option<u16> {
        if matches!(self.reference, 0 | u16::MAX) {
            return None;
        }
        (u32::from(self.reference) * 3_600).checked_div(steps.into())?.try_into().ok()
    }

    /// How warm the chip is, in tenths of a degree Celsius.
    pub fn heat(self, steps: u16, scale: Scale) -> Option<i16> {
        if matches!(self.cold, 0 | u16::MAX) || self.hot <= self.cold {
            return None;
        }
        let (cold, hot) = (i64::from(self.cold) * 3_000, i64::from(self.hot) * 3_000);
        let now = i64::from(steps) * i64::from(scale.full());
        (300 + (now - cold) * 1_000 / (hot - cold)).try_into().ok()
    }
}
