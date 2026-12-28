// SPDX-License-Identifier: GPL-3.0-only

//! The lines that do not say where the receiver is, here and in Momentum's parser of each.

use std::collections::BTreeMap;

use oxiflipper_files::Decimal;
use oxiflipper_golden::{Case, open};
use oxiflipper_gps::{FixKind, Mode, Moment, Report, Satellite, Talker, Time, checksum};
use proptest::prelude::*;

/// What is known, by the names that the oracle gives it.
type Known = BTreeMap<String, String>;

fn ours(line: &[u8]) -> Known {
    let mut known = Known::new();
    let mut add = |key: &str, value: Option<String>| {
        known.extend(value.map(|value| (key.to_owned(), value)));
    };
    let number = |number: Option<Decimal>| number.map(|number| number.0.to_string());
    let clock =
        |time: Option<Time>| time.map(|Time { hour, minute, second }| format!("{hour:02}:{minute:02}:{second:02}"));
    let seconds = |moment: Option<Moment>| moment.map(|moment| moment.seconds().to_string());
    let kind = match Report::read(line) {
        Some(Report::Course(course)) => {
            add("true", number(course.from_north));
            add("magnetic", number(course.from_magnetic_north));
            add("knots", number(course.knots));
            add("kph", number(course.kilometers_per_hour));
            let letter = course.mode.map(|mode| match mode {
                Mode::Autonomous => "A",
                Mode::Differential => "D",
                Mode::Simulated => "S",
                Mode::NotValid => "N",
                other => panic!("no line has {other:?}"),
            });
            add("mode", letter.map(str::to_owned));
            "VTG"
        }
        Some(Report::Fix(fix)) => {
            add("mode", Some(if fix.is_forced { "M" } else { "A" }.to_owned()));
            let kind = fix.kind.map(|kind| match kind {
                FixKind::Nowhere => 1,
                FixKind::WithoutHeight => 2,
                FixKind::WithHeight => 3,
            });
            add("fix", kind.map(|kind| kind.to_string()));
            for (place, satellite) in fix.satellites.iter().enumerate() {
                add(&format!("satellite_{place}"), satellite.map(|satellite| satellite.to_string()));
            }
            add("pdop", number(fix.dilution));
            add("hdop", number(fix.horizontal_dilution));
            add("vdop", number(fix.vertical_dilution));
            "GSA"
        }
        Some(Report::Sky(sky)) => {
            add("line", Some(sky.line.to_string()));
            add("lines", Some(sky.lines.to_string()));
            add("in_view", sky.in_view.map(|count| count.to_string()));
            for (place, satellite) in sky.satellites.iter().enumerate() {
                let text = satellite.map(|Satellite { number, elevation, azimuth, strength }| {
                    let (elevation, azimuth) = (elevation.unwrap_or(0), azimuth.unwrap_or(0));
                    format!("{number} {elevation} {azimuth} {}", strength.unwrap_or(0))
                });
                add(&format!("satellite_{place}"), text);
            }
            "GSV"
        }
        Some(Report::Errors(errors)) => {
            add("time", clock(errors.time));
            add("ranges", number(errors.ranges));
            add("length", number(errors.length));
            add("width", number(errors.width));
            add("direction", number(errors.direction));
            add("latitude", number(errors.latitude));
            add("longitude", number(errors.longitude));
            add("height", number(errors.height));
            "GST"
        }
        Some(Report::Doubt(doubt)) => {
            add("time", clock(doubt.time));
            add("latitude", number(doubt.latitude));
            add("longitude", number(doubt.longitude));
            add("height", number(doubt.height));
            add("satellite", doubt.satellite.map(|satellite| satellite.to_string()));
            add("probability", number(doubt.probability));
            add("bias", number(doubt.bias));
            add("deviation", number(doubt.deviation));
            "GBS"
        }
        Some(Report::Clock(clock)) => {
            add("seconds", seconds(clock.moment));
            add("zone", clock.to_utc.map(|minutes| minutes.to_string()));
            "ZDA"
        }
        None => {
            add("seconds", seconds(Moment::read(line)));
            return known;
        }
    };
    add("kind", Some(kind.to_owned()));
    known
}

/// What Momentum knows. It makes a zero of a whole number that is not there, and no satellite has that one.
fn theirs(case: &Case) -> Known {
    let mut known: Known = case.fields().map(|(key, value)| (key.to_owned(), value.to_owned())).collect();
    for key in ["line", "checksum", "talker"] {
        // The name of the line itself, and the number of a line of the sky.
        if key != "line" || case.all("line").count() == 1 {
            known.remove(key);
        }
    }
    known.retain(|key, value| !(key.starts_with("satellite") && (value == "0" || value == "0 0 0 0")));
    if let Some((hours, minutes)) = known.remove("hours").zip(known.remove("minutes")) {
        let (hours, minutes): (i32, i32) = (hours.parse().expect("a number"), minutes.parse().expect("a number"));
        known.insert("zone".to_owned(), (hours * 60 + if hours < 0 { -minutes } else { minutes }).to_string());
    }
    if known.get("kind").is_some_and(|kind| kind == "RMC") {
        known.remove("kind");
    }
    known
}

#[test]
fn every_report_says_what_momentum_reads_or_better() {
    let golden = open("gps/reports");
    for case in golden.cases() {
        let line = case.all("line").next().expect("it has a line").as_bytes();
        let (mut ours, mut theirs) = (ours(line), theirs(case));
        let mut is_better = |key: &str, one: Option<&str>, other: Option<&str>| {
            assert_eq!(ours.remove(key).as_deref(), one, "{}", case.name());
            assert_eq!(theirs.remove(key).as_deref(), other, "{}", case.name());
        };
        match case.name() {
            // What comes after the satellites is the number of a signal, and no satellite of its own.
            "a satellite and the number of a signal" => is_better("satellite_1", None, Some("1 0 0 0")),
            // It would be the third of March.
            "a day that no calendar has" => is_better("seconds", None, Some("1677844800")),
            // A zone that is not there is not the one of London.
            "a day that is not known" => is_better("zone", None, Some("0")),
            _ => {}
        }
        assert_eq!(ours, theirs, "{}", case.name());

        let body = line[1..].split(|&byte| byte == b'*').next().expect("it has a body");
        assert_eq!(checksum(body).to_string(), case.get("checksum"), "{}", case.name());
        let talker = match Talker::of(line) {
            Some(Talker::Gps) => Some("GP"),
            Some(Talker::Glonass) => Some("GL"),
            Some(Talker::Galileo) => Some("GA"),
            Some(Talker::BeiDou) => Some("GB"),
            Some(Talker::Several) => Some("GN"),
            Some(other) => panic!("{}: {other:?}", case.name()),
            None => None,
        };
        assert_eq!(talker, case.find("talker"), "{}", case.name());
    }
}

proptest! {
    #[test]
    fn no_line_does_harm(kind in "VTG|GSA|GSV|GST|GBS|ZDA|RMC", rest in "[0-9TMNKAV .,,,,+-]{0,100}") {
        let line = format!("$GP{kind},{rest}");
        let _ = (Report::read(line.as_bytes()), Moment::read(line.as_bytes()));
    }
}
