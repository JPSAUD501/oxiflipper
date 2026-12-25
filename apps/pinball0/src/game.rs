// SPDX-License-Identifier: GPL-3.0-only

//! The rules, and how the balls move. The numbers are those of Momentum's app, so that a table plays here as it does
//! there: they were measured from recorded runs of it, and `game/tests.rs` compares the two.

#[cfg(test)]
mod tests;

use core::f32::consts::PI;
use core::mem;

use crate::point::Point;
use crate::table::{Ball, Presence, Side, Table, Thing};

/// Milliseconds between two pictures.
pub const TURN: u32 = 34;
/// The balls go this often in between.
const STEPS: u32 = 5;
/// Seconds of a step.
const STEP: f32 = 0.0068;

/// What a step adds to the speed of a ball, downwards.
const PULL: f32 = 3.0 * STEP;
/// While the table is pushed it pulls up instead, and a little more.
const LIFT: f32 = -1.04 * PULL;
/// How much of its speed a ball keeps.
const KEPT: f32 = 0.9999;

const BUMP: f32 = 3.0;
const INSIDE_BOUNCE: f32 = 0.8;
/// What two balls give each other is a little more than they had.
const KNOCK: f32 = 1.01;
/// How near the middle of a ball has to be.
const ROLLOVER_REACH: f32 = 30.0;
/// This much around a turbo is still over it.
const TURBO_EDGE: f32 = 10.0;

/// A flipper is this thick on each side of its line.
const FLIPPER_EDGE: f32 = 20.0;
/// Where it rests, in radians under the horizontal. It goes up by one.
const FLIPPER_REST: f32 = 0.4;
/// Radians in a step.
const FLIPPER_PACE: f32 = 4.0 * STEP;
/// The most that a ball gets from a flipper that comes towards it, and from one that does not.
const FLIPPER_THROW: f32 = 6.8;
const FLIPPER_BOUNCE: f32 = 1.7;

/// Where a ball goes that is right in the middle of something.
const UP: Point = Point::new(0.0, -1.0);

/// Slower than this against a rail it only lies or rolls on it, and that makes no sound.
const HEARD: f32 = 0.25;

/// A ball is lost when its middle is this far down.
const LOST: f32 = 1380.0;
/// Or when it is this far away, where it would take too long to come back.
const FAR: f32 = 10_000.0;

/// Turns between two pushes, and before the first one of a game: one second.
const PUSH_REST: u8 = 30;
/// Turns in which a push lifts. Without an end a ball could be held up for good.
const PUSH_LENGTH: u8 = 15;
/// The push that tilts the table.
const TILT: u8 = 3;

/// Turns in which it shows that something was hit.
pub const BUMPER_GLOW: u8 = 10;
pub const GATE_GLOW: u8 = 7;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// The balls are at their places until OK.
    Waiting,
    Rolling,
    /// It was pushed too often: nothing counts until the balls are lost.
    Tilted,
    Over,
}

/// What happened, from what matters least to what matters most.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Event {
    Flipper,
    Rail,
    Rollover,
    Bumper,
    Portal,
    Released,
    Pushed,
    BallLost,
    Tilted,
    Over,
}

pub struct Game {
    pub table: Table,
    pub phase: Phase,
    pub score: u32,
    /// With the one that is played.
    pub lives: i16,
    /// Since the ball was put there, and the most that a table takes is one less than [`TILT`].
    pub pushes: u8,
    /// Turns since the last push, or since the game began, as far as that matters.
    rest: u8,
    /// How many turns the push still lifts, while the key is down.
    lift: u8,
    /// The keys of the flippers, Left and Right.
    held: [bool; 2],
}

/// How a ball is against a line.
struct Contact {
    /// Where it touches, and how far along the line that is, from 0 to 1.
    place: Point,
    along: f32,
    /// From there to the ball, one long.
    way: Point,
}

impl Contact {
    /// The front of a line is on the left of who goes from its start to its end.
    fn front(start: Point, end: Point) -> Point {
        (end - start).way().unwrap_or(UP).to_left()
    }

    /// None when the ball is behind it, or further away than its own size. One that went through since the last step
    /// still touches it.
    fn of(ball: &Ball, start: Point, end: Point, front: Point) -> Option<Self> {
        let (from, to) = ((ball.before - start).dot(front), (ball.at - start).dot(front));
        let went_through = from >= 0.0 && to < 0.0;
        let line = end - start;
        let along = |place: Point| match line.dot(line) {
            0.0 => 0.0,
            square => (place - start).dot(line) / square,
        };
        if went_through {
            let place = ball.before + (ball.at - ball.before) * (from / (from - to));
            let along = along(place);
            return (0.0..=1.0).contains(&along).then_some(Self { place, along, way: front });
        }
        let place = ball.at.closest(start, end);
        let gap = ball.at - place;
        let touches = to >= 0.0 && gap.dot(gap) < ball.radius * ball.radius;
        touches.then(|| Self { place, along: along(ball.at), way: gap.way().unwrap_or(front) })
    }
}

impl Ball {
    fn speed_now(&self) -> Point {
        self.at - self.before
    }

    /// Puts it there, and it goes on like this.
    fn send(&mut self, at: Point, speed: Point) {
        (self.at, self.before) = (at, at - speed);
    }

    fn go(&mut self, pull: f32) {
        let drift = Point::new(STEP * STEP, STEP * STEP);
        let next = self.at + self.speed_now() * KEPT + Point::new(0.0, pull) + drift;
        (self.before, self.at) = (self.at, next);
    }

    /// Whether it may touch what is between these two and this much around them, now or on its way here. Most things are
    /// far from it, and this is the quick answer for them.
    fn is_near(&self, one: Point, other: Point, around: f32) -> bool {
        let reach = self.radius + around;
        let meets = |now: f32, before: f32, one: f32, other: f32| {
            now.min(before) - reach <= one.max(other) && now.max(before) + reach >= one.min(other)
        };
        meets(self.at.x, self.before.x, one.x, other.x) && meets(self.at.y, self.before.y, one.y, other.y)
    }

    fn is_gone(&self) -> bool {
        // Also when it is nowhere any more, because a number broke.
        let is_near = self.at.x.abs() < FAR && self.at.y > -FAR && self.at.y <= LOST;
        !is_near
    }

    /// Puts it this far from there, and it leaves at this speed. What it had aside of that stays.
    fn throw_from(&mut self, center: Point, distance: f32, out: f32) {
        let way = (self.at - center).way().unwrap_or(UP);
        let speed = self.speed_now();
        self.send(center + way * distance, speed + way * (out - speed.dot(way)));
    }
}

impl Side {
    pub const fn index(self) -> usize {
        match self {
            Self::Left => 0,
            Self::Right => 1,
        }
    }
}

/// Where a flipper ends.
pub fn flipper_end(pivot: Point, size: f32, side: Side, raised: f32) -> Point {
    let angle = raised - FLIPPER_REST;
    let way = Point::at_angle(match side {
        Side::Left => angle,
        Side::Right => PI - angle,
    });
    pivot + way * size
}

/// The part of a circle that an arc has.
pub struct Arch {
    /// The ways to its two ends, against the clock.
    from: Point,
    to: Point,
    is_wide: bool,
    is_there: bool,
}

impl Arch {
    pub fn new(start: f32, sweep: f32) -> Self {
        let (from, to) = (Point::at_angle(start), Point::at_angle(start + sweep));
        Self { from, to, is_wide: sweep > PI, is_there: sweep > 0.0 }
    }

    /// Whether it goes through this way from its middle.
    pub fn has(&self, way: Point) -> bool {
        // By less than a half turn.
        let is_past = |from: Point, to: Point| from.y * to.x - from.x * to.y >= 0.0;
        let (after, before) = (is_past(self.from, way), is_past(way, self.to));
        self.is_there && if self.is_wide { after || before } else { after && before }
    }
}

impl Game {
    /// One with no table, which is over.
    pub const fn new() -> Self {
        let table = Table::new();
        Self { table, phase: Phase::Over, score: 0, lives: 0, pushes: 0, rest: 0, lift: 0, held: [false; 2] }
    }

    /// From the start, on the table that is there.
    pub fn start(&mut self) {
        (self.score, self.lives, self.held) = (0, self.table.lives.count, [false; 2]);
        for thing in self.table.things.iter_mut() {
            match thing {
                Thing::Flipper { raised, .. } => *raised = 0.0,
                Thing::Gate { glow, .. } | Thing::Bumper { glow, .. } => *glow = 0,
                _ => {}
            }
        }
        self.reset_signals();
        self.rest = 0;
        self.serve();
    }

    /// All balls back to their places.
    fn serve(&mut self) {
        self.table.balls.iter_mut().for_each(Ball::put_back);
        (self.phase, self.pushes, self.lift) = (Phase::Waiting, 0, 0);
    }

    /// As the table gives them.
    fn reset_signals(&mut self) {
        for thing in self.table.things.iter_mut() {
            match thing {
                Thing::Bumper { starts, now, .. } => *now = *starts,
                Thing::Rollover { is_lit, .. } => *is_lit = false,
                _ => {}
            }
            if let Some(signal) = thing.signal_mut() {
                signal.was_hit = false;
            }
        }
    }

    pub fn release(&mut self) -> Option<Event> {
        (self.phase == Phase::Waiting).then(|| {
            self.phase = Phase::Rolling;
            Event::Released
        })
    }

    /// Holds the flippers of a side up, or lets them fall.
    pub fn hold(&mut self, side: Side, is_down: bool) -> Option<Event> {
        let is_way_up =
            |thing: &Thing| matches!(thing, Thing::Flipper { side: its, raised, .. } if *its == side && *raised < 1.0);
        let is_free = matches!(self.phase, Phase::Waiting | Phase::Rolling);
        // Who held it as the table tilted can still let go.
        self.held[side.index()] = is_down && (is_free || self.held[side.index()]);
        (is_down && is_free && self.table.things.iter().any(is_way_up)).then_some(Event::Flipper)
    }

    /// One more push tilts the table.
    pub const fn warns(&self) -> bool {
        self.table.has_tilt && self.pushes + 1 == TILT
    }

    /// Whether anything is lost with it.
    pub fn is_under_way(&self) -> bool {
        match self.phase {
            Phase::Over => false,
            Phase::Waiting => self.score > 0 || self.lives < self.table.lives.count,
            Phase::Rolling | Phase::Tilted => true,
        }
    }

    /// Nothing on the table moves until the next key.
    pub fn is_still(&self) -> bool {
        self.phase == Phase::Waiting
            && self.table.things.iter().all(|thing| match thing {
                Thing::Bumper { glow, .. } | Thing::Gate { glow, .. } => *glow == 0,
                Thing::Flipper { side, raised, .. } => *raised == f32::from(u8::from(self.held[side.index()])),
                _ => true,
            })
    }

    /// No key is down any more, as far as the game knows.
    pub fn let_go(&mut self) {
        (self.held, self.lift) = ([false; 2], 0);
    }

    /// So many turns went by in which nothing moved.
    pub fn stood_still(&mut self, turns: u32) {
        self.rest = self.rest.saturating_add(turns.min(PUSH_REST.into()) as u8);
    }

    pub fn push(&mut self) -> Option<Event> {
        if self.phase != Phase::Rolling || self.rest < PUSH_REST {
            return None;
        }
        (self.rest, self.pushes) = (0, self.pushes + 1);
        if self.table.has_tilt && self.pushes == TILT {
            self.phase = Phase::Tilted;
            self.reset_signals();
            return Some(Event::Tilted);
        }
        // With no tilt there is no end to them.
        self.pushes = self.pushes.min(TILT);
        self.lift = PUSH_LENGTH;
        Some(Event::Pushed)
    }

    pub fn end_push(&mut self) {
        self.lift = 0;
    }

    /// Moves the first ball by hand, before it is free, to try a table.
    pub fn carry(&mut self, by: Point) {
        if let (Phase::Waiting, Some(ball)) = (self.phase, self.table.balls.first_mut()) {
            let at = ball.at + by;
            ball.send(at, ball.speed);
        }
    }

    /// Goes on by [`TURN`], and gives what matters most of what happened.
    pub fn turn(&mut self) -> Option<Event> {
        if self.phase == Phase::Over {
            return None;
        }
        for thing in self.table.things.iter_mut() {
            if let Thing::Bumper { glow, .. } | Thing::Gate { glow, .. } = thing {
                *glow = glow.saturating_sub(1);
            }
        }
        self.rest = self.rest.saturating_add(1);
        let pull = if self.lift > 0 { LIFT } else { PULL };
        self.lift = self.lift.saturating_sub(1);
        let mut event = None;
        for _ in 0..STEPS {
            if matches!(self.phase, Phase::Rolling | Phase::Tilted) {
                event = event.max(self.step(pull));
            }
            self.turn_flippers();
        }
        if self.phase == Phase::Tilted {
            event = None;
        }
        event.max(self.lose())
    }

    fn turn_flippers(&mut self) {
        for thing in self.table.things.iter_mut() {
            if let Thing::Flipper { side, raised, .. } = thing {
                let by = if self.held[side.index()] { FLIPPER_PACE } else { -FLIPPER_PACE };
                *raised = (*raised + by).clamp(0.0, 1.0);
            }
        }
    }

    /// The balls that are gone, and the life with the last of them.
    fn lose(&mut self) -> Option<Event> {
        if !matches!(self.phase, Phase::Rolling | Phase::Tilted) {
            return None;
        }
        let mut event = None;
        for ball in self.table.balls.iter_mut().filter(|ball| !ball.is_lost && ball.is_gone()) {
            ball.is_lost = true;
            event = Some(Event::BallLost);
        }
        if self.table.balls.iter().any(|ball| !ball.is_lost) {
            return event;
        }
        self.lives -= 1;
        if self.lives > 0 {
            self.serve();
            return event;
        }
        self.phase = Phase::Over;
        Some(Event::Over)
    }

    fn step(&mut self, pull: f32) -> Option<Event> {
        self.knock_balls();
        let mut event = None;
        for at in 0..self.table.balls.len() {
            let mut ball = self.table.balls[at];
            if ball.is_lost {
                continue;
            }
            let was_on = ball.on.take();
            for place in 0..self.table.things.len() {
                event = event.max(self.meet(&mut ball, place, was_on));
            }
            ball.go(pull);
            self.table.balls[at] = ball;
        }
        event
    }

    /// Two that touch swap their speeds along the line between them.
    fn knock_balls(&mut self) {
        let mut rest: &mut [Ball] = &mut self.table.balls;
        while let Some((one, others)) = mem::take(&mut rest).split_first_mut() {
            let is_there = !one.is_lost;
            for other in others.iter_mut().filter(|other| is_there && !other.is_lost) {
                let gap = other.at - one.at;
                let overlap = one.radius + other.radius - gap.length();
                if overlap <= 0.0 {
                    continue;
                }
                let way = gap.way().unwrap_or(UP);
                let (first, second) = (one.speed_now(), other.speed_now());
                let (along_first, along_second) = (first.dot(way), second.dot(way));
                let apart = way * (overlap / 2.0);
                // They may touch still while they part already.
                let swap = if along_first > along_second {
                    [along_second * KNOCK - along_first, along_first * KNOCK - along_second]
                } else {
                    [0.0; 2]
                };
                one.send(one.at - apart, first + way * swap[0]);
                other.send(other.at + apart, second + way * swap[1]);
            }
            rest = others;
        }
    }

    /// What one thing does with a ball.
    fn meet(&mut self, ball: &mut Ball, place: usize, was_on: Option<u16>) -> Option<Event> {
        let counts = self.phase != Phase::Tilted;
        let held = self.held;
        match &mut self.table.things[place] {
            Thing::Bumper { position, radius, now, glow, .. } => {
                let reach = *radius + ball.radius;
                let gap = ball.at - *position;
                if !now.is_solid || gap.dot(gap) >= reach * reach {
                    return None;
                }
                ball.throw_from(*position, reach, BUMP);
                if counts {
                    *glow = BUMPER_GLOW;
                    self.earn(500);
                    self.send(place);
                }
                Some(Event::Bumper)
            }
            Thing::Arc { position, radius, start, sweep, is_inside } => {
                let gap = ball.at - *position;
                let (distance, came_from) = (gap.length(), (ball.before - *position).length());
                let way = gap.way()?;
                let out = ball.speed_now().dot(way);
                // What comes from its open side goes through.
                let touches = if *is_inside {
                    came_from < *radius && distance + ball.radius > *radius
                } else {
                    came_from >= *radius && distance < *radius + ball.radius && out < 0.0
                };
                if !touches || !Arch::new(*start, *sweep).has(way) {
                    return None;
                }
                if *is_inside {
                    ball.throw_from(*position, *radius - ball.radius, out.min(-INSIDE_BOUNCE * out));
                } else {
                    ball.throw_from(*position, *radius + ball.radius, BUMP);
                }
                None
            }
            Thing::Rail { start, end, .. } | Thing::Gate { start, end, .. } if !ball.is_near(*start, *end, 0.0) => None,
            Thing::Rail { start, end, bounce, has_two_sides } => {
                let mut front = Contact::front(*start, *end);
                if *has_two_sides && (ball.before - *start).dot(front) < 0.0 {
                    front = -front;
                }
                let contact = Contact::of(ball, *start, *end, front)?;
                let speed = ball.speed_now();
                let against = -speed.dot(contact.way);
                if against <= 0.0 {
                    return None;
                }
                let speed = speed + contact.way * (against * (1.0 + *bounce));
                ball.send(contact.place + contact.way * ball.radius, speed);
                (against > HEARD).then_some(Event::Rail)
            }
            Thing::Gate { start, end, is_first, .. } => {
                let front = Contact::front(*start, *end);
                let contact = Contact::of(ball, *start, *end, front)?;
                let speed = ball.speed_now();
                let across = -speed.dot(front);
                if across <= 0.0 || !(0.0..=1.0).contains(&contact.along) {
                    return None;
                }
                let partner = if *is_first { place + 1 } else { place - 1 };
                let Thing::Gate { start: other_start, end: other_end, .. } = self.table.things[partner] else {
                    return None;
                };
                let other_front = Contact::front(other_start, other_end);
                // Who goes in to the left comes out to the right of the other, as if it was turned round.
                let along = speed.dot(-front.to_left());
                let exit = other_end + (other_start - other_end) * contact.along;
                let speed = other_front * across + other_front.to_left() * along;
                ball.send(exit + other_front * ball.radius, speed);
                if counts && let Thing::Gate { glow, entry, .. } = &mut self.table.things[place] {
                    (*glow, *entry) = (GATE_GLOW, contact.along);
                    self.earn(200);
                }
                Some(Event::Portal)
            }
            Thing::Rollover { position, is_lit, .. } => {
                let gap = ball.at - *position;
                if *is_lit || !counts || gap.dot(gap) >= ROLLOVER_REACH * ROLLOVER_REACH {
                    return None;
                }
                *is_lit = true;
                self.earn(400);
                self.send(place);
                Some(Event::Rollover)
            }
            Thing::Turbo { position, radius, way, boost } => {
                let (gap, reach) = (ball.at - *position, *radius + TURBO_EDGE);
                if gap.dot(gap) < reach * reach {
                    ball.send(ball.at, *way * *boost);
                }
                None
            }
            Thing::Flipper { pivot, size, .. } if !ball.is_near(*pivot, *pivot, *size + FLIPPER_EDGE) => None,
            Thing::Flipper { pivot, size, side, raised } => {
                let end = flipper_end(*pivot, *size, *side, *raised);
                let near = ball.at.closest(*pivot, end);
                let (gap, reach) = (ball.at - near, FLIPPER_EDGE + ball.radius);
                if gap.dot(gap) >= reach * reach {
                    return None;
                }
                let above = match side {
                    Side::Left => (end - *pivot).to_left(),
                    Side::Right => -(end - *pivot).to_left(),
                };
                let way = gap.way().or(above.way())?;
                let is_up = held[side.index()];
                let comes_to_ball =
                    if is_up { *raised < 1.0 && way.dot(above) > 0.0 } else { *raised > 0.0 && way.dot(above) < 0.0 };
                let most = if comes_to_ball { FLIPPER_THROW } else { FLIPPER_BOUNCE };
                // What touches the ball goes round the pivot, so beside it less of its way is towards the ball.
                let edge = (near + way * FLIPPER_EDGE - *pivot).way()?;
                let out = edge.to_left().dot(way).abs() * most;
                // It never holds back one that leaves already.
                ball.throw_from(near, reach, out.max(ball.speed_now().dot(way)));
                let place = place as u16;
                ball.on = Some(place);
                if was_on != Some(place) {
                    self.earn(50);
                }
                None
            }
        }
    }

    const fn earn(&mut self, points: u32) {
        if !matches!(self.phase, Phase::Tilted) {
            self.score = self.score.saturating_add(points);
        }
    }

    /// Something that may send a signal was hit.
    fn send(&mut self, place: usize) {
        let Some(signal) = self.table.things[place].signal_mut() else { return };
        signal.was_hit = true;
        let (Some(number), is_enough) = (signal.sends, signal.is_enough) else { return };
        let mut senders = self.table.things.iter().filter_map(Thing::signal).filter(|one| one.sends == Some(number));
        if !is_enough && !senders.all(|one| one.was_hit) {
            return;
        }
        for thing in self.table.things.iter_mut() {
            let Some(signal) = thing.signal_mut() else { continue };
            let waited = signal.waits_for == Some(number);
            let sent = signal.sends == Some(number) && mem::take(&mut signal.was_hit);
            match thing {
                Thing::Bumper { now, .. } if waited => *now = Presence::THERE,
                Thing::Bumper { now, .. } if sent => *now = Presence::AWAY,
                Thing::Rollover { is_lit, .. } if waited => *is_lit = false,
                _ => {}
            }
        }
    }
}
