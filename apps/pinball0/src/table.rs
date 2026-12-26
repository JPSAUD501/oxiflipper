// SPDX-License-Identifier: GPL-3.0-only

//! A table: what is on it, and how to read it from its file. Places and sizes are in tenths of a dot, from the top left,
//! and a speed is the way of one step.

#[cfg(test)]
mod tests;

use core::f32::consts::{PI, TAU};
use core::mem;
use core::ops::{Deref, DerefMut};

use oxiflipper_kit::Trouble;

use crate::json::{Json, LONGEST, Source, Stop};
use crate::point::Point;

pub const WIDTH: f32 = 640.0;
pub const HEIGHT: f32 = 1280.0;
const NOWHERE: Point = Point::new(0.0, 0.0);

/// The shortest that a file can say of a thing is `{"position":[0,0]}`. A portal is two, and says more than twice as
/// much. So whatever fits in a file fits here.
pub const MOST_THINGS: usize = LONGEST / r#"{"position":[0,0]}"#.len();
/// Each one meets each other one in each step, so there is an end to them.
pub const MOST_BALLS: usize = 16;

/// A list with room for this many.
pub struct Few<T, const ROOM: usize> {
    all: [T; ROOM],
    count: usize,
}

impl<T: Copy, const ROOM: usize> Few<T, ROOM> {
    const fn new(filler: T) -> Self {
        Self { all: [filler; ROOM], count: 0 }
    }

    /// Says whether there was room.
    fn push(&mut self, one: T) -> bool {
        let Some(place) = self.all.get_mut(self.count) else { return false };
        *place = one;
        self.count += 1;
        true
    }
}

impl<T, const ROOM: usize> Deref for Few<T, ROOM> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.all[..self.count]
    }
}

impl<T, const ROOM: usize> DerefMut for Few<T, ROOM> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.all[..self.count]
    }
}

pub struct Table {
    pub lives: Lives,
    pub score: Score,
    pub has_tilt: bool,
    pub plunger: Option<Point>,
    pub balls: Few<Ball, MOST_BALLS>,
    /// One kind after the other, in the order in which a ball meets them.
    pub things: Few<Thing, MOST_THINGS>,
    /// The line of the first thing that made no sense, and was left out.
    pub left_out: Option<u16>,
}

/// How many there are, and where the table shows them.
#[derive(Clone, Copy)]
pub struct Lives {
    pub count: i16,
    pub is_shown: bool,
    pub position: Point,
    /// One under the other.
    pub goes_down: bool,
}

impl Lives {
    const FIRST: Self = Self { count: 3, is_shown: false, position: NOWHERE, goes_down: false };
}

#[derive(Clone, Copy)]
pub struct Score {
    pub is_shown: bool,
    /// The top right of its digits, and this in whole dots.
    pub position: Point,
}

impl Score {
    const FIRST: Self = Self { is_shown: false, position: Point::new(63.0, 1.0) };
}

#[derive(Clone, Copy)]
pub struct Ball {
    /// Where it waits, and how it goes from there.
    pub start: Point,
    pub speed: Point,
    pub radius: f32,
    /// Now, and one step ago. What is between them is its speed.
    pub at: Point,
    pub before: Point,
    pub is_lost: bool,
    /// The flipper on which it is, by its place in the list.
    pub on: Option<u16>,
}

#[derive(Clone, Copy, Default)]
pub struct Signal {
    /// The number that it sends when it is hit, and the one that it waits for.
    pub sends: Option<i16>,
    pub waits_for: Option<i16>,
    /// It sends at once, and not only when all others with the number were hit.
    pub is_enough: bool,
    pub was_hit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Presence {
    pub is_solid: bool,
    pub is_seen: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub enum Thing {
    Bumper {
        position: Point,
        radius: f32,
        starts: Presence,
        now: Presence,
        /// How many turns it still shows that it was hit.
        glow: u8,
        signal: Signal,
    },
    Arc {
        position: Point,
        radius: f32,
        /// In radians, against the clock from the right. It goes on this far from there.
        start: f32,
        sweep: f32,
        is_inside: bool,
    },
    Rail {
        start: Point,
        end: Point,
        bounce: f32,
        has_two_sides: bool,
    },
    /// One line of a portal. The other one is right beside it in the list.
    Gate {
        start: Point,
        end: Point,
        is_first: bool,
        /// How many turns it still shows that a ball went in, and how far along it.
        glow: u8,
        entry: f32,
    },
    Rollover {
        position: Point,
        symbol: char,
        is_lit: bool,
        signal: Signal,
    },
    Turbo {
        position: Point,
        radius: f32,
        /// One long.
        way: Point,
        boost: f32,
    },
    Flipper {
        pivot: Point,
        size: f32,
        side: Side,
        /// From 0, where it rests, to 1.
        raised: f32,
    },
}

/// Why nobody can play it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    Card(Trouble),
    TooLong,
    /// The line that is not JSON.
    Mistake(u16),
    /// The line with a number that is too large.
    TooLarge(u16),
    NoBall,
    /// The line of the first ball that is too many.
    TooManyBalls(u16),
    /// The signal with this number is sent, and nobody waits for it.
    NobodyWaits(i16),
    NobodySends(i16),
}

impl From<Stop> for Wrong {
    fn from(stop: Stop) -> Self {
        match stop {
            Stop::Card(trouble) => Self::Card(trouble),
            Stop::TooLong => Self::TooLong,
            Stop::Mistake(line) => Self::Mistake(line),
            Stop::TooLarge(line) => Self::TooLarge(line),
        }
    }
}

impl Ball {
    fn new(start: Point, speed: Point, radius: f32) -> Self {
        Self { start, speed, radius, at: start, before: start - speed, is_lost: false, on: None }
    }

    /// Back to where it waits.
    pub fn put_back(&mut self) {
        *self = Self::new(self.start, self.speed, self.radius);
    }
}

impl Signal {
    fn new(fields: &Fields) -> Self {
        let Fields { sends, waits_for, is_enough, .. } = *fields;
        Self { sends, waits_for, is_enough: is_enough.unwrap_or(false), was_hit: false }
    }
}

impl Presence {
    pub const THERE: Self = Self { is_solid: true, is_seen: true };
    pub const AWAY: Self = Self { is_solid: false, is_seen: false };
}

impl Thing {
    const fn order(&self) -> u8 {
        match self {
            Self::Bumper { .. } => 0,
            Self::Arc { .. } => 1,
            Self::Rail { .. } => 2,
            Self::Gate { .. } => 3,
            Self::Rollover { .. } => 4,
            Self::Turbo { .. } => 5,
            Self::Flipper { .. } => 6,
        }
    }

    pub const fn signal(&self) -> Option<&Signal> {
        match self {
            Self::Bumper { signal, .. } | Self::Rollover { signal, .. } => Some(signal),
            _ => None,
        }
    }

    pub const fn signal_mut(&mut self) -> Option<&mut Signal> {
        match self {
            Self::Bumper { signal, .. } | Self::Rollover { signal, .. } => Some(signal),
            _ => None,
        }
    }
}

/// All that a file can say of anything, by the names that it has there.
#[derive(Default)]
struct Fields {
    position: Option<Point>,
    velocity: Option<Point>,
    start: Option<Point>,
    end: Option<Point>,
    a_start: Option<Point>,
    a_end: Option<Point>,
    b_start: Option<Point>,
    b_end: Option<Point>,
    radius: Option<f32>,
    size: Option<f32>,
    bounce: Option<f32>,
    boost: Option<f32>,
    angle: Option<f32>,
    start_angle: Option<f32>,
    end_angle: Option<f32>,
    value: Option<i16>,
    is_shown: Option<bool>,
    goes_down: Option<bool>,
    is_solid: Option<bool>,
    is_hidden: Option<bool>,
    has_two_sides: Option<bool>,
    is_inside: Option<bool>,
    side: Option<Side>,
    symbol: Option<char>,
    sends: Option<i16>,
    waits_for: Option<i16>,
    is_enough: Option<bool>,
}

impl Fields {
    // What each kind of thing has. Another key on it means nothing, also when it does on another kind.
    const LIVES: &[&str] = &["display", "position", "value", "align"];
    const SCORE: &[&str] = &["display", "position"];
    const PLUNGER: &[&str] = &["position"];
    const BALL: &[&str] = &["position", "velocity", "radius"];
    const FLIPPER: &[&str] = &["position", "side", "size"];
    const BUMPER: &[&str] = &["position", "radius", "physical", "hidden", "signal"];
    const ARC: &[&str] = &["position", "radius", "start_angle", "end_angle", "surface"];
    const RAIL: &[&str] = &["start", "end", "bounce", "double_sided"];
    const PORTAL: &[&str] = &["a_start", "a_end", "b_start", "b_end"];
    const ROLLOVER: &[&str] = &["position", "symbol", "signal"];
    const TURBO: &[&str] = &["position", "radius", "angle", "boost"];

    /// None is that it is no group.
    fn read(json: &mut Json<'_>, keys: &[&str]) -> Result<Option<Self>, Stop> {
        let mut all = Self::default();
        let is_group = json.group(|json, key| match key {
            _ if !keys.contains(&key) => json.skip(),
            "position" => json.place(&mut all.position),
            "velocity" => json.place(&mut all.velocity),
            "start" => json.place(&mut all.start),
            "end" => json.place(&mut all.end),
            "a_start" => json.place(&mut all.a_start),
            "a_end" => json.place(&mut all.a_end),
            "b_start" => json.place(&mut all.b_start),
            "b_end" => json.place(&mut all.b_end),
            "radius" => size(json, &mut all.radius),
            "size" => size(json, &mut all.size),
            "bounce" => size(json, &mut all.bounce),
            "boost" => json.number(&mut all.boost),
            "angle" => json.number(&mut all.angle),
            "start_angle" => json.number(&mut all.start_angle),
            "end_angle" => json.number(&mut all.end_angle),
            "value" => json.whole(&mut all.value),
            "display" => json.truth(&mut all.is_shown),
            "physical" => json.truth(&mut all.is_solid),
            "hidden" => json.truth(&mut all.is_hidden),
            "double_sided" => json.truth(&mut all.has_two_sides),
            "align" => json.text(&mut all.goes_down, |text| one_of(text, "VERTICAL", "HORIZONTAL")),
            "surface" => json.text(&mut all.is_inside, |text| one_of(text, "INSIDE", "OUTSIDE")),
            "side" => json.text(&mut all.side, |text| match text {
                "LEFT" => Some(Side::Left),
                "RIGHT" => Some(Side::Right),
                _ => None,
            }),
            "symbol" => json.text(&mut all.symbol, |text| text.chars().next()),
            "signal" => {
                let is_group = json.group(|json, key| match key {
                    "tx" => json.whole(&mut all.sends),
                    "rx" => json.whole(&mut all.waits_for),
                    "any" => json.truth(&mut all.is_enough),
                    _ => json.skip(),
                });
                is_group.map(|_| ())
            }
            _ => json.skip(),
        })?;
        Ok(is_group.then_some(all))
    }

    fn ball(&self) -> Option<Ball> {
        Some(Ball::new(self.position?, self.velocity.unwrap_or_default(), self.radius.unwrap_or(20.0)))
    }

    fn flipper(&self) -> Option<Thing> {
        let size = whole(self.size.unwrap_or(120.0));
        Some(Thing::Flipper { pivot: self.position?, size, side: self.side?, raised: 0.0 })
    }

    fn bumper(&self) -> Option<Thing> {
        let is_seen = !self.is_hidden.unwrap_or(false);
        let starts = Presence { is_solid: self.is_solid.unwrap_or(true), is_seen };
        let radius = whole(self.radius.unwrap_or(40.0));
        Some(Thing::Bumper {
            position: self.position?,
            radius,
            starts,
            now: starts,
            glow: 0,
            signal: Signal::new(self),
        })
    }

    fn arc(&self) -> Option<Thing> {
        let angle = |degrees: Option<f32>| degrees.unwrap_or(0.0) * PI / 180.0;
        let (start, end) = (angle(self.start_angle), angle(self.end_angle));
        let sweep = if start > end { end + TAU - start } else { end - start };
        let radius = whole(self.radius.unwrap_or(40.0));
        Some(Thing::Arc {
            position: self.position?,
            radius,
            start,
            sweep: sweep.clamp(0.0, TAU),
            is_inside: self.is_inside.unwrap_or(false),
        })
    }

    fn rail(&self) -> Option<Thing> {
        Some(Thing::Rail {
            start: self.start?,
            end: self.end?,
            bounce: self.bounce.unwrap_or(0.9),
            has_two_sides: self.has_two_sides.unwrap_or(false),
        })
    }

    fn portal(&self) -> Option<[Thing; 2]> {
        let gate = |start, end, is_first| Thing::Gate { start, end, is_first, glow: 0, entry: 0.0 };
        Some([gate(self.a_start?, self.a_end?, true), gate(self.b_start?, self.b_end?, false)])
    }

    fn rollover(&self) -> Option<Thing> {
        let symbol = self.symbol.unwrap_or('*');
        Some(Thing::Rollover { position: self.position?, symbol, is_lit: false, signal: Signal::new(self) })
    }

    fn turbo(&self) -> Option<Thing> {
        Some(Thing::Turbo {
            position: self.position?,
            radius: self.radius.unwrap_or(20.0),
            way: Point::at_angle(self.angle.unwrap_or(0.0) * PI / 180.0),
            boost: self.boost.unwrap_or(5.0),
        })
    }
}

/// A number that is less than nothing makes no sense here.
fn size(json: &mut Json<'_>, into: &mut Option<f32>) -> Result<(), Stop> {
    let line = json.next_line()?;
    json.number(into)?;
    if into.is_some_and(|size| size < 0.0) {
        *into = None;
        json.slip(line);
    }
    Ok(())
}

fn one_of(text: &str, yes: &str, no: &str) -> Option<bool> {
    if text == yes { Some(true) } else { (text == no).then_some(false) }
}

/// Momentum's app cuts these sizes to whole numbers, so tables are made for that.
const fn whole(size: f32) -> f32 {
    size as i32 as f32
}

const KEYS: [&str; 12] = [
    "lives",
    "tilt_detect",
    "score",
    "balls",
    "plunger",
    "flippers",
    "bumpers",
    "arcs",
    "rails",
    "portals",
    "rollovers",
    "turbos",
];

impl Table {
    /// One with nothing on it, which nobody can play.
    pub const fn new() -> Self {
        const BALL: Ball =
            Ball { start: NOWHERE, speed: NOWHERE, radius: 0.0, at: NOWHERE, before: NOWHERE, is_lost: true, on: None };
        const THING: Thing = Thing::Rail { start: NOWHERE, end: NOWHERE, bounce: 0.0, has_two_sides: false };
        Self {
            lives: Lives::FIRST,
            score: Score::FIRST,
            has_tilt: true,
            plunger: None,
            balls: Few::new(BALL),
            things: Few::new(THING),
            left_out: None,
        }
    }

    /// Puts what the file says in the place of what was here. After an error there is no ball on it.
    pub fn read(&mut self, source: Source<'_>) -> Result<(), Wrong> {
        (self.lives, self.score, self.has_tilt, self.plunger) = (Lives::FIRST, Score::FIRST, true, None);
        (self.balls.count, self.things.count, self.left_out) = (0, 0, None);
        let result = self.fill(source);
        if result.is_err() {
            self.balls.count = 0;
        }
        result
    }

    fn fill(&mut self, source: Source<'_>) -> Result<(), Wrong> {
        let mut json = Json::new(source);
        let mut too_many = None;
        let mut seen = [false; KEYS.len()];
        json.group(|json, key| {
            // A key that is there twice counts the first time.
            let is_new =
                KEYS.iter().position(|known| *known == key).is_some_and(|at| !mem::replace(&mut seen[at], true));
            match key {
                _ if !is_new => json.skip(),
                "lives" => self.read_lives(json),
                "score" => self.read_score(json),
                "tilt_detect" => {
                    let mut has_tilt = None;
                    json.truth(&mut has_tilt)?;
                    self.has_tilt = has_tilt.unwrap_or(true);
                    Ok(())
                }
                "plunger" => {
                    let line = json.next_line()?;
                    if let Some(fields) = Fields::read(json, Fields::PLUNGER)? {
                        self.plunger = fields.position;
                        if self.plunger.is_none() {
                            json.slip(line);
                        }
                    }
                    Ok(())
                }
                "balls" => read_each(json, Fields::BALL, |fields, line| {
                    let ball = fields.ball()?;
                    if !self.balls.push(ball) {
                        too_many = too_many.or(Some(line));
                    }
                    Some(true)
                }),
                "flippers" => self.read_things(json, Fields::FLIPPER, Fields::flipper),
                "bumpers" => self.read_things(json, Fields::BUMPER, Fields::bumper),
                "arcs" => self.read_things(json, Fields::ARC, Fields::arc),
                "rails" => self.read_things(json, Fields::RAIL, Fields::rail),
                "portals" => read_each(json, Fields::PORTAL, |fields, _| {
                    let portal = fields.portal()?;
                    Some(portal.into_iter().all(|gate| self.add(gate)))
                }),
                "rollovers" => self.read_things(json, Fields::ROLLOVER, Fields::rollover),
                "turbos" => self.read_things(json, Fields::TURBO, Fields::turbo),
                _ => json.skip(),
            }
        })?;
        json.finish()?;
        self.left_out = json.first_slip();
        if let Some(line) = too_many {
            return Err(Wrong::TooManyBalls(line));
        }
        if self.balls.is_empty() {
            return Err(Wrong::NoBall);
        }
        self.check_signals()
    }

    fn read_lives(&mut self, json: &mut Json<'_>) -> Result<(), Stop> {
        let line = json.next_line()?;
        let Some(fields) = Fields::read(json, Fields::LIVES)? else { return Ok(()) };
        if fields.value.is_some_and(|value| value < 1) {
            json.slip(line);
        }
        let Lives { count, position, .. } = self.lives;
        self.lives = Lives {
            count: fields.value.filter(|value| *value > 0).unwrap_or(count),
            is_shown: fields.is_shown.unwrap_or(false),
            position: fields.position.unwrap_or(position),
            goes_down: fields.goes_down.unwrap_or(false),
        };
        Ok(())
    }

    fn read_score(&mut self, json: &mut Json<'_>) -> Result<(), Stop> {
        if let Some(fields) = Fields::read(json, Fields::SCORE)? {
            let position = fields.position.unwrap_or(self.score.position);
            self.score = Score { is_shown: fields.is_shown.unwrap_or(false), position };
        }
        Ok(())
    }

    fn read_things(
        &mut self,
        json: &mut Json<'_>,
        keys: &[&str],
        make: fn(&Fields) -> Option<Thing>,
    ) -> Result<(), Stop> {
        read_each(json, keys, |fields, _| make(&fields).map(|thing| self.add(thing)))
    }

    /// After all others of its kind. Says whether there was room.
    fn add(&mut self, thing: Thing) -> bool {
        let place = self.things.partition_point(|other| other.order() <= thing.order());
        let has_room = self.things.push(thing);
        if has_room {
            self.things[place..].rotate_right(1);
        }
        has_room
    }

    /// Who sends to nobody, or waits for nobody, is a mistake of who wrote it.
    fn check_signals(&self) -> Result<(), Wrong> {
        let all = || self.things.iter().filter_map(Thing::signal);
        for signal in all() {
            if let Some(number) = signal.sends
                && !all().any(|other| other.waits_for == Some(number))
            {
                return Err(Wrong::NobodyWaits(number));
            }
            if let Some(number) = signal.waits_for
                && !all().any(|other| other.sends == Some(number))
            {
                return Err(Wrong::NobodySends(number));
            }
        }
        Ok(())
    }
}

/// `take` gets each group of a list, and its line. It gives nothing when something is missing in it, and otherwise
/// whether there was room.
fn read_each(
    json: &mut Json<'_>,
    keys: &[&str],
    mut take: impl FnMut(Fields, u16) -> Option<bool>,
) -> Result<(), Stop> {
    let is_list = json.list(|json| {
        let line = json.next_line()?;
        let Some(fields) = Fields::read(json, keys)? else { return Ok(()) };
        match take(fields, line) {
            Some(true) => {}
            Some(false) => return Err(Stop::TooLong),
            None => json.slip(line),
        }
        Ok(())
    });
    is_list.map(|_| ())
}
