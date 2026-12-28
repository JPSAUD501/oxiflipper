// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::Decimal;
use oxiflipper_stays::Stays;

use crate::checksum;

/// A place on Earth, in degrees. North and east are positive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Stays)]
pub struct Position {
    pub latitude: Decimal,
    pub longitude: Decimal,
}

/// The time of day in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Stays)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// What one line says. RMC, GGA and GLL say where the receiver is, each in its own order.
///
/// An RMC has the date too. It has to look right like every field, and it is not here: next to a time that came in another
/// line it would be a day off at midnight. [`Moment`](crate::Moment) reads both from the same line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sentence {
    /// None when the receiver does not know it. Some then repeat the last one, and say that it does not count.
    pub position: Option<Position>,
    pub time: Option<Time>,
    /// How many satellites it uses. Only a GGA says it.
    pub satellites: Option<u8>,
}

/// What a field looks like. All but a letter can be empty.
#[derive(Clone, Copy)]
pub(crate) enum Shape {
    Time,
    Date,
    Letter,
    /// One of N, E, S and W.
    Side,
    /// With or without a point and a sign.
    Number,
    /// A whole number.
    Count,
}

use Shape::{Count, Date, Letter, Number, Side, Time as Clock};

pub(crate) const RMC: &[Shape] = &[Clock, Letter, Number, Side, Number, Side, Number, Number, Date, Number, Side];
pub(crate) const ZDA: &[Shape] = &[Clock, Count, Count, Count, Count, Count];
const GGA: &[Shape] =
    &[Clock, Number, Side, Number, Side, Count, Count, Number, Number, Letter, Number, Letter, Number, Letter];
const GLL: &[Shape] = &[Number, Side, Number, Side, Clock, Letter];

impl Sentence {
    /// Reads a line, without the end of it. None when it is damaged, or says nothing about where the receiver is.
    ///
    /// A receiver may leave the checksum out. So the look of every field counts, also of those that nobody needs here.
    pub fn read(line: &[u8]) -> Option<Self> {
        let body = sound(line)?;
        let (head, _) = split(body);
        // The first two letters say which satellites: GP, GL, GA, GN and more.
        match head.get(2..5)? {
            b"RMC" => {
                let field = fields(body, RMC, RMC.len())?;
                Some(Self {
                    position: if field(1) == b"V" { None } else { position(field(2), field(3), field(4), field(5)) },
                    time: time(field(0)),
                    satellites: None,
                })
            }
            b"GGA" => {
                let field = fields(body, GGA, GGA.len())?;
                Some(Self {
                    position: match count(field(5)) {
                        Some(0) | None => None,
                        Some(_) => position(field(1), field(2), field(3), field(4)),
                    },
                    time: time(field(0)),
                    satellites: count(field(6)),
                })
            }
            b"GLL" => {
                let field = fields(body, GLL, GLL.len())?;
                Some(Self {
                    position: if field(5) == b"V" { None } else { position(field(0), field(1), field(2), field(3)) },
                    time: time(field(4)),
                    satellites: None,
                })
            }
            _ => None,
        }
    }
}

/// What is between the `$` and the `*`, if the checksum after it is right or missing.
pub(crate) fn sound(line: &[u8]) -> Option<&[u8]> {
    let line = &line[..line.iter().rposition(|&byte| byte != b'\r')? + 1];
    let line = line.strip_prefix(b"$")?;
    let end = line.iter().position(|&byte| byte == b'*').unwrap_or(line.len());
    let (body, rest) = line.split_at(end);
    if !body.iter().all(|byte| matches!(byte, b' '..=b'~')) {
        return None;
    }
    let is_right = match *rest {
        [] => true,
        [_, high, low] => {
            let digit = |byte| char::from(byte).to_digit(16);
            digit(high)? << 4 | digit(low)? == u32::from(checksum(body))
        }
        _ => false,
    };
    is_right.then_some(body)
}

/// The first field, and the others if there are any.
fn split(body: &[u8]) -> (&[u8], Option<&[u8]>) {
    match body.iter().position(|&byte| byte == b',') {
        Some(comma) => (&body[..comma], Some(&body[comma + 1..])),
        None => (body, None),
    }
}

/// The fields after the name, if so many are there and all of them look right.
pub(crate) fn fields<'a>(body: &'a [u8], shapes: &[Shape], least: usize) -> Option<impl Fn(usize) -> &'a [u8]> {
    let (_, mut rest) = split(body);
    for (place, shape) in shapes.iter().enumerate() {
        let Some(here) = rest else {
            if place < least {
                return None;
            }
            break;
        };
        let (field, others) = split(here);
        if !shape.fits(field) {
            return None;
        }
        rest = others;
    }
    Some(move |place| body.split(|&byte| byte == b',').nth(1 + place).unwrap_or_default())
}

impl Shape {
    pub(crate) fn fits(self, field: &[u8]) -> bool {
        match self {
            Self::Letter => true,
            _ if field.is_empty() => true,
            Self::Side => matches!(field[0], b'N' | b'E' | b'S' | b'W'),
            Self::Time | Self::Date => field.get(..6).is_some_and(are_digits),
            Self::Count => are_digits(unsigned(field)) && !unsigned(field).is_empty(),
            Self::Number => {
                let number = unsigned(field);
                let (whole, part) = halves(number);
                let is_blank = field.iter().all(|&byte| byte == b' ');
                is_blank || (are_digits(whole) && are_digits(part) && whole.len() + part.len() > 0)
            }
        }
    }
}

pub(crate) fn are_digits(field: &[u8]) -> bool {
    field.iter().all(u8::is_ascii_digit)
}

/// Without the spaces that some receivers put before a number, and without its sign.
pub(crate) fn unsigned(field: &[u8]) -> &[u8] {
    match field.trim_ascii_start() {
        [b'+' | b'-', number @ ..] => number,
        number => number,
    }
}

/// What is before the point and after it.
fn halves(number: &[u8]) -> (&[u8], &[u8]) {
    match number.iter().position(|&byte| byte == b'.') {
        Some(point) => (&number[..point], &number[point + 1..]),
        None => (number, &[]),
    }
}

/// None when it does not fit. An empty one is zero.
pub(crate) fn whole(digits: &[u8]) -> Option<u32> {
    digits.iter().try_fold(0u32, |number, digit| number.checked_mul(10)?.checked_add(u32::from(digit - b'0')))
}

fn count(field: &[u8]) -> Option<u8> {
    whole(unsigned(field)).and_then(|number| number.try_into().ok())
}

pub(crate) fn time(field: &[u8]) -> Option<Time> {
    let two = |place| whole(field.get(place..place + 2)?)?.try_into().ok();
    let time = Time { hour: two(0)?, minute: two(2)?, second: two(4)? };
    // A second can be the 60th, a few times in a lifetime.
    (time.hour < 24 && time.minute < 60 && time.second <= 60).then_some(time)
}

fn position(latitude: &[u8], north: &[u8], longitude: &[u8], east: &[u8]) -> Option<Position> {
    let latitude = degrees(latitude, 90)?;
    let longitude = degrees(longitude, 180)?;
    Some(Position {
        latitude: Decimal(match north {
            b"N" => latitude,
            b"S" => -latitude,
            _ => return None,
        }),
        longitude: Decimal(match east {
            b"E" => longitude,
            b"W" => -longitude,
            _ => return None,
        }),
    })
}

/// Reads `4807.038`, which is 48 degrees and 7.038 minutes, in millionths of a degree.
fn degrees(field: &[u8], most: u32) -> Option<i64> {
    let (before, after) = halves(field.trim_ascii_start());
    if before.is_empty() || !are_digits(before) {
        return None;
    }
    let number = whole(before)?;
    let (degrees, minutes) = (number / 100, number % 100);
    let digits = after.iter().map(|digit| i64::from(digit - b'0')).chain(core::iter::repeat(0));
    let minutes_in_ten_millionths = digits.take(7).fold(i64::from(minutes), |number, digit| number * 10 + digit);
    let millionths = i64::from(degrees) * 1_000_000 + (minutes_in_ten_millionths + 300) / 600;
    (minutes < 60 && millionths <= i64::from(most) * 1_000_000).then_some(millionths)
}
