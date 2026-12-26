// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Signal;

use crate::{feedback, light};

/// What a job says by itself, over what its screen says. What goes on is over when this is dropped, too.
pub struct Person(());

impl Person {
    pub const fn new() -> Self {
        Self(())
    }
}

impl oxiflipper_ports::Person for Person {
    fn signal(&self, signal: Signal) {
        let pattern = signal.pattern();
        light::say(Some(pattern));
        feedback::play(pattern);
    }

    fn quiet(&self) {
        light::say(None);
        feedback::hush();
    }
}

impl Drop for Person {
    fn drop(&mut self) {
        oxiflipper_ports::Person::quiet(self);
    }
}
