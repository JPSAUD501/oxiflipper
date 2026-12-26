// SPDX-License-Identifier: GPL-3.0-only

//! The rules, which are Momentum's: the places, the paces and what touches what. Places are the middles of things, in
//! quarters of a dot, because that is how slow the slowest enemy is. In portrait the field is on its side.

/// Quarters in a dot.
pub const DOT: i16 = 4;
pub const WIDTH: i16 = 128;
pub const HEIGHT: i16 = 64;
/// How long the start takes, in steps, and nobody moves until then.
pub const START: u32 = 15;
/// Half of the player, and of an enemy.
const HALF: i16 = 3;
/// Each point brings an enemy, up to this many. With half of them there is no way through any more.
const MOST: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
    Insane,
}

#[derive(Clone, Copy, Debug)]
struct Enemy {
    at: Place,
    /// How far it goes in a step. One of the two is zero.
    by: Place,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    On,
    Point,
    Over,
}

pub struct Game {
    pub difficulty: Difficulty,
    pub player: Place,
    pub target: Place,
    enemies: [Enemy; MOST],
    count: usize,
    pub score: u32,
    /// How many steps there were, and how many when the target came.
    pub steps: u32,
    pub target_since: u32,
}

/// Gives one of the numbers under this one.
pub type Below<'a> = &'a mut dyn FnMut(u32) -> u32;

impl Place {
    const fn dots(x: i16, y: i16) -> Self {
        Self { x: x * DOT, y: y * DOT }
    }

    /// Both ways, in quarters of a dot.
    const fn far(self, other: Self) -> (i16, i16) {
        ((self.x - other.x).abs(), (self.y - other.y).abs())
    }

    const fn kept(self) -> Self {
        /// `Ord::clamp` is not for a constant.
        const fn within(at: i16, last: i16) -> i16 {
            if at < HALF * DOT {
                HALF * DOT
            } else if at > last {
                last
            } else {
                at
            }
        }
        Self { x: within(self.x, (WIDTH - HALF) * DOT), y: within(self.y, (HEIGHT - HALF) * DOT) }
    }

    /// A place for a thing of this size, in dots, that is at least so far from another, both ways.
    fn away_from(other: Self, size: i16, far: i16, below: Below<'_>) -> Self {
        let half = (size + 1) / 2;
        let mut one = |length: i16, from: i16| loop {
            let at = (half + below((length - size) as u32) as i16) * DOT;
            if (at - from).abs() >= far * DOT {
                return at;
            }
        };
        Self { x: one(WIDTH, other.x), y: one(HEIGHT, other.y) }
    }
}

impl Difficulty {
    pub const ALL: [Self; 4] = [Self::Easy, Self::Normal, Self::Hard, Self::Insane];

    /// In quarters of a dot for each step.
    fn pace(self, below: Below<'_>) -> i16 {
        match self {
            Self::Easy => 1,
            Self::Normal => 2,
            Self::Hard => 4,
            Self::Insane => 4 + below(4) as i16,
        }
    }
}

impl Game {
    pub fn new(difficulty: Difficulty, below: Below<'_>) -> Self {
        let player = Place::dots(WIDTH / 2, HEIGHT / 2);
        let nobody = Enemy { at: Place::dots(0, 0), by: Place::dots(0, 0) };
        Self {
            difficulty,
            player,
            target: Self::new_target(player, below),
            enemies: [nobody; MOST],
            count: 0,
            score: 0,
            steps: 0,
            target_since: 0,
        }
    }

    pub fn enemies(&self) -> impl Iterator<Item = Place> + '_ {
        self.enemies[..self.count].iter().map(|enemy| enemy.at)
    }

    fn new_target(player: Place, below: Below<'_>) -> Place {
        Place::away_from(player, 3, 6, below)
    }

    /// `right` and `down` are each -1, 0 or 1.
    pub fn step(&mut self, (right, down): (i32, i32), below: Below<'_>) -> Went {
        self.steps += 1;
        if self.steps > START {
            let Place { x, y } = self.player;
            self.player = Place { x: x + right as i16 * DOT, y: y + down as i16 * DOT }.kept();
        }
        let mut is_hit = false;
        for Enemy { at, by } in &mut self.enemies[..self.count] {
            let next = Place { x: at.x + by.x, y: at.y + by.y };
            *at = next.kept();
            // It turns around where it gets to the edge, and not only where it would leave.
            if at.x == HALF * DOT || at.x == (WIDTH - HALF) * DOT {
                by.x = if at.x == HALF * DOT { by.x.abs() } else { -by.x.abs() };
            }
            if at.y == HALF * DOT || at.y == (HEIGHT - HALF) * DOT {
                by.y = if at.y == HALF * DOT { by.y.abs() } else { -by.y.abs() };
            }
            let (across, along) = at.far(self.player);
            is_hit |= across.max(along) < 2 * HALF * DOT;
        }
        // Both are half as large as the two of them together: four dots and a half.
        let (across, along) = self.target.far(self.player);
        let has_point = across.max(along) < 4 * DOT + DOT / 2;
        if has_point {
            self.score += 1;
            (self.target, self.target_since) = (Self::new_target(self.player, below), self.steps);
            self.add_enemy(below);
        }
        if is_hit {
            Went::Over
        } else if has_point {
            Went::Point
        } else {
            Went::On
        }
    }

    /// It is not near the player, and goes away from them at first.
    fn add_enemy(&mut self, below: Below<'_>) {
        let player = self.player;
        let at = Place::away_from(player, 2 * HALF, 3 * 2 * HALF, below);
        let is_across = below(4) >= 2;
        let pace = self.difficulty.pace(below);
        let by = if is_across {
            Place { x: if at.x > player.x { pace } else { -pace }, y: 0 }
        } else {
            Place { x: 0, y: if at.y > player.y { pace } else { -pace } }
        };
        if let Some(place) = self.enemies.get_mut(self.count) {
            *place = Enemy { at, by };
            self.count += 1;
        }
    }
}
