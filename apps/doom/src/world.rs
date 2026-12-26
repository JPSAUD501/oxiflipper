// SPDX-License-Identifier: GPL-3.0-only

//! The rules. The numbers are those of Momentum's app, which counts in ticks of 83 ms. Here a step is half of one, so
//! that the picture goes on twice as often: a speed is half of what it is there, and a time twice as many. Where a rule
//! is another one, it says why.

use crate::{
    level::{Cell, LEVELS, Level, MOST_CELLS, MOST_DOORS, MOST_FOES, MOST_ITEMS, Start},
    math::{Angle, Few, ONE, Point, over, times, way},
};

/// Milliseconds for each step.
pub const PACE: u32 = 42;
pub const HEALTHY: u8 = 100;

/// How far a person walks in a step, once they are going.
const FASTEST: i32 = ONE / 10;
/// How much of what is missing to it comes in a step. Two of them are the 0.4 of a tick, and for a stop its 0.5.
const STARTS: i32 = 14_772;
const STOPS: i32 = 19_195;
/// Slower than this is standing still.
const STANDS: i32 = 98;
/// 0.06 radians.
const TURNS: Angle = 626;
/// The first steps of a turn are half as wide, or nobody could aim at what is far.
const AIMS: u8 = 3;
/// How close to a wall a body comes.
const BODY: i32 = ONE / 5;
/// How close to a foe a person comes. In Momentum it is 0.2, where the foe is all that there is to see.
const APART: i32 = ONE / 2;

/// The gun comes up to here, and a shot throws it higher. Counted in half dots of the picture.
pub const GUN_READY: u8 = 36;
pub const GUN_SHOT: u8 = 44;
/// From one shot to the next.
const RELOAD: u8 = 12;
const DAMAGE: u8 = 20;

pub const FOE_HEALTH: u8 = 50;
const FOE_SPEED: i32 = ONE / 100;
/// A foe that is farther away stands still.
const FOE_SIGHT: i32 = 4 * ONE;
/// In Momentum it is 0.35, for the same reason as [`APART`].
const FOE_REACH: i32 = ONE * 3 / 4;
const FOE_HITS: u8 = 8;
const BALL_HITS: u8 = 20;
const BALL_SPEED: i32 = ONE / 10;
/// In Momentum it is half of that, and a ball only has 90 directions, so it can miss somebody who does not move.
const BALL_SIZE: i32 = ONE / 5;

const MEDIKIT: u8 = 50;
/// In Momentum it is 0.3, which is easy to walk past.
const ITEM_SIZE: i32 = ONE / 2;
const DOOR_SPEED: i32 = ONE / 10;

/// For how long a word about what was found stays.
const NOTE: u8 = 36;
/// For how long the picture shows that something hurt.
const HURT: u8 = 2;
/// Who died sinks for this long, and looks up until the list comes.
const SINKS: u8 = 20;
const LIES: u8 = 32;

/// What the keys want in a step.
#[derive(Clone, Copy, Default)]
pub struct Will {
    /// 1 is on, -1 is back.
    pub walks: i32,
    /// 1 is to the right.
    pub turns: i32,
    pub shoots: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Mood {
    /// It does not mind the person.
    #[default]
    Stands,
    Walks,
    Fires,
    Reaches,
    Hurts,
    Dead,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Foe {
    pub at: Point,
    pub mood: Mood,
    /// Steps until it does the next thing.
    pub waits: u8,
    pub health: u8,
    /// The person saw it before, so it minds them.
    pub is_known: bool,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Ball {
    pub at: Point,
    by: Point,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Item {
    pub at: Point,
    pub is_key: bool,
    pub is_taken: bool,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Door {
    cell: (i32, i32),
    is_locked: bool,
    /// How far, from 0 to [`ONE`]. It never closes again.
    pub open: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Note {
    Healed,
    Key,
    NeedsKey,
}

/// What is heard of a step. Of several it is the last one here, because there is one speaker.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Cry {
    Ball,
    Shot,
    Door,
    Locked,
    FoeHurt,
    FoeDown,
    Found,
    Hurt,
    Died,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    On,
    Out,
    /// The person died, and had the time to see it.
    Over,
}

pub struct World {
    level: &'static Level,
    /// Which of [`LEVELS`] it is.
    pub number: usize,
    pub at: Point,
    pub looks: Angle,
    speed: i32,
    /// For how many steps the turn goes on.
    turned: u8,
    pub health: u8,
    pub keys: u8,
    pub gun: u8,
    reload: u8,
    pub foes: Few<Foe, MOST_FOES>,
    pub balls: Few<Ball, MOST_FOES>,
    pub items: Few<Item, MOST_ITEMS>,
    pub doors: Few<Door, MOST_DOORS>,
    /// The floor that the person saw, a bit for each cell of a row.
    pub seen: [u32; MOST_CELLS],
    pub steps: u32,
    hurt: u8,
    note: Option<(Note, u8)>,
    /// For how long they are dead.
    fell: u8,
    cry: Option<Cry>,
}

/// Where a line from a place meets something.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// In lengths of the line that was asked for.
    pub distance: i32,
    pub what: Surface,
    /// It is a side that looks up or down in the level.
    pub is_across: bool,
    pub cell: (i32, i32),
    /// Where on it, from 0 to [`ONE`].
    pub along: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Wall,
    Door { is_locked: bool },
    Exit,
}

impl World {
    /// The beginning of one of [`LEVELS`].
    pub fn new(number: usize, health: u8) -> Self {
        let number = number.min(LEVELS.len() - 1);
        Self::of(&LEVELS[number], number, health)
    }

    fn of(level: &'static Level, number: usize, health: u8) -> Self {
        let mut world = Self {
            level,
            number,
            at: Point::default(),
            looks: level.looks,
            speed: 0,
            turned: 0,
            health,
            keys: 0,
            gun: 0,
            reload: 0,
            foes: Few::default(),
            balls: Few::default(),
            items: Few::default(),
            doors: Few::default(),
            seen: [0; MOST_CELLS],
            steps: 0,
            hurt: 0,
            note: None,
            fell: 0,
            cry: None,
        };
        for (x, y, start) in level.starts() {
            let at = Point::middle(x, y);
            match start {
                Start::Person => world.at = at,
                Start::Foe => world.foes.push(Foe { at, health: FOE_HEALTH, ..Foe::default() }),
                Start::Medikit | Start::Key => {
                    world.items.push(Item { at, is_key: start == Start::Key, is_taken: false });
                }
                Start::Door { is_locked } => world.doors.push(Door { cell: at.cell(), is_locked, open: 0 }),
            }
        }
        world.look_around();
        world
    }

    pub const fn is_dead(&self) -> bool {
        self.health == 0
    }

    pub const fn is_hurt(&self) -> bool {
        self.hurt > 0
    }

    pub fn note(&self) -> Option<Note> {
        self.note.map(|(note, _)| note)
    }

    pub fn foes_down(&self) -> usize {
        self.foes.iter().filter(|foe| foe.health == 0).count()
    }

    /// How fast they walk, from 0 to [`ONE`].
    pub fn haste(&self) -> i32 {
        over(self.speed.abs(), FASTEST).min(ONE)
    }

    /// How far the eyes of who died sank, from 0 to [`ONE`].
    pub fn sunk(&self) -> i32 {
        i32::from(self.fell.min(SINKS)) * ONE / i32::from(SINKS)
    }

    pub fn is_wall(&self, x: i32, y: i32) -> bool {
        self.level.at(x, y) == Cell::Wall
    }

    /// Whether a door that is not open is there.
    pub fn is_closed(&self, x: i32, y: i32) -> bool {
        self.door((x, y)).is_some_and(|door| door.open < ONE)
    }

    pub fn has_seen(&self, x: i32, y: i32) -> bool {
        (0..32).contains(&x) && usize::try_from(y).is_ok_and(|y| self.seen.get(y).is_some_and(|row| row & 1 << x != 0))
    }

    /// Whether anything can be there.
    fn is_open(&self, at: Point) -> bool {
        self.level.is_floor(at) || self.door(at.cell()).is_some_and(|door| door.open == ONE)
    }

    /// Whether a body can be there, with all four of its corners.
    pub fn has_room(&self, at: Point) -> bool {
        let corners = [(-BODY, -BODY), (BODY, -BODY), (-BODY, BODY), (BODY, BODY)];
        corners.into_iter().all(|(x, y)| self.is_open(at.plus(Point::new(x, y))))
    }

    fn door(&self, cell: (i32, i32)) -> Option<&Door> {
        self.doors.iter().find(|door| door.cell == cell)
    }

    /// Goes from cell to cell along `line`, and tells `each` about those that it goes through. After `most` of them it
    /// gives up.
    pub fn cast(&self, from: Point, line: Point, most: u32, mut each: impl FnMut(i32, i32)) -> Option<Hit> {
        // How far it is from one edge to the next, and to the first one.
        let gap = |side: i32| u32::MAX.checked_div(side.unsigned_abs()).unwrap_or(u32::MAX);
        let first = |place: i32, side: i32, gap: u32| {
            let gone = place & (ONE - 1);
            let rest = if side < 0 { gone } else { ONE - gone };
            u32::try_from((u64::from(rest.unsigned_abs()) * u64::from(gap)) >> 16).unwrap_or(u32::MAX)
        };
        let (gap_x, gap_y) = (gap(line.x), gap(line.y));
        let (mut to_x, mut to_y) = (first(from.x, line.x, gap_x), first(from.y, line.y, gap_y));
        let (mut x, mut y) = from.cell();
        each(x, y);
        for _ in 0..most {
            let is_across = to_x >= to_y;
            let (distance, other, gap) = if is_across { (to_y, to_x, gap_y) } else { (to_x, to_y, gap_x) };
            if is_across {
                to_y = to_y.saturating_add(gap_y);
                y += line.y.signum();
            } else {
                to_x = to_x.saturating_add(gap_x);
                x += line.x.signum();
            }
            let far = |distance: u32| i32::try_from(distance).unwrap_or(i32::MAX);
            let along = |distance: u32| {
                let (place, side) = if is_across { (from.x, line.x) } else { (from.y, line.y) };
                place.wrapping_add(times(side, far(distance))) & (ONE - 1)
            };
            let hit = |distance: u32, what, along: i32| {
                Some(Hit { distance: far(distance), what, is_across, cell: (x, y), along })
            };
            match self.level.at(x, y) {
                Cell::Floor => {}
                Cell::Wall => return hit(distance, Surface::Wall, along(distance)),
                Cell::Exit => return hit(distance, Surface::Exit, along(distance)),
                // It is in the middle of its cell, and goes into the wall beside it.
                Cell::Door => {
                    let door = self.door((x, y)).copied().unwrap_or_default();
                    let middle = distance.saturating_add(gap / 2);
                    let place = along(middle);
                    if middle < other && place >= door.open {
                        return hit(middle, Surface::Door { is_locked: door.is_locked }, place - door.open);
                    }
                }
            }
            each(x, y);
        }
        None
    }

    /// Whether nothing is between the two.
    fn is_clear(&self, from: Point, to: Point) -> bool {
        self.cast(from, from.to(to), 2 * MOST_CELLS as u32, |_, _| {}).is_none_or(|hit| hit.distance >= ONE)
    }

    pub fn step(&mut self, will: Will) -> (Went, Option<Cry>) {
        self.steps = self.steps.saturating_add(1);
        self.cry = None;
        self.hurt = self.hurt.saturating_sub(1);
        self.note = self.note.and_then(|(note, left)| Some((note, left.checked_sub(1)?)));
        for door in self.doors.iter_mut().filter(|door| door.open > 0) {
            door.open = (door.open + DOOR_SPEED).min(ONE);
        }
        let mut is_out = false;
        if self.is_dead() {
            self.fell = self.fell.saturating_add(1);
            self.gun = self.gun.saturating_sub(2);
        } else {
            self.turn(will.turns);
            is_out = self.walk(will.walks);
            self.hold_gun(will.shoots);
            self.look_around();
        }
        self.move_balls();
        for at in 0..self.foes.len() {
            let mut foe = self.foes[at];
            self.live(&mut foe);
            self.foes[at] = foe;
        }
        self.find();
        let went = if is_out && !self.is_dead() {
            Went::Out
        } else if self.fell >= LIES {
            Went::Over
        } else {
            Went::On
        };
        (went, self.cry)
    }

    fn cry(&mut self, cry: Cry) {
        self.cry = self.cry.max(Some(cry));
    }

    fn turn(&mut self, turns: i32) {
        if turns == 0 {
            self.turned = 0;
            return;
        }
        let by = if self.turned < AIMS { TURNS / 2 } else { TURNS };
        self.turned = self.turned.saturating_add(1);
        self.looks = if turns > 0 { self.looks.wrapping_add(by) } else { self.looks.wrapping_sub(by) };
    }

    /// Whether they got out.
    fn walk(&mut self, walks: i32) -> bool {
        self.speed +=
            if walks == 0 { -times(self.speed, STOPS) } else { times(walks.signum() * FASTEST - self.speed, STARTS) };
        if walks == 0 && self.speed.abs() <= STANDS {
            self.speed = 0;
            return false;
        }
        let by = way(self.looks).times(self.speed);
        let mut is_out = false;
        for by in [Point::new(by.x, 0), Point::new(0, by.y)] {
            let next = self.at.plus(by);
            if self.has_room(next) {
                let is_in_the_way =
                    |foe: &Foe| foe.health > 0 && foe.at.to(next).length() < APART.min(foe.at.to(self.at).length());
                if !self.foes.iter().any(is_in_the_way) {
                    self.at = next;
                }
            } else {
                let edge = next.plus(Point::new(by.x.signum() * BODY, by.y.signum() * BODY));
                is_out |= self.push(edge.cell());
            }
        }
        is_out
    }

    /// Walking into a door opens it, because no key is left for that. Whether it was the way out.
    fn push(&mut self, cell: (i32, i32)) -> bool {
        let has_key = self.keys > 0;
        if let Some(door) = self.doors.iter_mut().find(|door| door.cell == cell && door.open == 0) {
            if door.is_locked && !has_key {
                if self.note.is_none_or(|(note, _)| note != Note::NeedsKey) {
                    self.cry(Cry::Locked);
                }
                self.note = Some((Note::NeedsKey, NOTE));
            } else {
                self.keys -= u8::from(door.is_locked);
                door.open = DOOR_SPEED;
                self.cry(Cry::Door);
            }
        }
        self.level.at(cell.0, cell.1) == Cell::Exit
    }

    fn hold_gun(&mut self, shoots: bool) {
        self.reload = self.reload.saturating_sub(1);
        if self.gun < GUN_READY {
            self.gun += 2;
        } else if self.gun > GUN_READY {
            self.gun -= 1;
        } else if shoots && self.reload == 0 {
            (self.gun, self.reload) = (GUN_SHOT, RELOAD);
            self.cry(Cry::Shot);
            self.shoot();
        }
    }

    /// It hits the first foe in the middle of the picture. In Momentum a shot goes through walls and through all foes,
    /// and does so little to one that is not dead on that it can take fifty of them.
    fn shoot(&mut self) {
        let (from, ahead) = (self.at, way(self.looks));
        let wall = self.cast(from, ahead, 2 * MOST_CELLS as u32, |_, _| {}).map_or(i32::MAX, |hit| hit.distance);
        let place = |foe: &Foe| {
            let to = from.to(foe.at);
            (to.along(ahead), to.along(ahead.turned()).abs())
        };
        // As wide as a foe, and as what the least turn makes at that distance.
        let width = |far: i32| ONE * 9 / 40 + far / 25;
        let is_hit = |foe: &Foe| {
            let (far, aside) = place(foe);
            foe.health > 0 && far > 0 && far < wall && aside < width(far)
        };
        let Some(foe) = self.foes.iter_mut().filter(|foe| is_hit(foe)).min_by_key(|foe| place(foe).0) else { return };
        let (far, aside) = place(foe);
        foe.health = foe.health.saturating_sub(if aside <= width(far) / 2 { DAMAGE } else { DAMAGE / 2 });
        let is_down = foe.health == 0;
        // Who is shot knows that somebody is there.
        foe.is_known = true;
        (foe.mood, foe.waits) = if is_down { (Mood::Dead, 12) } else { (Mood::Hurts, 8) };
        self.cry(if is_down { Cry::FoeDown } else { Cry::FoeHurt });
    }

    fn take(&mut self, damage: u8) {
        if !self.is_dead() {
            self.health = self.health.saturating_sub(damage);
            self.hurt = HURT;
            self.cry(if self.is_dead() { Cry::Died } else { Cry::Hurt });
        }
    }

    fn move_balls(&mut self) {
        let mut balls = self.balls;
        balls.iter_mut().for_each(|ball| ball.at = ball.at.plus(ball.by));
        let hits = |ball: &Ball| ball.at.to(self.at).length() < BALL_SIZE;
        let count = balls.iter().filter(|ball| hits(ball)).count();
        balls.retain(|ball| self.is_open(ball.at) && !hits(ball));
        self.balls = balls;
        (0..count).for_each(|_| self.take(BALL_HITS));
    }

    fn live(&mut self, foe: &mut Foe) {
        foe.waits = foe.waits.saturating_sub(1);
        if foe.mood == Mood::Dead {
            return;
        }
        let to = foe.at.to(self.at);
        let far = to.length();
        if !foe.is_known {
            let ahead = way(self.looks);
            let (depth, aside) = (-to.along(ahead), to.along(ahead.turned()).abs());
            foe.is_known = depth > aside && depth < 10 * ONE && self.is_clear(self.at, foe.at);
        }
        if matches!(foe.mood, Mood::Hurts | Mood::Fires) {
            if foe.waits == 0 {
                (foe.mood, foe.waits) = (Mood::Walks, 80);
            }
            return;
        }
        if !foe.is_known || self.is_dead() || far >= FOE_SIGHT {
            foe.mood = Mood::Stands;
        } else if far < FOE_REACH && self.is_clear(foe.at, self.at) {
            if foe.mood != Mood::Reaches {
                (foe.mood, foe.waits) = (Mood::Reaches, 20);
            } else if foe.waits == 0 {
                foe.waits = 28;
                self.take(FOE_HITS);
            }
        } else if foe.mood != Mood::Walks {
            (foe.mood, foe.waits) = (Mood::Walks, 40);
        } else if foe.waits == 0 && self.is_clear(foe.at, self.at) {
            let by = Point::new(over(to.x, far), over(to.y, far)).times(BALL_SPEED);
            self.balls.push(Ball { at: foe.at, by });
            self.cry(Cry::Ball);
            (foe.mood, foe.waits) = (Mood::Fires, 12);
        } else {
            // Along both sides at once. It stops when it is there, and does not tremble.
            let towards = |far: i32| far.clamp(-FOE_SPEED, FOE_SPEED);
            for by in [Point::new(towards(to.x), 0), Point::new(0, towards(to.y))] {
                let next = foe.at.plus(by);
                if self.has_room(next) {
                    foe.at = next;
                }
            }
        }
    }

    fn find(&mut self) {
        if self.is_dead() {
            return;
        }
        for at in 0..self.items.len() {
            let item = self.items[at];
            // Who needs no medikit leaves it there for later. In Momentum it is gone for nothing.
            let is_of_use = item.is_key || self.health < HEALTHY;
            if item.is_taken || !is_of_use || item.at.to(self.at).length() >= ITEM_SIZE {
                continue;
            }
            self.items[at].is_taken = true;
            if item.is_key {
                self.keys += 1;
            } else {
                self.health = (self.health + MEDIKIT).min(HEALTHY);
            }
            self.note = Some((if item.is_key { Note::Key } else { Note::Healed }, NOTE));
            self.cry(Cry::Found);
        }
    }

    /// Keeps in mind the floor in sight, for the map.
    fn look_around(&mut self) {
        let ahead = way(self.looks);
        let mut seen = self.seen;
        for aside in -4..=4 {
            let line = ahead.plus(ahead.turned().times(aside * ONE / 6));
            self.cast(self.at, line, 16, |x, y| {
                if let Some(row) = usize::try_from(y).ok().and_then(|y| seen.get_mut(y)) {
                    *row |= u32::try_from(x).ok().and_then(|x| 1u32.checked_shl(x)).unwrap_or(0);
                }
            });
        }
        self.seen = seen;
    }
}

#[cfg(test)]
mod tests;
