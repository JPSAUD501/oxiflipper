// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;

use crate::sides::Sides;

/// The fingers on the four arrows, for a game that goes every way. Each pair is as Left and Right are in
/// [`Arcade`](crate::Arcade): the last one that went down counts, and one that was only tapped counts for one step.
#[derive(Default)]
pub struct Arrows {
    across: Sides,
    down: Sides,
}

impl Arrows {
    /// Whether this was one of them.
    pub fn press(&mut self, key: Key) -> bool {
        match key {
            Key::Up => self.down.press(Key::Left),
            Key::Down => self.down.press(Key::Right),
            _ => self.across.press(key),
        }
    }

    pub fn release(&mut self, key: Key) {
        match key {
            Key::Up => self.down.release(Key::Left),
            Key::Down => self.down.release(Key::Right),
            _ => self.across.release(key),
        }
    }

    /// Which way to go in this step, to the right and down: each is -1, 0 or 1.
    pub fn take(&mut self) -> (i32, i32) {
        (self.across.take(), self.down.take())
    }
}
