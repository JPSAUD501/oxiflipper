// SPDX-License-Identifier: GPL-3.0-only

//! The display, for the updater alone. It never answers, so nothing here can wait for it: one that is broken takes as
//! long as one that works.

use oxiflipper_design::Frame;
use oxiflipper_parts::identity::{Identity, LENGTH};

use crate::{
    card::{set_speed, swap},
    clock::wait,
    pins::{DISPLAY_DATA, DISPLAY_RESET, DISPLAY_SELECT},
};

/// In kHz.
const SPEED: u32 = 4_000;

/// The pictures go between two things that the card does, over the same wires. The card sets its own speed again each
/// time that it is asked for something.
pub struct Display(());

impl Display {
    /// After [`open_slot`](crate::open_slot), which gives the wires. What each command is for is in the driver of the
    /// firmware.
    pub fn start() -> Self {
        DISPLAY_DATA.drive(false);
        DISPLAY_RESET.drive(false);
        wait(1000);
        DISPLAY_RESET.set(true);
        wait(1000);
        let (ratio, contrast) = identity().panel.contrast();
        let mut display = Self(());
        display.send(false, &[0xe2, 0xa2, 0xa0, 0xc8, 0x40, 0x20 | ratio, 0x81, contrast, 0x2f]);
        display.show(&Frame::new());
        display.send(false, &[0xa4, 0xaf]);
        display
    }

    /// It takes 2 ms.
    pub fn show(&mut self, frame: &Frame) {
        for (strip, pixels) in (0xb0..).zip(frame.strips()) {
            self.send(false, &[strip, 0x10, 0x00]);
            self.send(true, pixels);
        }
    }

    fn send(&mut self, is_picture: bool, bytes: &[u8]) {
        set_speed(SPEED);
        DISPLAY_DATA.set(is_picture);
        DISPLAY_SELECT.set(false);
        for byte in bytes {
            swap(*byte);
        }
        DISPLAY_SELECT.set(true);
    }
}

/// There are two displays, and only what the factory wrote says which one this is.
fn identity() -> Identity {
    const FACTORY: *const [u8; LENGTH] = 0x1fff_7000 as _;
    // SAFETY: the one-time memory is always there to read, and nothing here writes it.
    Identity::read(&unsafe { FACTORY.read_volatile() })
}
