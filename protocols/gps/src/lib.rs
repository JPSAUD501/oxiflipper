// SPDX-License-Identifier: GPL-3.0-only

//! What a GPS receiver on the header says, and how far a place is from here.
//!
//! A receiver sends lines of text by itself, about once a second: NMEA 0183. [`Receiver`] takes the bytes and the time, and
//! says where the Flipper [`is`](Receiver::here). [`Position::way_to`] says how to get to where a signal was captured.
//! [`Moment`] has the date, and [`Report`] what the other lines say, such as the satellites in the sky.
//!
//! Nothing here is a float: a position is in millionths of a degree, as the files have it.

#![no_std]
#![forbid(unsafe_code)]

mod moment;
mod receiver;
mod report;
mod sentence;
mod way;

pub use moment::{Date, Moment};
pub use receiver::{Here, Receiver};
pub use report::{Clock, Course, Doubt, Errors, Fix, FixKind, Mode, Report, Satellite, Sky, Talker, checksum};
pub use sentence::{Position, Sentence, Time};
pub use way::{Direction, Way};

/// How fast receivers speak, in baud. The modules that people buy start with the first one, and the second is the one of the
/// standard.
pub const SPEEDS: [u32; 6] = [9_600, 4_800, 19_200, 38_400, 57_600, 115_200];
