// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;

/// The fingers on Left and Right. The last one that went down says which way, and when it comes up the other one counts
/// again if it is still there.
#[derive(Default)]
pub struct Sides {
    left: bool,
    right: bool,
    last: i32,
    /// It went down after the last step, and counts for one also when it is up again by then.
    is_new: bool,
}

impl Sides {
    /// Whether this was one of the two.
    pub fn press(&mut self, key: Key) -> bool {
        self.last = match key {
            Key::Left => -1,
            Key::Right => 1,
            _ => return false,
        };
        self.is_new = true;
        self.set(key, true);
        true
    }

    pub fn release(&mut self, key: Key) {
        self.set(key, false);
    }

    fn set(&mut self, key: Key, is_down: bool) {
        match key {
            Key::Left => self.left = is_down,
            Key::Right => self.right = is_down,
            _ => {}
        }
    }

    /// Which way to go in this step: -1 is left, 1 is right, and 0 is neither.
    pub fn take(&mut self) -> i32 {
        if core::mem::take(&mut self.is_new) || self.left && self.right {
            self.last
        } else {
            i32::from(self.right) - i32::from(self.left)
        }
    }
}
