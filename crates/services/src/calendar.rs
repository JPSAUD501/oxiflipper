// SPDX-License-Identifier: GPL-3.0-only

//! The date and the time of day, as the clock of the chip keeps them. It knows the years from 2000 to 2099, and takes
//! every fourth for a leap year, which is right in all of them.

pub use oxiflipper_storage::Stamp;

pub const DAY: u32 = 24 * 60 * 60;

/// The two registers of the chip, in decimal digits of four bits each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Registers {
    pub time: u32,
    pub date: u32,
}

impl Registers {
    /// There are none for a year that they cannot say.
    pub fn from_stamp(stamp: Stamp) -> Option<Self> {
        let day = u32::from(weekday(seconds(stamp)?)) + 1;
        let time = digits(stamp.hour) << 16 | digits(stamp.minute) << 8 | digits(stamp.second);
        let date = digits((stamp.year - 2000) as u8) << 16 | day << 13 | digits(stamp.month) << 8 | digits(stamp.day);
        Some(Self { time, date })
    }

    /// There is none when they say no moment that there is, as when they lost their power for a while.
    pub fn stamp(self) -> Option<Stamp> {
        let stamp = Stamp {
            year: 2000 + u16::from(number(self.date >> 16 & 0xff)),
            month: number(self.date >> 8 & 0x1f),
            day: number(self.date & 0x3f),
            hour: number(self.time >> 16 & 0x3f),
            minute: number(self.time >> 8 & 0x7f),
            second: number(self.time & 0x7f),
        };
        seconds(stamp).map(|_| stamp)
    }
}

pub const fn digits(number: u8) -> u32 {
    ((number / 10) << 4 | (number % 10)) as u32
}

pub const fn number(digits: u32) -> u8 {
    (digits >> 4 & 0xf) as u8 * 10 + (digits & 0xf) as u8
}

/// The seconds since 2000 began, or nothing when there is no such moment.
pub fn seconds(stamp: Stamp) -> Option<u32> {
    let is_moment = (2000..=2099).contains(&stamp.year)
        && (1..=12).contains(&stamp.month)
        && (1..=days_in(stamp.year, stamp.month)).contains(&stamp.day)
        && stamp.hour < 24
        && stamp.minute < 60
        && stamp.second < 60;
    if !is_moment {
        return None;
    }
    let years = u32::from(stamp.year - 2000);
    let months: u32 = (1..stamp.month).map(|month| u32::from(days_in(stamp.year, month))).sum();
    let days = years * 365 + years.div_ceil(4) + months + u32::from(stamp.day) - 1;
    Some(days * DAY + u32::from(stamp.hour) * 3600 + u32::from(stamp.minute) * 60 + u32::from(stamp.second))
}

/// The moment that is this long after 2000 began.
pub fn at(seconds: u32) -> Stamp {
    let (mut days, rest) = (seconds / DAY, seconds % DAY);
    let mut year = 2000;
    while days >= days_in_year(year) {
        days -= days_in_year(year);
        year += 1;
    }
    let mut month = 1;
    while days >= u32::from(days_in(year, month)) {
        days -= u32::from(days_in(year, month));
        month += 1;
    }
    let (hour, minute, second) = ((rest / 3600) as u8, (rest / 60 % 60) as u8, (rest % 60) as u8);
    Stamp { year, month, day: days as u8 + 1, hour, minute, second }
}

/// The day of the week at this many seconds since 2000 began: 0 is Monday, and 6 is Sunday.
pub const fn weekday(seconds: u32) -> u8 {
    /// 2000 began on this one.
    const SATURDAY: u32 = 5;
    ((seconds / DAY + SATURDAY) % 7) as u8
}

pub const fn days_in(year: u16, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(4) => 29,
        2 => 28,
        _ => 31,
    }
}

const fn days_in_year(year: u16) -> u32 {
    if year.is_multiple_of(4) { 366 } else { 365 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seconds are those of `date -u -d "..." +%s`, less the 946684800 that 1970 is ahead.
    #[test]
    fn counts_as_the_computer_does() {
        let moments = [
            ((2000, 1, 1, 0, 0, 0), 0),
            ((2000, 2, 29, 23, 59, 59), 5_183_999),
            ((2026, 12, 25, 7, 30, 5), 851_499_005),
            ((2099, 12, 31, 23, 59, 59), 3_155_759_999),
        ];
        for ((year, month, day, hour, minute, second), count) in moments {
            let stamp = Stamp { year, month, day, hour, minute, second };
            assert_eq!((seconds(stamp), at(count)), (Some(count), stamp));
        }
        let every_day = (0..36525).map(|day| day * DAY);
        every_day.for_each(|moment| assert_eq!(seconds(at(moment)), Some(moment)));
    }

    /// Friday, 25 December 2026, 07:30:05, put together by hand from the tables of RM0434, 29.6.1 and 29.6.2.
    #[test]
    fn says_it_as_the_chip_does() {
        let stamp = Stamp { year: 2026, month: 12, day: 25, hour: 7, minute: 30, second: 5 };
        let registers = Registers { time: 0x07_30_05, date: 0x26_00_00 | 5 << 13 | 0x12_00 | 0x25 };
        assert_eq!(Registers::from_stamp(stamp), Some(registers));
        assert_eq!(registers.stamp(), Some(stamp));
        // Month 0 is what the shadow of a clock that never ran can say.
        assert_eq!(Registers { time: 0, date: 0 }.stamp(), None);
        assert_eq!(Registers::from_stamp(Stamp::EARLIEST), None);
    }
}
