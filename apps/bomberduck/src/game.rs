// SPDX-License-Identifier: GPL-3.0-only

//! The rules, in the order of Momentum's, so that the same random numbers give the same game.

use heapless::Vec;
use oxiflipper_kit::Random;

#[cfg(test)]
mod tests;

pub const WIDTH: u8 = 12;
pub const HEIGHT: u8 = 6;
/// The most ms between two steps. Each key is one, too.
pub const STEP: u32 = 100;
/// How long a blast is in sight. It only hurts as it begins.
const BLAST: u32 = 250;
const MOST_ENEMIES: usize = 10;
const MOST_BOMBS: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell {
    Free,
    /// A blast takes it away.
    Box,
    Wall,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub x: u8,
    pub y: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

impl Place {
    fn next(self, way: Way) -> Option<Self> {
        let Self { x, y } = self;
        let (x, y) = match way {
            Way::Up => (x, y.checked_sub(1)?),
            Way::Down => (x, y + 1),
            Way::Left => (x.checked_sub(1)?, y),
            Way::Right => (x + 1, y),
        };
        (x < WIDTH && y < HEIGHT).then_some(Self { x, y })
    }

    /// Where a bomb that is here reaches. It hits what is here twice.
    pub fn blast(self) -> impl Iterator<Item = Self> {
        let [up, down, left, right] = [Way::Up, Way::Down, Way::Left, Way::Right].map(|way| self.next(way));
        [up, Some(self), down, left, Some(self), right].into_iter().flatten()
    }
}

/// The duck, or one of its enemies.
#[derive(Clone, Copy)]
pub struct Walker {
    pub place: Place,
    /// Where it went last, across and down.
    pub looks_right: bool,
    pub looks_down: bool,
}

impl Walker {
    const fn new(x: u8, y: u8) -> Self {
        Self { place: Place { x, y }, looks_right: true, looks_down: true }
    }

    /// It looks there also when it cannot go there.
    fn go(&mut self, way: Way, is_free: impl Fn(Place) -> bool) {
        match way {
            Way::Up => self.looks_down = false,
            Way::Down => self.looks_down = true,
            Way::Left => self.looks_right = false,
            Way::Right => self.looks_right = true,
        }
        if let Some(next) = self.place.next(way).filter(|next| is_free(*next)) {
            self.place = next;
        }
    }
}

pub struct Enemy {
    pub walker: Walker,
    /// How many others it swallowed. Each one is one more blast that it takes, and it goes through boxes.
    pub swallowed: u8,
    moved: u32,
}

pub struct Bomb {
    pub place: Place,
    planted: u32,
    /// 0 to 2. After the last one it goes off.
    pub stage: u8,
}

pub struct Blast {
    pub place: Place,
    began: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Go(Way),
    Plant,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// The duck found the way out.
    Passed,
    Died,
}

/// What a step brought, for whoever has to be told.
#[derive(Default)]
pub struct Step {
    /// A bomb was put there, grew, or went off.
    pub is_felt: bool,
    pub end: Option<End>,
}

pub struct Game {
    /// From 0. It is the next one as soon as the duck is out.
    pub level: u16,
    cells: Cells,
    pub exit: Place,
    pub duck: Walker,
    pub enemies: Vec<Enemy, MOST_ENEMIES>,
    pub bombs: Vec<Bomb, MOST_BOMBS>,
    pub blasts: Vec<Blast, MOST_BOMBS>,
}

type Cells = [[Cell; WIDTH as usize]; HEIGHT as usize];

const fn cell_at(cells: &Cells, Place { x, y }: Place) -> Cell {
    cells[y as usize][x as usize]
}

fn is_free(cells: &Cells, bombs: &[Bomb], place: Place) -> bool {
    cell_at(cells, place) == Cell::Free && !bombs.iter().any(|bomb| bomb.place == place)
}

impl Game {
    pub fn new(level: u16, now: u32, random: &mut Random) -> Self {
        let mut game = Self {
            level,
            cells: [[Cell::Free; WIDTH as usize]; HEIGHT as usize],
            exit: Place { x: 0, y: 0 },
            duck: Walker::new(1, 1),
            enemies: Vec::new(),
            bombs: Vec::new(),
            blasts: Vec::new(),
        };
        game.lay_out(now, random);
        while !game.has_way_out() {
            game.lay_out(now, random);
        }
        game
    }

    pub fn cell(&self, place: Place) -> Cell {
        cell_at(&self.cells, place)
    }

    fn set(&mut self, place: Place, cell: Cell) {
        self.cells[usize::from(place.y)][usize::from(place.x)] = cell;
    }

    fn lay_out(&mut self, now: u32, random: &mut Random) {
        let mut below = |count: u8| random.below(count.into()) as u8;
        self.exit = Place { x: 4 + below(8), y: below(6) };
        for cell in self.cells.iter_mut().flatten() {
            *cell = [Cell::Free, Cell::Box, Cell::Wall][usize::from(below(3))];
        }
        self.duck = Walker::new(1, 1);
        self.duck.place.blast().for_each(|place| self.set(place, Cell::Free));
        self.bombs.clear();
        self.blasts.clear();
        self.enemies.clear();
        while self.enemies.len() < usize::from(u16::from(below(4)) + self.level / 5) {
            let walker = Walker::new(4 + below(7), below(6));
            // It goes at once.
            let enemy = Enemy { walker, swallowed: 0, moved: now.wrapping_sub(60_000) };
            if self.enemies.push(enemy).is_err() {
                break;
            }
            walker.place.blast().for_each(|place| self.set(place, Cell::Free));
        }
        self.set(self.exit, Cell::Box);
    }

    /// Whether the duck gets there, once the boxes are gone.
    fn has_way_out(&self) -> bool {
        let mut reached = [[false; WIDTH as usize]; HEIGHT as usize];
        let mut left = Vec::<Place, { WIDTH as usize * HEIGHT as usize }>::new();
        let mut next = Some(self.duck.place);
        while let Some(place) = next {
            if place == self.exit {
                return true;
            }
            for place in place.blast().filter(|place| self.cell(*place) != Cell::Wall) {
                // Each one goes in once, so there is room for all of them.
                if !core::mem::replace(&mut reached[usize::from(place.y)][usize::from(place.x)], true) {
                    _ = left.push(place);
                }
            }
            next = left.pop();
        }
        false
    }

    /// Whether anything goes on when nobody presses a key.
    pub fn is_still(&self) -> bool {
        self.enemies.is_empty() && self.bombs.is_empty() && self.blasts.is_empty()
    }

    /// What takes so long on the first level goes faster on each one after it.
    fn time(&self, first: u32, less: u32, least: u32) -> u32 {
        first.saturating_sub(less * u32::from(self.level)).max(least)
    }

    pub fn step(&mut self, act: Option<Act>, now: u32, random: &mut Random) -> Step {
        let mut step = Step::default();
        self.blasts.retain(|blast| now.wrapping_sub(blast.began) < BLAST);
        match act {
            Some(Act::Go(way)) => {
                let Self { duck, cells, bombs, .. } = self;
                duck.go(way, |place| is_free(cells, bombs, place));
            }
            Some(Act::Plant) => {
                let place = self.duck.place;
                if is_free(&self.cells, &self.bombs, place) {
                    step.is_felt = self.bombs.push(Bomb { place, planted: now, stage: 0 }).is_ok();
                }
            }
            None => {}
        }
        if self.duck.place == self.exit {
            step.end = Some(End::Passed);
            self.level = self.level.saturating_add(1);
        }
        self.burn(now, &mut step);
        self.meet(&mut step);
        self.move_enemies(now, random);
        self.swallow();
        step
    }

    fn burn(&mut self, now: u32, step: &mut Step) {
        let whole = self.time(3000, 150, 0);
        let mut at = 0;
        while let Some(bomb) = self.bombs.get_mut(at) {
            let age = now.wrapping_sub(bomb.planted);
            // After one that goes off, the next one waits for the next step.
            at += 1;
            if age <= whole.max(1000) {
                let stage = u8::from(age > (whole / 3).max(333)) + u8::from(age > (whole * 2 / 3).max(666));
                step.is_felt |= stage != bomb.stage;
                bomb.stage = stage;
                continue;
            }
            let place = self.bombs.remove(at - 1).place;
            step.is_felt = true;
            if self.blasts.is_full() {
                self.blasts.remove(0);
            }
            _ = self.blasts.push(Blast { place, began: now });
            for place in place.blast() {
                if self.cell(place) == Cell::Wall {
                    continue;
                }
                self.set(place, Cell::Free);
                if place == self.duck.place {
                    step.end = step.end.or(Some(End::Died));
                }
                let mut at = 0;
                while let Some(enemy) = self.enemies.get_mut(at) {
                    if enemy.walker.place == place {
                        if enemy.swallowed > 0 {
                            enemy.swallowed -= 1;
                        } else {
                            self.enemies.remove(at);
                        }
                    }
                    at += 1;
                }
            }
        }
    }

    fn meet(&self, step: &mut Step) {
        if self.enemies.iter().any(|enemy| enemy.walker.place == self.duck.place) {
            step.end = step.end.or(Some(End::Died));
        }
    }

    fn move_enemies(&mut self, now: u32, random: &mut Random) {
        let (slow, fast) = (self.time(2000, 100, 1000), self.time(1000, 50, 500));
        let Self { cells, bombs, blasts, enemies, .. } = self;
        // Nobody goes into the fire of a blast as it begins.
        let burns = |place| blasts.iter().any(|blast| blast.began == now && blast.place.blast().any(|at| at == place));
        for enemy in enemies {
            let has_swallowed = enemy.swallowed > 0;
            if now.wrapping_sub(enemy.moved) <= if has_swallowed { slow } else { fast } {
                continue;
            }
            enemy.moved = now;
            let way = [Way::Up, Way::Down, Way::Left, Way::Right][random.below(4) as usize];
            enemy.walker.go(way, |place| {
                if has_swallowed {
                    cell_at(cells, place) != Cell::Wall
                } else {
                    is_free(cells, bombs, place) && !burns(place)
                }
            });
        }
    }

    /// Two that meet are one from then on.
    fn swallow(&mut self) {
        let mut at = 0;
        while at < self.enemies.len() {
            let mut other = at + 1;
            while other < self.enemies.len() {
                if self.enemies[at].walker.place == self.enemies[other].walker.place {
                    self.enemies[other].swallowed += 1;
                    self.enemies.remove(at);
                }
                other += 1;
            }
            at += 1;
        }
    }
}
