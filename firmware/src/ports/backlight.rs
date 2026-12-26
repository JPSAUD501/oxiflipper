// SPDX-License-Identifier: GPL-3.0-only

use crate::light;

/// The lights that a person put behind the display, while a job shows colors to choose from. What the settings say is back
/// when this is dropped.
pub struct Backlight(());

impl Backlight {
    pub const fn new() -> Self {
        Self(())
    }
}

impl oxiflipper_ports::Backlight for Backlight {
    fn show(&self, colors: [[u8; 3]; 3]) {
        light::try_colors(Some(colors.map(Into::into)));
    }
}

impl Drop for Backlight {
    fn drop(&mut self) {
        light::try_colors(None);
    }
}
