// SPDX-License-Identifier: GPL-3.0-only

//! The display, for the updater alone. It is on the wires of the card, so this is only for when no card is selected. It
//! never answers, so nothing here can wait for it: one that is broken takes as long as one that works.

use oxiflipper_design::Frame;
use oxiflipper_parts::{
    identity::{self, Panel},
    panel,
};

use crate::{
    card::set_speed,
    clock::wait,
    pins::{DISPLAY_DATA, DISPLAY_RESET, DISPLAY_SELECT},
    port::swap,
};

pub struct Display(());

impl Display {
    /// After [`open_slot`](crate::open_slot), which holds it in its reset.
    pub fn start() -> Self {
        DISPLAY_DATA.drive(false);
        wait(1000);
        DISPLAY_RESET.set(true);
        wait(1000);
        let mut display = Self(());
        send(false, &panel::start(which().voltages(0)));
        display.show(&Frame::new());
        send(false, &panel::ON);
        display
    }

    pub fn show(&mut self, frame: &Frame) {
        for (strip, pixels) in (0..).zip(frame.strips()) {
            send(false, &panel::strip(strip));
            send(true, pixels);
        }
    }
}

fn send(is_pixels: bool, bytes: &[u8]) {
    set_speed(panel::KILOHERTZ);
    DISPLAY_DATA.set(is_pixels);
    DISPLAY_SELECT.set(false);
    for byte in bytes {
        swap(*byte);
    }
    DISPLAY_SELECT.set(true);
}

fn which() -> Panel {
    const FACTORY: *const [u8; identity::LENGTH] = 0x1fff_7000 as _;
    // SAFETY: the one-time memory is always there to read, and nothing here writes it.
    Panel::read(&unsafe { FACTORY.read_volatile() })
}
