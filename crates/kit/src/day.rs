// SPDX-License-Identifier: GPL-3.0-only

/// Whether the calendar has this year, month and day, from the year 1 to 9999. A [`DateTime`](crate::DateTime) only goes
/// back to 1970, and a person may be older than that.
pub const fn is_day([year, month, day]: [u16; 3]) -> bool {
    let is_leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let last = match month {
        2 => 28 + is_leap as u16,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    1 <= year && year <= 9999 && 1 <= day && day <= last
}
