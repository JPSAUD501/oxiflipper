// SPDX-License-Identifier: GPL-3.0-only

//! Our own apps as programs. What makes a program of an app is in `firmware/program`.
//!
//! With `every`, all apps of `crates/apps` are in it. `cargo apps` makes one static library of that and links each app from
//! there by its own name, so nothing of another app is in a package, and the slow half of the work is done once.

#![no_std]

pub use oxiflipper_program::{app, desk};

#[cfg(feature = "every")]
mod every {
    macro_rules! programs {
        ($($name:ident, $app:ty;)+) => {
            $(oxiflipper_program::app!($name, $app);)+
        };
    }
    oxiflipper_apps::every_app!(programs);
}
