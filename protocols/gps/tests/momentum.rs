// SPDX-License-Identifier: GPL-3.0-only

//! The same lines of a receiver here and in Momentum's own code.

use oxiflipper_files::Decimal;
use oxiflipper_golden::{Case, open};
use oxiflipper_gps::{Direction, Here, Position, Receiver, Time};

/// A coordinate is a float of 32 bits there, which is wrong by up to this many millionths of a degree.
const FLOAT: f64 = 16.0;

fn hear(lines: &[u8]) -> Here {
    let mut receiver = Receiver::new();
    receiver.feed(lines, 0);
    receiver.here(0)
}

/// What Momentum knows after these lines. What it never heard of is zero there, or 255.
struct Theirs {
    position: Option<(f64, f64)>,
    satellites: u32,
    time: [u8; 3],
}

impl Theirs {
    fn of(case: &Case) -> Self {
        let number = |key| case.find(key).map(|number| number.parse().expect("it is a number"));
        let mut time = case.get("time").split(':').map(|part| part.parse().expect("it is a number"));
        Self {
            position: number("latitude").zip(number("longitude")),
            satellites: case.get("satellites").parse().expect("it is a number"),
            time: std::array::from_fn(|_| time.next().expect("it has three parts")),
        }
    }

    /// Whether ours says the same.
    fn is_as(&self, ours: &Here) -> bool {
        let is_near = |ours: Decimal, theirs: f64| (ours.0 as f64 - theirs * 1e6).abs() <= FLOAT;
        let is_same_position = match (ours.position, self.position) {
            (None, None) => true,
            (Some(ours), Some((latitude, longitude))) => {
                is_near(ours.latitude, latitude) && is_near(ours.longitude, longitude)
            }
            _ => false,
        };
        is_same_position
            && ours.satellites.map_or(0, u32::from) == self.satellites
            && ours.time.map_or([0; 3], |time| [time.hour, time.minute, time.second]) == self.time
    }

    /// Whether there is such a place and such a time.
    fn is_possible(&self) -> bool {
        let [hour, minute, second] = self.time;
        let is_place =
            self.position.is_none_or(|(latitude, longitude)| latitude.abs() <= 90.0 && longitude.abs() <= 180.0);
        is_place && hour < 24 && minute < 60 && second <= 60 && self.satellites < 256
    }
}

/// Whether two lines became one, because the end of the first was lost. Momentum then hears none of them, or half of each.
fn has_lost_an_end(lines: &[u8]) -> bool {
    lines.split(|&byte| byte == b'\n').any(|line| line.iter().skip(1).any(|&byte| byte == b'$') || line.len() > 120)
}

#[test]
fn every_line_is_heard_as_momentum_does_or_better() {
    let golden = open("gps/lines");
    let mut differs = 0;
    for case in golden.cases() {
        let name = case.name();
        let lines = case.quoted("lines");
        let ours = hear(&lines);
        let theirs = Theirs::of(case);
        if let Some((_, wanted)) = DIFFERENT.iter().find(|(other, _)| *other == name) {
            assert_eq!(ours, *wanted, "{name}");
            assert!(!theirs.is_as(&ours), "{name} is not different any more");
        } else if !theirs.is_as(&ours) {
            // A damaged line without a checksum gives Momentum a place that is none, or one that we doubt.
            let without_place = Theirs { position: None, ..theirs };
            let is_doubt = ours.position.is_none() && without_place.is_as(&ours);
            assert!(is_doubt || !theirs.is_possible() || has_lost_an_end(&lines), "{name}: {ours:?}");
            differs += 1;
        }
    }
    assert!(differs * 20 < golden.cases().len(), "{differs} of {}", golden.cases().len());
    for (name, _) in DIFFERENT {
        assert!(golden.cases().iter().any(|case| case.name() == *name), "there is no case {name}");
    }
}

const fn here(position: Option<(i64, i64)>, satellites: Option<u8>, time: Option<[u8; 3]>) -> Here {
    Here {
        position: match position {
            Some((latitude, longitude)) => {
                Some(Position { latitude: Decimal(latitude), longitude: Decimal(longitude) })
            }
            None => None,
        },
        satellites,
        time: match time {
            Some([hour, minute, second]) => Some(Time { hour, minute, second }),
            None => None,
        },
    }
}

/// Where we know something else on purpose.
const DIFFERENT: &[(&str, Here)] = &[
    // It says that the time is 255:255:255.
    ("nothing is known", here(None, Some(0), None)),
    // The receiver says that this place is an old one. Momentum shows the way from it as if it were here.
    ("the position is lost, and repeated with a V", here(None, None, Some([8, 18, 37]))),
    ("the position is lost, and a GGA says 0", here(None, Some(0), Some([12, 35, 20]))),
    // A line starts at its mark, wherever that is.
    ("the end of a line was lost", here(Some((-37_860_833, 145_122_667)), None, Some([8, 18, 36]))),
    // Without a side, it is in the sea at 0 degrees.
    ("no side", here(None, None, Some([8, 18, 36]))),
    // There are no such places, times and skies.
    ("more degrees than there are", here(None, None, Some([8, 18, 36]))),
    ("61 minutes of a degree", here(None, None, Some([8, 18, 36]))),
    ("a minus before a latitude", here(None, None, Some([8, 18, 36]))),
    ("the 25th hour", here(Some((-37_860_833, 145_122_667)), None, None)),
    ("300 satellites", here(Some((48_117_300, 11_516_667)), None, Some([12, 35, 19]))),
];

/// Momentum counts what is north and what is east in degrees. But a degree to the east gets shorter towards the poles, so
/// its direction is wrong there, and over the date line it is the opposite. Ours is where the shortest way starts.
const OTHER_DIRECTIONS: &[(&str, Option<Direction>)] = &[
    ("the same place", None),
    ("over the date line", Some(Direction::East)),
    ("over the pole", Some(Direction::North)),
    ("almost to the other side", Some(Direction::NorthEast)),
];

#[test]
fn a_place_is_as_far_as_momentum_says() {
    let golden = open("gps/ways");
    for case in golden.cases() {
        let place = |key| {
            let (latitude, longitude) = case.get(key).split_once(' ').expect("it is a place");
            let decimal = |number: &str| Decimal((number.parse::<f64>().expect("a number") * 1e6).round() as i64);
            Position { latitude: decimal(latitude), longitude: decimal(longitude) }
        };
        let way = place("from").way_to(&place("to"));
        let ours = f64::from(way.centimeters) / 100.0;
        let theirs = case.get("distance");
        let (theirs, unit) = match theirs.strip_suffix("km") {
            Some(theirs) => (theirs, 1_000.0),
            None => (theirs.trim_end_matches('m'), 1.0),
        };
        let theirs: f64 = theirs.parse::<f64>().expect("a number") * unit;
        // Two places in floats of 32 bits, at the worst, and what is not printed.
        let slack = 2.5 + unit / 200.0 + theirs * 1e-6;
        assert!((ours - theirs).abs() < slack, "{}: {ours} and not {theirs}", case.name());

        let direction = match case.get("direction") {
            "N" => Direction::North,
            "NE" => Direction::NorthEast,
            "E" => Direction::East,
            "SE" => Direction::SouthEast,
            "S" => Direction::South,
            "SW" => Direction::SouthWest,
            "W" => Direction::West,
            _ => Direction::NorthWest,
        };
        let other = OTHER_DIRECTIONS.iter().find(|(name, _)| *name == case.name());
        assert_eq!(way.direction, other.map_or(Some(direction), |(_, other)| *other), "{}", case.name());
        assert!(other.is_none_or(|(_, other)| *other != Some(direction)), "{} is not different any more", case.name());
    }
}
