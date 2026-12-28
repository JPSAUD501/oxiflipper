// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Signal;
use oxiflipper_ports::Sign;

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

    fn own(&self, sign: Sign) {
        match sign {
            Sign::Light { color, milliseconds } => light::shine_in(color.into(), milliseconds),
            Sign::Vibration { milliseconds } => feedback::push(milliseconds),
            Sign::Tone { hertz, milliseconds } => feedback::sing(hertz, milliseconds),
            Sign::Display { is_lit } => light::keep_display(is_lit),
        }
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
