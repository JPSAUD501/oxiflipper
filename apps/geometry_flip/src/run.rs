// SPDX-License-Identifier: GPL-3.0-only

//! One run through a level. How it falls, jumps and flies, and what stops it, are as in Momentum's app, so a level that
//! can be passed there can be passed here. Only one thing differs: a platform holds for all of its length, where that
//! of Momentum is gone once its first block left the display.

use crate::level::{Kind, Level, Thing};

/// The player and one block, in dots.
pub const CELL: i32 = 8;
/// From one column to the next. So two blocks in two columns have a gap between them, and a platform has none.
pub const COLUMN: i32 = 20;
/// Where the player is, from the left.
pub const PLAYER: i32 = 20;
/// The first row of the ground, from the top.
pub const GROUND: i32 = 56;
/// How many cells a portal is high.
pub const PORTAL: i32 = 3;

/// Dots in a second, and what they gain in each second.
const PACE: f32 = 60.0;
const JUMP: f32 = 120.0;
const CUBE_FALLS: f32 = 250.0;
const FLAP: f32 = 100.0;
const SHIP_FALLS: f32 = 150.0;
const FASTEST: f32 = 200.0;
/// A cube can still jump for so many milliseconds after it stood on a block, or landed on the ground.
const GRACE: u32 = 120;

const LOWEST: f32 = (GROUND - CELL) as f32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Cube,
    Ship,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    On,
    Over,
    /// It got to the end.
    Through,
}

#[derive(Clone, Copy)]
pub struct Run {
    pub shape: Shape,
    /// The ship falls up.
    pub falls_up: bool,
    /// The top of the player.
    y: f32,
    /// Down, in dots per second.
    speed: f32,
    scroll: f32,
    is_standing: bool,
    /// Milliseconds since it last stood on a block, or landed.
    stood: u32,
    /// The press that is on did its one jump.
    is_spent: bool,
}

/// What came of one thing.
enum Met {
    Nothing,
    /// It is something else now, or falls another way, and nothing after it counts in this step.
    Changed,
    Crash,
}

impl Thing {
    /// Where its left side is, with this much of the level gone.
    pub fn left(&self, scrolled: i32) -> i32 {
        i32::from(self.x) * COLUMN - scrolled
    }

    pub fn right(&self, scrolled: i32) -> i32 {
        self.left(scrolled) + i32::from(self.length) * CELL
    }

    /// The top of its lowest cell.
    pub fn top(&self) -> i32 {
        GROUND - (i32::from(self.y) + 1) * CELL
    }

    pub const fn is_portal(&self) -> bool {
        matches!(self.kind, Kind::ToShip | Kind::ToCube | Kind::FallUp | Kind::FallDown)
    }
}

impl Level {
    /// The things between these two places, from the left. A few more may be there, but none is missing.
    pub fn between(&self, scrolled: i32, right: i32) -> impl Iterator<Item = &Thing> {
        // A platform of 100 blocks began up to 40 columns before its end.
        let first = scrolled / COLUMN - 41;
        let from = self.things().partition_point(|thing| i32::from(thing.x) < first);
        self.things().iter().skip(from).take_while(move |thing| thing.left(scrolled) < right)
    }
}

impl Run {
    pub const fn new() -> Self {
        Self {
            shape: Shape::Cube,
            falls_up: false,
            y: LOWEST,
            speed: 0.0,
            scroll: 0.0,
            is_standing: true,
            stood: 0,
            is_spent: false,
        }
    }

    pub const fn top(&self) -> i32 {
        self.y as i32
    }

    /// How much of the level is gone, in dots.
    pub const fn scrolled(&self) -> i32 {
        self.scroll as i32
    }

    /// From 0 to 100. It is 100 only at the end.
    pub fn percent(&self, level: &Level) -> u8 {
        let all = level.end.saturating_mul(COLUMN).max(1);
        (i64::from(self.scrolled()) * 100 / i64::from(all)).clamp(0, 100) as u8
    }

    /// OK is down, this many milliseconds after the last step. One press jumps once.
    pub fn press(&mut self, later: u32) {
        if self.is_spent {
            return;
        }
        match self.shape {
            Shape::Ship => self.speed = if self.falls_up { FLAP } else { -FLAP },
            Shape::Cube if self.is_standing || self.stood + later < GRACE => self.speed = -JUMP,
            Shape::Cube => return,
        }
        self.is_spent = true;
    }

    /// The press that is on does nothing more.
    pub const fn spend(&mut self) {
        self.is_spent = true;
    }

    pub const fn let_go(&mut self) {
        self.is_spent = false;
    }

    pub fn step(&mut self, level: &Level, passed: u32) -> Went {
        let time = passed as f32 / 1000.0;
        self.stood = self.stood.saturating_add(passed);
        self.scroll += PACE * time;
        if self.scroll >= level.end.saturating_mul(COLUMN) as f32 {
            return Went::Through;
        }
        match self.shape {
            Shape::Cube => self.fall(time),
            Shape::Ship => self.glide(time),
        }
        for thing in level.between(self.scrolled(), PLAYER + CELL) {
            match self.meet(thing) {
                Met::Nothing => {}
                Met::Changed => break,
                Met::Crash => return Went::Over,
            }
        }
        Went::On
    }

    fn fall(&mut self, time: f32) {
        self.speed += CUBE_FALLS * time;
        self.y += self.speed * time;
        let was_standing = core::mem::take(&mut self.is_standing);
        if self.y > LOWEST {
            (self.y, self.speed, self.is_standing) = (LOWEST, 0.0, true);
            if !was_standing {
                self.stood = 0;
            }
        }
        if self.y < 0.0 {
            (self.y, self.speed) = (0.0, 0.0);
        }
    }

    fn glide(&mut self, time: f32) {
        self.speed = if self.falls_up {
            (self.speed - SHIP_FALLS * time).max(-FASTEST)
        } else {
            (self.speed + SHIP_FALLS * time).min(FASTEST)
        };
        self.y += self.speed * time;
        if !(0.0..=LOWEST).contains(&self.y) {
            (self.y, self.speed) = (self.y.clamp(0.0, LOWEST), 0.0);
        }
    }

    fn meet(&mut self, thing: &Thing) -> Met {
        let (left, right) = (thing.left(self.scrolled()), thing.right(self.scrolled()));
        let (top, bottom) = (self.top(), self.top() + CELL);
        // The rows that it has. Those of three of the spikes are only a line, which is crossed or not.
        let (from, to) = match thing.kind {
            Kind::Block | Kind::SpikeUp => (thing.top(), thing.top() + CELL),
            Kind::SpikeDown => (thing.top() + CELL, thing.top() + CELL),
            Kind::SpikeLeft | Kind::SpikeRight => (thing.top(), thing.top()),
            _ => (thing.top() - (PORTAL - 1) * CELL, thing.top() + CELL),
        };
        if left >= PLAYER + CELL || right <= PLAYER || top >= to || bottom <= from {
            return Met::Nothing;
        }
        match (thing.kind, self.shape) {
            (Kind::Block, Shape::Cube) => {
                let sides = (PLAYER + CELL - left).min(right - PLAYER);
                let (over, under) = (bottom - from, to - top);
                let least = sides.min(over).min(under);
                if least == over && self.speed >= 0.0 {
                    (self.y, self.speed) = ((from - CELL) as f32, 0.0);
                    if !core::mem::replace(&mut self.is_standing, true) {
                        self.stood = 0;
                    }
                } else if least == under && self.speed <= 0.0 {
                    (self.y, self.speed) = (to as f32, 0.0);
                } else {
                    return Met::Crash;
                }
                Met::Nothing
            }
            (Kind::ToShip | Kind::ToCube, _) => {
                self.shape = if thing.kind == Kind::ToShip { Shape::Ship } else { Shape::Cube };
                (self.speed, self.is_standing) = (0.0, false);
                Met::Changed
            }
            (Kind::FallUp | Kind::FallDown, shape) => {
                if shape == Shape::Ship {
                    self.falls_up = thing.kind == Kind::FallUp;
                }
                Met::Changed
            }
            _ => Met::Crash,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::string::String;

    use super::*;

    /// "48 a*3" is "48 a a a".
    fn unpacked(text: &str) -> Vec<&str> {
        let words = text.split_whitespace().map(|word| word.split_once('*').unwrap_or((word, "1")));
        words.flat_map(|(word, count)| std::iter::repeat_n(word, count.parse().expect("a count"))).collect()
    }

    #[test]
    fn a_run_goes_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/geometry").cases() {
            let mut level = Level::empty();
            level.load_text(&String::from_utf8(case.quoted("text")).expect("plain text"));
            for ((turns, seen), ends) in case.all("turns").zip(case.all("seen")).zip(case.all("ends")) {
                let mut run = Run::new();
                let mut seen = unpacked(seen).into_iter();
                for (at, turn) in unpacked(turns).into_iter().enumerate() {
                    let (passed, key) = turn.split_at(turn.len() - 1);
                    let passed = passed.parse().expect("a time");
                    match key {
                        "P" | "R" => run.press(passed),
                        "U" => run.let_go(),
                        _ => {}
                    }
                    let ours = match run.step(&level, passed) {
                        Went::On => format!("{}{}", if run.shape == Shape::Cube { 'c' } else { 's' }, run.top()),
                        Went::Over => String::from("over"),
                        Went::Through => String::from("win"),
                    };
                    assert_eq!(ours, seen.next().unwrap_or(ends), "{}, turn {at} of {turns}", case.name());
                }
            }
        }
    }
}
