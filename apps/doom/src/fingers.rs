// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Touch};

use crate::world::Will;

/// The keys that are down, and those that were for less than a step.
#[derive(Default)]
pub struct Fingers {
    walks: Pair,
    turns: Pair,
    shoots: bool,
    /// A shot that was asked for and did not go off yet, because the gun was not back.
    waits: bool,
}

/// Two keys that want the opposite, 1 and -1. With both down it is the one from last.
#[derive(Default)]
struct Pair {
    more: bool,
    less: bool,
    last: i32,
    is_new: bool,
}

impl Pair {
    fn press(&mut self, way: i32) {
        *self.key(way) = true;
        (self.last, self.is_new) = (way, true);
    }

    fn key(&mut self, way: i32) -> &mut bool {
        if way > 0 { &mut self.more } else { &mut self.less }
    }

    fn wants(&mut self) -> i32 {
        // A quick tap counts for one step, even when it is over by now.
        if core::mem::take(&mut self.is_new) || self.more && self.less {
            self.last
        } else {
            i32::from(self.more) - i32::from(self.less)
        }
    }
}

impl Fingers {
    pub fn touch(&mut self, touch: Touch) {
        let (key, is_down) = match touch {
            Touch::Press(key) => (key, true),
            Touch::Release(key) => (key, false),
            _ => return,
        };
        let (pair, way) = match key {
            Key::Up => (&mut self.walks, 1),
            Key::Down => (&mut self.walks, -1),
            Key::Right => (&mut self.turns, 1),
            Key::Left => (&mut self.turns, -1),
            Key::Ok => {
                self.shoots = is_down;
                self.waits |= is_down;
                return;
            }
            Key::Back => return,
        };
        if is_down {
            pair.press(way);
        } else {
            *pair.key(way) = false;
        }
    }

    /// What they want in the next step.
    pub fn will(&mut self) -> Will {
        Will { walks: self.walks.wants(), turns: self.turns.wants(), shoots: self.shoots || self.waits }
    }

    pub fn has_shot(&mut self) {
        self.waits = false;
    }
}
