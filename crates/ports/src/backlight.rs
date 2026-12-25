// SPDX-License-Identifier: GPL-3.0-only

/// Three lights behind the display, each with a color of its own. Only a device that a person changed has them.
pub trait Backlight {
    /// Shows these at once, each as red, green and blue, until the next time. It never waits.
    fn show(&self, colors: [[u8; 3]; 3]);
}
