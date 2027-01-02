// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

/// A moment, in local time, as both file systems keep it: from 1980 to 2107, in steps of two seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Stays)]
pub struct Stamp {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Stamp {
    /// What a file gets when nobody knows the time.
    pub const EARLIEST: Self = Self { year: 1980, month: 1, day: 1, hour: 0, minute: 0, second: 0 };

    /// Whether somebody set the clock that this came from. One that nobody did counts from the start of 2000, and
    /// [`Stamp::EARLIEST`] is before that.
    pub const fn is_known(self) -> bool {
        self.year > 2000
    }

    /// As FAT and exFAT have it.
    pub fn packed(self) -> u32 {
        let year = u32::from(self.year.clamp(1980, 2107) - 1980);
        let date = year << 9 | u32::from(self.month) << 5 | u32::from(self.day);
        let time = u32::from(self.hour) << 11 | u32::from(self.minute) << 5 | u32::from(self.second / 2);
        date << 16 | time
    }

    pub fn unpacked(packed: u32) -> Self {
        let part = |from: u32, bits: u32| (packed >> from & ((1 << bits) - 1)) as u8;
        Self {
            year: 1980 + (packed >> 25) as u16,
            month: part(21, 4),
            day: part(16, 5),
            hour: part(11, 5),
            minute: part(5, 6),
            second: part(0, 5) * 2,
        }
    }
}
