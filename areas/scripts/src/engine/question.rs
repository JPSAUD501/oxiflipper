// SPDX-License-Identifier: GPL-3.0-only

//! The question for a text: how long it may be, and what it starts with.
//!
//! Its rules are those of Momentum, whose scripts count on them. A text that is longer than the most makes room for itself,
//! and a most that comes after it cannot be less than it.

use oxiflipper_design::Line;
use oxiflipper_script::{Fault, Text, Value, Values};

use super::life::refuse;
use super::texts::utf8;
use crate::work::{Refusal, Screen};

/// What a question has that says nothing about it.
const MOST: u16 = 32;
const LEAST: u16 = 1;

/// The bytes that the keyboard has room for.
const ROOM: usize = 4 * oxiflipper_design::LONGEST;

fn count(text: &[u8]) -> usize {
    utf8(text).chars().count()
}

/// Whether the question can have this, when it is about its lengths. `starts` is the text that it starts with by now.
pub fn check(values: &mut dyn Values, name: &str, value: Value, starts: Value) -> Result<(), Fault> {
    let bytes = |values: &dyn Values, text| {
        values.read_as::<Text>(text).map_or((0, 0), |text| {
            let text = values.text(text);
            (text.len(), count(text))
        })
    };
    let refusal = match name {
        "defaultText" if bytes(values, value).0 > ROOM => Refusal::TooLong,
        "maxLength" if (values.number(value).unwrap_or(0.0) as usize) < bytes(values, starts).1 => {
            Refusal::ShorterThanText
        }
        _ => return Ok(()),
    };
    Err(refuse(values, refusal, name))
}

/// The question with what the script said about it.
pub fn screen(starts: Line, [least, most]: [Option<f64>; 2], clears: bool, is_free: bool) -> Screen {
    // More than there is room for is as much as there is.
    let most = most.map_or(MOST, |most| most as u16).max(starts.count() as u16).clamp(1, ROOM as u16);
    let least = least.map_or(LEAST, |least| least as u16).min(most);
    Screen::Text { starts, least, most, clears, is_free }
}
