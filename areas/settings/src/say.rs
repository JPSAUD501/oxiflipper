// SPDX-License-Identifier: GPL-3.0-only

//! Numbers, dates and times as a person writes them, in their language and in the form that they chose.

use oxiflipper_design::Text;
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{
    Both, Language,
    settings::{Alarm, Alarms, Clock, DateOrder, Days, Hours, Midnight, Units},
};

/// Where nothing is known.
pub(crate) const NOTHING: &str = "−";

const MONTHS: [Both; 12] = [
    Both("January", "Janeiro"),
    Both("February", "Fevereiro"),
    Both("March", "Março"),
    Both("April", "Abril"),
    Both("May", "Maio"),
    Both("June", "Junho"),
    Both("July", "Julho"),
    Both("August", "Agosto"),
    Both("September", "Setembro"),
    Both("October", "Outubro"),
    Both("November", "Novembro"),
    Both("December", "Dezembro"),
];

pub(crate) const DAYS: [Both; 7] = [
    Both("Monday", "Segunda"),
    Both("Tuesday", "Terça"),
    Both("Wednesday", "Quarta"),
    Both("Thursday", "Quinta"),
    Both("Friday", "Sexta"),
    Both("Saturday", "Sábado"),
    Both("Sunday", "Domingo"),
];

pub(crate) type Short = Text<32>;

macro_rules! short {
    ($($text:tt)*) => { $crate::say::Short::from_format(format_args!($($text)*)) };
}
pub(crate) use short;

/// A number that is counted in tenths or in hundredths.
fn decimal(number: i32, places: u32, language: Language) -> Short {
    let (sign, all, one) = (if number < 0 { "−" } else { "" }, number.unsigned_abs(), 10_u32.pow(places));
    let point = if language == Language::Portuguese { "," } else { "." };
    short!("{sign}{}{point}{:0width$}", all / one, all % one, width = places as usize)
}

/// How much a card has, as the maker of the card counts.
pub(crate) fn size(kilobytes: u64, language: Language) -> Short {
    match kilobytes {
        0..1_000 => short!("{kilobytes}\u{a0}KB"),
        1_000..999_500 => short!("{}\u{a0}MB", (kilobytes + 500) / 1_000),
        _ => {
            let tenths = i32::try_from((kilobytes + 50_000) / 100_000).unwrap_or(i32::MAX);
            short!("{}\u{a0}GB", decimal(tenths, 1, language).as_str())
        }
    }
}

/// How much goes through each second.
pub(crate) fn speed(bytes: u32) -> Short {
    if bytes < 1_000 { short!("{bytes} B/s") } else { short!("{} KB/s", bytes.saturating_add(500) / 1_000) }
}

pub(crate) fn volts(millivolts: u16, language: Language) -> Short {
    short!("{}\u{a0}V", decimal((i32::from(millivolts) + 5) / 10, 2, language).as_str())
}

/// What a cable gives. It says no current while there is none.
pub(crate) fn charger(millivolts: u16, milliamps: u16, language: Language) -> Short {
    let tenths = |thousandths: u16| decimal((i32::from(thousandths) + 50) / 100, 1, language);
    match milliamps {
        0 => short!("{}\u{a0}V", tenths(millivolts).as_str()),
        _ => short!("{}\u{a0}V, {}\u{a0}A", tenths(millivolts).as_str(), tenths(milliamps).as_str()),
    }
}

/// From tenths of a degree Celsius.
pub(crate) fn degrees(tenths: i16, units: Units, language: Language) -> Short {
    let tenths = i32::from(tenths);
    match units {
        Units::Metric => short!("{}\u{a0}°C", decimal(tenths, 1, language).as_str()),
        Units::Imperial => short!("{}\u{a0}°F", decimal((tenths * 9 + 2).div_euclid(5) + 320, 1, language).as_str()),
    }
}

/// How long something goes on, from seconds.
pub(crate) fn duration(seconds: u32) -> Short {
    let minutes = seconds / 60;
    match (minutes / 1_440, minutes / 60 % 24, minutes % 60) {
        (0, 0, minutes) => short!("{minutes}\u{a0}min"),
        (0, hours, minutes) => short!("{hours}\u{a0}h {minutes}\u{a0}min"),
        (days, hours, _) => short!("{days}\u{a0}d {hours}\u{a0}h"),
    }
}

/// The hour of the clock of 12 hours.
pub(crate) const fn hour_of_12(hour: u8, midnight: Midnight) -> u8 {
    match (hour, midnight) {
        (0, Midnight::Zero) => 0,
        (0 | 12, _) => 12,
        _ => hour % 12,
    }
}

pub(crate) const HALVES: [&str; 2] = ["AM", "PM"];

pub(crate) fn time(hour: u8, minute: u8, clock: &Clock) -> Short {
    match clock.hours {
        Hours::H24 => short!("{hour:02}:{minute:02}"),
        Hours::H12 => {
            let half = HALVES[usize::from(hour >= 12)];
            short!("{:02}:{minute:02} {half}", hour_of_12(hour, clock.midnight))
        }
    }
}

pub(crate) fn date(on: Stamp, order: DateOrder) -> Short {
    let Stamp { year, month, day, .. } = on;
    match order {
        DateOrder::DayFirst => short!("{day:02}/{month:02}/{year}"),
        DateOrder::MonthFirst => short!("{month:02}/{day:02}/{year}"),
        DateOrder::YearFirst => short!("{year}/{month:02}/{day:02}"),
    }
}

/// The same, where the year has no room.
pub(crate) fn day_and_month(on: Stamp, order: DateOrder) -> Short {
    let Stamp { month, day, .. } = on;
    match order {
        DateOrder::DayFirst => short!("{day:02}/{month:02}"),
        DateOrder::MonthFirst | DateOrder::YearFirst => short!("{month:02}/{day:02}"),
    }
}

/// From 1.
pub(crate) fn month(month: u8) -> Both {
    MONTHS[usize::from(month.clamp(1, 12) - 1)]
}

pub(crate) const fn days_in(year: u16, month: u8) -> u8 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// From 0 for Monday to 6 for Sunday.
pub(crate) fn weekday(on: Stamp) -> usize {
    // How far the first day of each month is from the one of January, for a year that begins in March.
    const MONTH: [usize; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = usize::from(on.year) - usize::from(on.month < 3);
    let from_sunday =
        year + year / 4 - year / 100 + year / 400 + MONTH[usize::from(on.month.clamp(1, 12) - 1)] + usize::from(on.day);
    (from_sunday + 6) % 7
}

/// On which days an alarm rings: at the end of a row, and after the time in a question.
pub(crate) const fn repeats(days: Days) -> (Both, Both) {
    match days {
        Days::NONE => (Both("Once", "Uma vez"), Both("once", "uma vez")),
        Days::EVERY => (Both("Every day", "Todo dia"), Both("every day", "todo dia")),
        Days::WEEK => (Both("Mon to Fri", "Seg a sex"), Both("Mon to Fri", "seg a sex")),
        Days::WEEKEND => (Both("Weekend", "Sáb e dom"), Both("weekend", "sáb e dom")),
        _ => (Both("Some days", "Alguns dias"), Both("some days", "alguns dias")),
    }
}

/// The same beside the hour of an alarm where a row has no room for more.
pub(crate) const fn repeats_shortly(days: Days) -> Both {
    match days {
        Days::NONE => Both("Once", "1 vez"),
        Days::EVERY => Both("Daily", "Diário"),
        Days::WEEK => Both("Mon-Fri", "Seg-sex"),
        Days::WEEKEND => Both("Sat, Sun", "Sáb, dom"),
        _ => Both("Some", "Alguns"),
    }
}

/// The minutes of a day.
pub(crate) const DAY: u32 = 24 * 60;

/// How many minutes there are until it rings. There are none while it is off.
pub(crate) fn rings_in(alarm: Alarm, now: Stamp) -> Option<u32> {
    let minute = |hour: u8, minute: u8| u32::from(hour) * 60 + u32::from(minute);
    let (at, now_at) = (minute(alarm.hour(), alarm.minute()), minute(now.hour, now.minute));
    if let Some((again_hour, again_minute)) = alarm.again() {
        // In the last of them it rings at any moment.
        return Some(((minute(again_hour, again_minute) + DAY - now_at) % DAY).max(1));
    }
    let today = weekday(now);
    // The same day a week from now is the last one there can be.
    let on = |days: &usize| alarm.days == Days::NONE || alarm.days.has((today + days) % 7);
    let days = (0..=7_usize).filter(on).find(|days| *days > 0 || at > now_at)?;
    alarm.is_on.then_some(days as u32 * DAY + at - now_at)
}

/// The one that rings first, or just one of them while nobody knows what time it is.
pub(crate) fn next_alarm(alarms: &Alarms, now: Option<Stamp>) -> Option<Alarm> {
    let on = alarms.iter().filter(|alarm| alarm.is_on);
    on.min_by_key(|alarm| now.and_then(|now| rings_in(*alarm, now)))
}

/// When it rings next: the hour and the minute.
pub(crate) fn rings_at(alarm: Alarm) -> (u8, u8) {
    alarm.again().unwrap_or((alarm.hour(), alarm.minute()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_of_the_week_comes_from_the_date() {
        let on = |year, month, day| weekday(Stamp { year, month, day, ..Stamp::EARLIEST });
        assert_eq!([on(2026, 12, 25), on(2000, 1, 1), on(2024, 2, 29), on(2099, 12, 31)], [4, 5, 3, 3]);
    }

    #[test]
    fn the_next_alarm_is_the_one_that_rings_first() {
        // A Friday, at 14:32.
        let now = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 32, second: 0 };
        let at = |hour, days, is_on| {
            let mut alarm = Alarm::at(hour, 0).unwrap_or(Alarm::FIRST);
            (alarm.days, alarm.is_on) = (days, is_on);
            alarm
        };
        assert_eq!(rings_in(at(15, Days::NONE, true), now), Some(28));
        assert_eq!(rings_in(at(7, Days::WEEK, true), now), Some(2 * 24 * 60 + 16 * 60 + 28));
        let friday = Days::NONE.turned(4);
        assert_eq!(rings_in(at(14, friday, true), now), Some(7 * 24 * 60 - 32));
        let mut alarms = Alarms::default();
        for alarm in [at(7, Days::WEEK, true), at(16, Days::EVERY, false), at(9, Days::WEEKEND, true)] {
            alarms.put(None, alarm);
        }
        assert_eq!(next_alarm(&alarms, Some(now)).map(Alarm::hour), Some(9));
    }

    #[test]
    fn numbers_are_rounded_and_written_in_the_language() {
        let (english, portuguese) = (Language::English, Language::Portuguese);
        assert_eq!(size(12_449_000, english).as_str(), "12.4\u{a0}GB");
        assert_eq!(size(999_600, portuguese).as_str(), "1,0\u{a0}GB");
        assert_eq!(volts(4_018, portuguese).as_str(), "4,02\u{a0}V");
        assert_eq!(charger(4_900, 480, english).as_str(), "4.9\u{a0}V, 0.5\u{a0}A");
        assert_eq!(degrees(246, Units::Imperial, english).as_str(), "76.3\u{a0}°F");
        assert_eq!(degrees(-52, Units::Metric, portuguese).as_str(), "−5,2\u{a0}°C");
        assert_eq!(degrees(-200, Units::Imperial, english).as_str(), "−4.0\u{a0}°F");
    }

    #[test]
    fn midnight_and_noon_are_written_as_the_person_chose() {
        let clock = |midnight| Clock { hours: Hours::H12, midnight, ..Clock::default() };
        assert_eq!(time(0, 5, &clock(Midnight::Zero)).as_str(), "00:05 AM");
        assert_eq!(time(0, 5, &clock(Midnight::Twelve)).as_str(), "12:05 AM");
        assert_eq!(time(12, 5, &clock(Midnight::Zero)).as_str(), "12:05 PM");
        assert_eq!(time(23, 5, &clock(Midnight::Zero)).as_str(), "11:05 PM");
    }
}
