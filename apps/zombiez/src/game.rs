// SPDX-License-Identifier: GPL-3.0-only

//! The rules, as in Momentum. The field goes along from the person to where the zombies come from, and across from one
//! edge to the other. How it lies on the display is the business of who draws it.

/// Milliseconds from one step to the next.
pub const PACE: u32 = 45;
/// How many shots there are before the person has to reload.
pub const SHOTS: usize = 10;
pub const LIVES: u16 = 20;
/// Where a zombie is at the wall, where it comes, and where a shot is gone.
pub const WALL: i32 = 16;
pub const START: i32 = 126;
pub const END: i32 = 128;
/// Where the person stands along the field.
pub const PERSON: i32 = 8;
/// How much a zombie takes across the field.
pub const BREADTH: i32 = 8;

/// Where the person can be across the field.
const NEAR: i32 = 5;
const FAR: i32 = 58;
/// The dots of a step while the key is held, and the steps before it counts as held.
const STRIDE: i32 = 2;
const HELD: u8 = 3;

/// Of a shot, its middle. Of a zombie, its end at the wall and its first dot across.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub along: i32,
    pub across: i32,
}

pub struct Game {
    /// Where the person is across the field.
    pub person: i32,
    pub lives: u16,
    pub points: u16,
    pub is_over: bool,
    /// Those that fly. A new one takes the place after the last one, so it may take the place of one from before the
    /// person reloaded, which is then gone.
    pub shots: [Option<Place>; SHOTS],
    pub used: usize,
    pub zombies: [Option<Place>; 3],
    /// OK went down since the last step.
    wants_shot: bool,
    /// Which way the person goes, and for how many steps.
    held: Option<(i32, u8)>,
    /// How many keys are down for each way. The last one counts, and the other way goes on once that one is up.
    down: [u8; 2],
    is_even: bool,
}

impl Game {
    pub const fn new() -> Self {
        Self {
            person: (NEAR + FAR) / 2,
            lives: LIVES,
            points: 0,
            is_over: false,
            shots: [None; SHOTS],
            used: 0,
            zombies: [None; 3],
            wants_shot: false,
            held: None,
            down: [0; 2],
            is_even: false,
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.used == SHOTS
    }

    pub const fn shoot(&mut self) {
        self.wants_shot |= !self.is_empty();
    }

    /// It also makes the person a little stronger.
    pub const fn reload(&mut self) {
        if self.is_empty() {
            (self.used, self.lives) = (0, self.lives.saturating_add(1));
        }
    }

    /// One dot at once, to aim, and then on for as long as the key is down.
    pub fn go(&mut self, way: i32) {
        self.down[side(way)] += 1;
        self.held = Some((way, 0));
        self.shift(way);
    }

    pub fn stop(&mut self, way: i32) {
        self.down[side(way)] = self.down[side(way)].saturating_sub(1);
        if self.down[side(way)] == 0 && self.held.is_some_and(|(held, _)| held == way) {
            self.held = (self.down[side(-way)] > 0).then_some((-way, HELD));
        }
    }

    /// No key is down any more.
    pub const fn let_go(&mut self) {
        (self.held, self.down, self.wants_shot) = (None, [0; 2], false);
    }

    fn shift(&mut self, by: i32) {
        self.person = (self.person + by).clamp(NEAR, FAR);
    }

    /// `chance` says where across the field a new zombie comes. Says whether one got to the wall.
    pub fn step(&mut self, chance: impl FnMut() -> i32) -> bool {
        self.is_even = !self.is_even;
        if let Some((way, steps)) = &mut self.held {
            *steps = steps.saturating_add(1);
            if *steps >= HELD {
                let by = STRIDE * *way;
                self.shift(by);
            }
        }
        self.advance(self.is_even, chance)
    }

    /// Every shot in the air makes the zombies faster, because they go on once for each of them. In Momentum they stand
    /// still while there is none, so nobody ever had to do anything. Here they go on as with one.
    fn advance(&mut self, is_even: bool, mut chance: impl FnMut() -> i32) -> bool {
        if core::mem::take(&mut self.wants_shot) && !self.is_empty() {
            self.shots[self.used] = Some(Place { along: PERSON, across: self.person });
            self.used += 1;
        }
        for zombie in &mut self.zombies {
            zombie.get_or_insert_with(|| Place { along: START, across: chance() });
        }
        let lives = (self.lives, self.is_over);
        if self.shots.iter().all(Option::is_none) {
            self.approach(None, is_even);
        }
        for at in 0..SHOTS {
            if let Some(Place { along, across }) = self.shots[at] {
                let shot = Place { along: along + 2, across };
                self.approach(Some(shot), is_even);
                self.shots[at] = (shot.along < END).then_some(shot);
            }
        }
        lives != (self.lives, self.is_over)
    }

    fn approach(&mut self, shot: Option<Place>, is_even: bool) {
        for zombie in &mut self.zombies {
            let Some(place) = zombie else { continue };
            if shot.is_some_and(|shot| is_hit(*place, shot)) {
                *zombie = None;
                self.points = self.points.saturating_add(1);
            } else if place.along <= WALL {
                *zombie = None;
                // With none left there is still this one.
                (self.lives, self.is_over) = (self.lives.saturating_sub(1), self.is_over || self.lives == 0);
            } else if is_even {
                place.along -= 1;
            }
        }
    }
}

fn is_hit(zombie: Place, shot: Place) -> bool {
    (shot.along - zombie.along).abs() <= 2 && (-4..=6).contains(&(shot.across - zombie.across))
}

fn side(way: i32) -> usize {
    usize::from(way > 0)
}

/// Where across the field a new zombie may come, so that all of it is inside. In Momentum some have their feet outside.
pub const fn places() -> (i32, u32) {
    (NEAR, (FAR + 4 - BREADTH - NEAR) as u32)
}

#[cfg(test)]
mod tests;
