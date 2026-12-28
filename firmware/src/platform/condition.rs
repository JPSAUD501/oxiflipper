// SPDX-License-Identifier: GPL-3.0-only

//! What the device knows about itself, from the date and the battery. Neither waits for the other.

use oxiflipper_design::Text;
use oxiflipper_parts::gauge::is_tired;
use oxiflipper_services::{
    battery::Use,
    calendar::{seconds, weekday},
};
use oxiflipper_ui::{
    Condition, Date, Half,
    settings::{Clock, Hours, Midnight},
};

use crate::{calendar, clock, power};

/// From 1970 to 2000, in seconds.
const UNTIL_2000: u64 = 946_684_800;

/// All of it but the name of the device and who is connected, which are left as they come. It asks no chip and waits for
/// nobody, so it is for each time that the shell looks.
pub fn now(clock: &Clock) -> Condition {
    let known = power::known();
    let condition = Condition {
        battery: known.battery.map(|(reading, _)| reading.level),
        battery_health: known.battery.map(|(reading, _)| reading.health),
        charging: known.battery.is_some_and(|(_, does)| does == Use::Charging),
        has_cable: known.has_cable,
        is_limited: known.is_limited,
        is_battery_tired: known.battery.is_some_and(|(reading, _)| is_tired(reading.health.into())),
        ..Condition::default()
    };
    let stamp = calendar::now();
    // A clock that lost its power starts in 2000, and nobody has set one to that year.
    let Some(moment) = seconds(stamp).filter(|_| stamp.year > 2000) else { return condition };
    let (time, half) = face(stamp.hour, stamp.minute, clock);
    let time = if clock::is_exact() { time } else { Text::from_format(format_args!("~{}", time.as_str())) };
    Condition {
        time,
        seconds: stamp.second,
        half,
        // Ours begin with Monday, and those of the shell with Sunday.
        date: Some(Date { weekday: (weekday(moment) + 1) % 7, day: stamp.day, month: stamp.month }),
        clock: UNTIL_2000 + u64::from(moment),
        ..condition
    }
}

/// A time of day as the person reads it, and the half of the day when it does not say it by itself.
pub fn face(hour: u8, minute: u8, clock: &Clock) -> (Text<8>, Option<Half>) {
    let (hour, half) = match hour {
        _ if clock.hours == Hours::H24 => (hour, None),
        0 if clock.midnight == Midnight::Twelve => (12, Some(Half::Morning)),
        0..12 => (hour, Some(Half::Morning)),
        12 => (12, Some(Half::Afternoon)),
        _ => (hour - 12, Some(Half::Afternoon)),
    };
    (Text::from_format(format_args!("{hour:02}:{minute:02}")), half)
}
