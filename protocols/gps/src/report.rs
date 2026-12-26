// SPDX-License-Identifier: GPL-3.0-only

use core::str;

use oxiflipper_files::Decimal;

use crate::sentence::{Shape, ZDA, fields, sound, time, unsigned, whole};
use crate::{Moment, Time};

/// Whose satellites a line is about: its first two letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Talker {
    Gps,
    Glonass,
    Galileo,
    BeiDou,
    Qzss,
    NavIc,
    /// More than one of them together.
    Several,
    /// Some other device, by its letters.
    Other([u8; 2]),
}

/// What a line says beyond where the receiver is, which is in a [`Sentence`](crate::Sentence). What the receiver left out
/// is None, and is never a zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    Course(Course),
    Fix(Fix),
    Sky(Sky),
    Errors(Errors),
    Doubt(Doubt),
    Clock(Clock),
}

/// VTG: where it goes, and how fast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Course {
    /// In degrees from the true north, clockwise.
    pub from_north: Option<Decimal>,
    /// In degrees from where a compass points.
    pub from_magnetic_north: Option<Decimal>,
    pub knots: Option<Decimal>,
    pub kilometers_per_hour: Option<Decimal>,
    /// Receivers from before NMEA 2.3 do not say it.
    pub mode: Option<Mode>,
}

/// How a receiver knows what it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Autonomous,
    /// With corrections from a station on the ground.
    Differential,
    Precise,
    /// To centimeters, with a station nearby.
    RealTime,
    /// The same, before it is sure.
    RealTimeFloat,
    /// From where it was, and how it moved since.
    Estimated,
    Manual,
    Simulated,
    NotValid,
}

/// GSA: which satellites the position is made of, and how well they stand in the sky.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fix {
    pub kind: Option<FixKind>,
    /// The person told it to work with or without a height, and it does not choose by itself.
    pub is_forced: bool,
    /// By their numbers, and in any place.
    pub satellites: [Option<u16>; 12],
    /// How much the place of the satellites makes an error larger. 1 is ideal, and more than 10 is bad.
    pub dilution: Option<Decimal>,
    pub horizontal_dilution: Option<Decimal>,
    pub vertical_dilution: Option<Decimal>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixKind {
    Nowhere,
    WithoutHeight,
    WithHeight,
}

/// GSV: the satellites in the sky, up to four in each line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sky {
    /// Which line of how many it is, from 1 on. All of them together are the sky of one [`Talker`].
    pub line: u8,
    pub lines: u8,
    /// In all of the lines.
    pub in_view: Option<u8>,
    pub satellites: [Option<Satellite>; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Satellite {
    pub number: u16,
    /// In degrees over the horizon.
    pub elevation: Option<i8>,
    /// In degrees from the true north, clockwise.
    pub azimuth: Option<u16>,
    /// In dB-Hz. None is a satellite that should be there and is not heard.
    pub strength: Option<u8>,
}

/// GST: how wrong the position may be. These are standard deviations, in meters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Errors {
    pub time: Option<Time>,
    /// Of the distances to the satellites.
    pub ranges: Option<Decimal>,
    /// The errors on the ground make an ellipse: how long it is, how wide, and to where its long side points, in degrees
    /// from the true north.
    pub length: Option<Decimal>,
    pub width: Option<Decimal>,
    pub direction: Option<Decimal>,
    pub latitude: Option<Decimal>,
    pub longitude: Option<Decimal>,
    pub height: Option<Decimal>,
}

/// GBS: how wrong the position is expected to be, in meters, and which satellite says something else than the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Doubt {
    pub time: Option<Time>,
    pub latitude: Option<Decimal>,
    pub longitude: Option<Decimal>,
    pub height: Option<Decimal>,
    pub satellite: Option<u16>,
    /// That it would not be noticed.
    pub probability: Option<Decimal>,
    /// By how many meters that satellite is off, and the standard deviation of that.
    pub bias: Option<Decimal>,
    pub deviation: Option<Decimal>,
}

/// ZDA: the date, the time and the zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub moment: Option<Moment>,
    /// How many minutes go onto the time of the place to get UTC. Most receivers do not know the place's, and say zero.
    pub to_utc: Option<i16>,
}

const COUNT: Shape = Shape::Count;
const LETTER: Shape = Shape::Letter;
const NUMBER: Shape = Shape::Number;

const VTG: &[Shape] = &[NUMBER, LETTER, NUMBER, LETTER, NUMBER, LETTER, NUMBER, LETTER, LETTER];
const GSA: &[Shape] = &[
    LETTER, COUNT, COUNT, COUNT, COUNT, COUNT, COUNT, COUNT, COUNT, COUNT, COUNT, COUNT, COUNT, COUNT, NUMBER, NUMBER,
    NUMBER,
];
const GSV: &[Shape] = &[COUNT, COUNT, COUNT];
const GST: &[Shape] = &[Shape::Time, NUMBER, NUMBER, NUMBER, NUMBER, NUMBER, NUMBER, NUMBER];
const GBS: &[Shape] = &[Shape::Time, NUMBER, NUMBER, NUMBER, COUNT, NUMBER, NUMBER, NUMBER];

/// The sum that goes after the `*`, of what is between it and the `$`.
pub fn checksum(body: &[u8]) -> u8 {
    body.iter().fold(0, |sum, byte| sum ^ byte)
}

impl Talker {
    /// None when the line is damaged.
    pub fn of(line: &[u8]) -> Option<Self> {
        let letters = sound(line)?.first_chunk::<5>()?;
        if letters.contains(&b',') {
            return None;
        }
        Some(match letters {
            [b'G', b'P', ..] => Self::Gps,
            [b'G', b'L', ..] => Self::Glonass,
            [b'G', b'A', ..] => Self::Galileo,
            // The standard has the first, and receivers from before it the second.
            [b'G', b'B', ..] | [b'B', b'D', ..] => Self::BeiDou,
            [b'G', b'Q', ..] => Self::Qzss,
            [b'G', b'I', ..] => Self::NavIc,
            [b'G', b'N', ..] => Self::Several,
            [first, second, ..] => Self::Other([*first, *second]),
        })
    }
}

impl Report {
    /// Reads a line, without the end of it. None when it is damaged, or is one of the others.
    pub fn read(line: &[u8]) -> Option<Self> {
        let body = sound(line)?;
        match body.get(2..5)? {
            b"VTG" => {
                // Some receivers leave out what they do not know, commas and all.
                let field = fields(body, VTG, 0)?;
                // A number only counts with the letter of its unit.
                let with =
                    |place, unit| if field(place + 1).first() == Some(&unit) { number(field(place)) } else { None };
                Some(Self::Course(Course {
                    from_north: with(0, b'T'),
                    from_magnetic_north: with(2, b'M'),
                    knots: with(4, b'N'),
                    kilometers_per_hour: with(6, b'K'),
                    mode: field(8).first().and_then(|letter| Mode::of(*letter)),
                }))
            }
            b"GSA" => {
                let field = fields(body, GSA, GSA.len())?;
                Some(Self::Fix(Fix {
                    kind: match count::<u8>(field(1)) {
                        Some(1) => Some(FixKind::Nowhere),
                        Some(2) => Some(FixKind::WithoutHeight),
                        Some(3) => Some(FixKind::WithHeight),
                        _ => None,
                    },
                    is_forced: field(0) == b"M",
                    satellites: core::array::from_fn(|place| count(field(2 + place))),
                    dilution: number(field(14)),
                    horizontal_dilution: number(field(15)),
                    vertical_dilution: number(field(16)),
                }))
            }
            b"GSV" => {
                let field = fields(body, GSV, GSV.len())?;
                // Since NMEA 4.1 the number of a signal comes last. It is alone, and no satellite.
                let whole_ones = body.split(|&byte| byte == b',').count().saturating_sub(1 + GSV.len()) / 4;
                let mut satellites = [None; 4];
                for (place, satellite) in satellites.iter_mut().enumerate().take(whole_ones) {
                    let part = |at| field(GSV.len() + 4 * place + at);
                    if !(0..4).all(|at| COUNT.fits(part(at))) {
                        return None;
                    }
                    *satellite = count(part(0)).map(|number| Satellite {
                        number,
                        elevation: signed(part(1)).and_then(|degrees| degrees.try_into().ok()),
                        azimuth: count(part(2)),
                        strength: count(part(3)),
                    });
                }
                let (lines, line) = (count(field(0))?, count(field(1))?);
                Some(Self::Sky(Sky { line, lines, in_view: count(field(2)), satellites }))
            }
            b"GST" => {
                let field = fields(body, GST, GST.len())?;
                Some(Self::Errors(Errors {
                    time: time(field(0)),
                    ranges: number(field(1)),
                    length: number(field(2)),
                    width: number(field(3)),
                    direction: number(field(4)),
                    latitude: number(field(5)),
                    longitude: number(field(6)),
                    height: number(field(7)),
                }))
            }
            b"GBS" => {
                let field = fields(body, GBS, GBS.len())?;
                Some(Self::Doubt(Doubt {
                    time: time(field(0)),
                    latitude: number(field(1)),
                    longitude: number(field(2)),
                    height: number(field(3)),
                    satellite: count(field(4)),
                    probability: number(field(5)),
                    bias: number(field(6)),
                    deviation: number(field(7)),
                }))
            }
            b"ZDA" => {
                let field = fields(body, ZDA, ZDA.len())?;
                let (hours, minutes) = (signed(field(4)), count::<u8>(field(5)));
                let to_utc = if hours.is_none() && minutes.is_none() {
                    None
                } else {
                    let (hours @ -13..=13, minutes @ 0..60) = (hours.unwrap_or(0), minutes.unwrap_or(0)) else {
                        return None;
                    };
                    let all = hours.unsigned_abs() as i16 * 60 + i16::from(minutes);
                    // The sign is written once, and `-00` has one too.
                    Some(if field(4).trim_ascii_start().starts_with(b"-") { -all } else { all })
                };
                Some(Self::Clock(Clock { moment: Moment::of([field(3), field(2), field(1)], field(0)), to_utc }))
            }
            _ => None,
        }
    }
}

impl Mode {
    fn of(letter: u8) -> Option<Self> {
        Some(match letter {
            b'A' => Self::Autonomous,
            b'D' => Self::Differential,
            b'P' => Self::Precise,
            b'R' => Self::RealTime,
            b'F' => Self::RealTimeFloat,
            b'E' => Self::Estimated,
            b'M' => Self::Manual,
            b'S' => Self::Simulated,
            b'N' => Self::NotValid,
            _ => return None,
        })
    }
}

/// None when it is empty or does not fit.
fn count<T: TryFrom<u32>>(field: &[u8]) -> Option<T> {
    let digits = unsigned(field);
    if digits.is_empty() { None } else { whole(digits)?.try_into().ok() }
}

fn signed(field: &[u8]) -> Option<i32> {
    let number: i32 = count(field)?;
    Some(if field.trim_ascii_start().starts_with(b"-") { -number } else { number })
}

fn number(field: &[u8]) -> Option<Decimal> {
    str::from_utf8(field.trim_ascii_start()).ok()?.parse().ok()
}
