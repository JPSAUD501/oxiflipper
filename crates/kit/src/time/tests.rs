// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Walks through the calendar as a person would, one day after the other.
#[test]
fn every_day_until_2105_is_the_one_of_the_calendar() {
    let mut days = 0;
    let mut weekday = 3;
    let week = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];
    for year in 1970..=2105_u16 {
        let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let lengths = [31, if is_leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        for (month, length) in (1..).zip(lengths) {
            for day in 1..=length {
                let last = DateTime::from_seconds(days * DAY + DAY - 1);
                assert_eq!((last.date(), last.time()), ([year, month, day], [23, 59, 59]));
                assert_eq!(DateTime::new([year, month, day], [23, 59, 59]), Some(last));
                assert_eq!(last.weekday(), week[weekday]);
                days += 1;
                weekday = (weekday + 1) % 7;
            }
            for day in length + 1..=32 {
                assert_eq!(DateTime::new([year, month, day], [0; 3]), None);
            }
        }
    }
}

#[test]
fn a_time_is_written_as_its_person_reads_it() {
    let at = |hour| DateTime::new([2026, 3, 9], [hour, 5, 7]).expect("a time");
    let clock = |hours, order| Clock { time: at(0), millisecond: 0, hours, order };
    let day = clock(Hours::Day, Order::DayMonthYear);
    let twelve = clock(Hours::Half { midnight: 12 }, Order::MonthDayYear);
    let zero = clock(Hours::Half { midnight: 0 }, Order::YearMonthDay);
    let all = |hour| [day, twelve, zero].map(|clock| clock.to_minute(at(hour)));
    for (hour, texts) in [
        (0, ["00:05", "12:05 AM", "00:05 AM"]),
        (1, ["01:05", "01:05 AM", "01:05 AM"]),
        (12, ["12:05", "12:05 PM", "12:05 PM"]),
        (13, ["13:05", "01:05 PM", "01:05 PM"]),
        (23, ["23:05", "11:05 PM", "11:05 PM"]),
    ] {
        assert_eq!(all(hour).each_ref().map(Line::as_str), texts);
    }
    assert_eq!(
        [day, twelve].map(|clock| clock.to_second(at(14))).each_ref().map(Line::as_str),
        ["14:05:07", "02:05:07 PM"]
    );
    let dates = [day, twelve, zero].map(|clock| clock.date(at(0)));
    assert_eq!(dates.each_ref().map(Line::as_str), ["09/03/2026", "03/09/2026", "2026/03/09"]);
}
