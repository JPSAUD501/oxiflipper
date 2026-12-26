// SPDX-License-Identifier: GPL-3.0-only

//! What our clocks and timers share: time that runs and stands still, the picture of a time in large digits, and an
//! alarm that goes on until somebody is there.

#![no_std]
#![forbid(unsafe_code)]

mod alarm;
mod elapsed;
mod face;
pub mod segments;

pub use alarm::Alarm;
pub use elapsed::Elapsed;
pub use face::{Face, Keys};

use oxiflipper_design::Line;

/// 25:00, with the minutes over 99 as they are.
pub fn minutes(seconds: u32) -> Line {
    Line::from_format(format_args!("{:02}:{:02}", seconds / 60, seconds % 60))
}

/// 00:01:00
pub fn hours(seconds: u32) -> Line {
    Line::from_format(format_args!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60))
}
