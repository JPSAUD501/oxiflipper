// SPDX-License-Identifier: GPL-3.0-only

//! Two areas that are one place to the person. [`Home`] is the first screen of the device, which needs no card: the tabs
//! with the things of the person, the dolphin behind them with its eight arrows, and the clock. [`Mine`] is what they look
//! at now and then, and what comes the first time that the device is on. That comes from the card.

#![no_std]
#![forbid(unsafe_code)]

mod agent;
mod crashes;
mod dolphin;
mod gifts;
mod guests;
mod home;
mod leads;
mod look;
mod memory;
pub mod mine;
mod news;
mod notes;
mod rows;
mod tabs;
mod untold;
mod words;
mod work;

pub use agent::{Known, Lists, answer, read};
pub use crashes::{Fact, name_at as crash_name};
pub use dolphin::SAYS_FOR;
pub use gifts::gift;
pub use guests::{
    ALARM, BATTERY_EMPTY, BATTERY_LOW, BIRTHDAY, CRASH, Crash, FIRST, NO_KEYS, Notice, OTHER_VERSION, crash,
};
pub use home::Home;
pub use look::run;
pub use mine::Mine;
pub use news::{Changed, News};
pub use work::{Edge, Found, Look, Part, Seen, Shelf, Side, Work};

/// How long what comes by itself waits for somebody to be there before the device turns off.
const HOUR: u32 = 3_600_000;
const CARD_PAGE: &str = "settings.card";
