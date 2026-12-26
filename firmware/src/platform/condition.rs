// SPDX-License-Identifier: GPL-3.0-only

//! What the device knows about itself, from the date and the battery. Neither waits for the other.

use oxiflipper_design::Text;
use oxiflipper_services::{
    battery::Use,
    calendar::{seconds, weekday},
};
use oxiflipper_ui::{
    Condition, Date, Half,
    settings::{Clock, Hours, Midnight},
};

use crate::{calendar, power};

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
        ..Condition::default()
    };
    let stamp = calendar::now();
    // A clock that lost its power starts in 2000, and nobody has set one to that year.
    let Some(moment) = seconds(stamp).filter(|_| stamp.year > 2000) else { return condition };
    let (time, half) = face(clock, stamp.hour, stamp.minute);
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
pub fn face(clock: &Clock, hour: u8, minute: u8) -> (Text<8>, Option<Half>) {
    let (hour, half) = match clock.hours {
        Hours::H24 => (hour, None),
        Hours::H12 => {
            let shown = match hour % 12 {
                0 if hour == 12 || clock.midnight == Midnight::Twelve => 12,
                hour => hour,
            };
            (shown, Some(if hour < 12 { Half::Morning } else { Half::Afternoon }))
        }
    };
    (Text::from_format(format_args!("{hour:02}:{minute:02}")), half)
}
