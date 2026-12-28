// SPDX-License-Identifier: GPL-3.0-only

//! How long an update takes on this device with this card, and how much of it is done.

use oxiflipper_design::Text;
use oxiflipper_ui::Stays;
use oxiflipper_update::{COMPARE_PAGE, PUT_KILOBYTE, SAVE, WRITE_PAGE};

/// What an update has to read and to write, in KB. The files of its package say it before anything is read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Load {
    pub firmware: u32,
    /// The archive with the files for the card.
    pub files: u32,
    /// What is only read, such as the updater.
    pub others: u32,
}

/// How many KB of a package this card gives in a second.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Speed(pub u16);

/// Assumed, until a card was checked once.
impl Default for Speed {
    fn default() -> Self {
        Self(400)
    }
}

impl Speed {
    /// What a card did. Too short a time says nothing about it.
    pub fn of(kilobytes: u32, milliseconds: u32) -> Option<Self> {
        const SHORTEST: u32 = 500;
        if milliseconds < SHORTEST || kilobytes == 0 {
            return None;
        }
        let speed = kilobytes.saturating_mul(1000) / milliseconds;
        Some(Self(u16::try_from(speed).unwrap_or(u16::MAX).max(1)))
    }
}

/// Where an update is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Rest {
    /// How much of the time of all of it is over, in percent. It never goes back.
    pub bar: u8,
    /// In seconds. None when nobody knows, as when another firmware began it.
    pub left: Option<u16>,
}

// In milliseconds, and all Assumed.
/// From the last picture of the firmware to the first of the updater, and once more at the end.
const RESTARTS: u32 = 3_000;
/// The files of an archive are about so many times as large as the archive.
const UNPACKED: u32 = 2;
const KILOBYTES_OF_PAGE: u32 = 4;

/// To read so much, in milliseconds.
fn reads(kilobytes: u32, speed: Speed) -> u32 {
    kilobytes.saturating_mul(1000) / u32::from(speed.0.max(1))
}

impl Load {
    pub const fn all(self) -> u32 {
        self.firmware + self.files + self.others
    }

    /// What comes after the check, in milliseconds: the updater reads all of it once more, and then writes.
    fn install(self, speed: Speed) -> u32 {
        let pages = self.firmware.div_ceil(KILOBYTES_OF_PAGE);
        let writes = pages * (WRITE_PAGE + COMPARE_PAGE) + self.files.saturating_mul(UNPACKED * PUT_KILOBYTE);
        (RESTARTS + SAVE + writes).saturating_add(reads(self.all(), speed))
    }

    /// All of it, in seconds.
    pub fn seconds(self, speed: Speed) -> u16 {
        seconds(reads(self.all(), speed).saturating_add(self.install(speed)))
    }

    /// Where it is once so many KB of the first check are read. `begun` is the speed that was known at the start, which
    /// alone decides how much of the bar the check is, so that the bar never goes back. `now` is the one that the card
    /// has shown since, and the time goes by that.
    pub fn at(self, read: u32, begun: Speed, now: Speed) -> Rest {
        let (all, read) = (self.all(), read.min(self.all()));
        if all == 0 {
            return Rest::default();
        }
        let check = reads(all, begun);
        let share = u64::from(check) * 100 / u64::from(check.saturating_add(self.install(begun)));
        let left = seconds(reads(all - read, now).saturating_add(self.install(now)));
        Rest { bar: (share * u64::from(read) / u64::from(all)) as u8, left: Some(left) }
    }
}

fn seconds(milliseconds: u32) -> u16 {
    u16::try_from(milliseconds.div_ceil(1000)).unwrap_or(u16::MAX)
}

impl Rest {
    const BAR: &str = "Bar: ";
    const LEFT: &str = "Left: ";

    /// For the updater, which goes on from here.
    pub fn lines(self) -> Text<32> {
        Text::from_format(format_args!("{}{}\n{}{}\n", Self::BAR, self.bar, Self::LEFT, self.left.unwrap_or(0)))
    }

    /// From the text of [`ASKED`](crate::ASKED). It looks at bytes, as [`Reader::read`](crate::Reader::read) does.
    pub fn read(asked: &[u8]) -> Self {
        let bar = number(asked, Self::BAR).min(100) as u8;
        Self { bar, left: Some(number(asked, Self::LEFT)).filter(|left| *left > 0) }
    }

    /// Where it is when so much of what was left then is done, in percent. What is left goes by the bar, because that
    /// counts time.
    pub fn further(self, done: u8) -> Self {
        let still = 100 - u32::from(done.min(100));
        // Only what is done is 100.
        let bar = 100 - ((100 - u32::from(self.bar.min(100))) * still).div_ceil(100);
        Self { bar: bar as u8, left: self.left.map(|left| (u32::from(left) * still / 100) as u16) }
    }
}

/// What is not a digit ends it, and what nobody waits for is as long as it can be.
fn number(asked: &[u8], key: &str) -> u16 {
    let digits = crate::said(asked, key).iter().take_while(|byte| byte.is_ascii_digit());
    digits.fold(0, |number: u16, digit| number.saturating_mul(10).saturating_add(u16::from(digit - b'0')))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOAD: Load = Load { firmware: 800, files: 1500, others: 120 };

    /// The firmware and the updater are two programs, and the person sees one bar.
    #[test]
    fn the_bar_never_goes_back_from_the_first_picture_to_the_last() {
        for (begun, now) in [(400, 90), (90, 2000), (1, u16::MAX)].map(|(begun, now)| (Speed(begun), Speed(now))) {
            let check = (0..=LOAD.all()).step_by(20).map(|read| LOAD.at(read, begun, now));
            let end = LOAD.at(LOAD.all(), begun, now);
            let found = Rest::read(end.lines().as_str().as_bytes());
            assert_eq!(found, end);
            let bars: [u8; 223] = {
                let mut all = check.chain((0..=100).map(|done| found.further(done))).map(|rest| rest.bar);
                core::array::from_fn(|_| all.next().unwrap_or(100))
            };
            assert!(bars.is_sorted() && bars[222] == 100, "{begun:?} {now:?}");
        }
    }

    #[test]
    fn the_time_goes_by_what_the_card_does() {
        let left = |now| LOAD.at(LOAD.all() / 2, Speed::default(), Speed(now)).left;
        assert!(left(100) > left(400));
        assert_eq!(LOAD.at(0, Speed::default(), Speed::default()).left, Some(LOAD.seconds(Speed::default())));
    }
}
