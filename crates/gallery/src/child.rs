// SPDX-License-Identifier: GPL-3.0-only

//! Somebody who presses anything, to see what the screens make of it.

use std::env;

use oxiflipper_design::{Fit, Frame, Key};
use oxiflipper_ui::{App, Shell};

/// Uses the keys as a child would.
pub struct Child {
    random: u32,
}

impl Child {
    /// The same number makes it do the same.
    pub const fn new(random: u32) -> Self {
        Self { random }
    }

    /// A simple generator, so that a failure comes again (Numerical Recipes).
    fn pick(&mut self, below: u32) -> u32 {
        self.random = self.random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.random >> 16) % below
    }

    /// All that it finds has to have words that can be read. `name` is where it began.
    pub fn play<A: App>(&mut self, mut shell: Shell<A>, name: &str) {
        let mut now = 0;
        let mut wait = |shell: &mut Shell<A>, milliseconds: u32| {
            for _ in 0..milliseconds / 10 {
                now += 10;
                shell.tick(now);
                if let Some(record) = shell.lock_to_keep() {
                    shell.lock_is_kept(&record, true);
                }
                shell.show_on(&mut Frame::new());
            }
            now
        };
        // It is slow, and everybody waits for it, so only CI lets it play for long.
        let keys = if env::var_os("CI").is_some() { 200 } else { 50 };
        for _ in 0..keys {
            let key = Key::ALL[self.pick(6) as usize];
            let now = wait(&mut shell, 10 * self.pick(40));
            shell.down(key, now);
            let now = wait(&mut shell, [50, 600][usize::from(self.pick(4) == 0)]);
            shell.up(key, now);
            assert!(shell.draw().fit() < Fit::Broken, "from {name}, after {key:?}: {:?}", shell.look(0));
        }
    }
}
