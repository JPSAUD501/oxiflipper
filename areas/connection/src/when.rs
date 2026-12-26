// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ui::Stays;
use oxiflipper_design::Text;
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{Both, Language};

/// When something was, as a person says it on the day that they ask.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct When {
    day: Day,
    hour: u8,
    minute: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
enum Day {
    Today,
    Yesterday,
    ThisYear { day: u8, month: u8 },
    Before { month: u8, year: u16 },
}

const YESTERDAY: Both = Both("Yesterday", "Ontem");
const MONTHS: [Both; 12] = [
    Both("Jan", "jan"),
    Both("Feb", "fev"),
    Both("Mar", "mar"),
    Both("Apr", "abr"),
    Both("May", "mai"),
    Both("Jun", "jun"),
    Both("Jul", "jul"),
    Both("Aug", "ago"),
    Both("Sep", "set"),
    Both("Oct", "out"),
    Both("Nov", "nov"),
    Both("Dec", "dez"),
];

/// The days since a day long ago. The year begins in March, so the day that not every year has is its last one.
fn days(stamp: Stamp) -> u32 {
    let month = (u32::from(stamp.month) + 9) % 12;
    let year = u32::from(stamp.year) - month / 10;
    365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + u32::from(stamp.day)
}

impl When {
    pub fn new(at: Stamp, now: Stamp) -> Self {
        let day = match days(now).checked_sub(days(at)) {
            Some(0) => Day::Today,
            Some(1) => Day::Yesterday,
            _ if at.year == now.year => Day::ThisYear { day: at.day, month: at.month },
            _ => Day::Before { month: at.month, year: at.year },
        };
        Self { day, hour: at.hour, minute: at.minute }
    }

    /// For the end of a row: the time of today, and only the day of what was before.
    pub fn short(self, language: Language) -> Text<16> {
        let month = |month: u8| MONTHS.get(usize::from(month).wrapping_sub(1)).map_or("", |month| month.of(language));
        match self.day {
            Day::Today => Text::from_format(format_args!("{:02}:{:02}", self.hour, self.minute)),
            Day::Yesterday => Text::of(YESTERDAY.of(language)),
            Day::ThisYear { day, month: of } => Text::from_format(format_args!("{day} {}", month(of))),
            Day::Before { month: of, year } => Text::from_format(format_args!("{} {year}", month(of))),
        }
    }

    /// The day and the time.
    pub fn long(self, language: Language) -> Text<24> {
        let day = self.short(language);
        match self.day {
            Day::Today => Text::of(day.as_str()),
            _ => Text::from_format(format_args!("{} {:02}:{:02}", day.as_str(), self.hour, self.minute)),
        }
    }
}
