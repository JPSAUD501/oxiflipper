// SPDX-License-Identifier: GPL-3.0-only

//! The colors that the person chose for the TV, as they go out with each picture of the display. The Video Game Module
//! reads them, and every other program that shows the display may.

use oxiflipper_ui::{
    NoOptions,
    options::Rgb,
    settings::{Look, Rainbow},
};

use crate::{Options, TvColor};

/// How a color goes out. Read in Momentum: the first byte says of what kind it is, and red, green and blue follow.
const CUSTOM: u8 = 1;
const RAINBOW: u8 = 2;

/// For the two colors of a picture that goes out.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct TvColors {
    pub drawing: u32,
    pub background: u32,
}

/// Also where this area is not shown yet, so that whoever sends the pictures asks the same way in both.
pub trait ForTv {
    /// `look` has the color of the light of the display, for who wants the TV to be like it.
    fn tv_colors(&self, look: &Look) -> TvColors;
}

/// Nobody could choose anything.
impl ForTv for NoOptions {
    fn tv_colors(&self, _: &Look) -> TvColors {
        TvColors::default()
    }
}

impl ForTv for Options {
    fn tv_colors(&self, look: &Look) -> TvColors {
        TvColors {
            drawing: self.tv_drawing.sent(self.tv_drawing_color, look),
            background: self.tv_background.sent(self.tv_background_color, look),
        }
    }
}

impl TvColor {
    fn sent(self, typed: Rgb, look: &Look) -> u32 {
        let has_rainbow = look.has_color && look.rainbow != Rainbow::Off;
        let color = match self {
            // As if there were no color in the message.
            Self::Own => return 0,
            Self::Rainbow => return RAINBOW.into(),
            Self::Backlight if has_rainbow => return RAINBOW.into(),
            Self::Backlight if look.has_color => Some(look.light_1),
            // The light that every Flipper comes with.
            Self::Backlight => Some(Look::default().light_1),
            Self::Typed => Some(typed),
            named => named.color(),
        };
        color.map_or(0, |Rgb([red, green, blue])| u32::from_le_bytes([CUSTOM, red, green, blue]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_module_gets_a_color_as_it_reads_it() {
        let mut look = Look { has_color: true, light_1: Rgb([1, 2, 3]), ..Look::default() };
        let mut options =
            Options { tv_drawing: TvColor::Orange, tv_background: TvColor::Backlight, ..Options::default() };
        let sent = |drawing, background| TvColors { drawing, background };
        assert_eq!(options.tv_colors(&look), sent(0x00_82_FF_01, 0x03_02_01_01));
        look.rainbow = Rainbow::Wave;
        (options.tv_drawing, options.tv_drawing_color) = (TvColor::Typed, Rgb([0xAA, 0xBB, 0xCC]));
        assert_eq!(options.tv_colors(&look), sent(0xCC_BB_AA_01, 2));
    }
}
