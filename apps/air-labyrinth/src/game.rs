// SPDX-License-Identifier: GPL-3.0-only

//! The ball in its maze. The paces are Momentum's. There a ball that touches a wall stands still, and here it goes on
//! along it, as its author meant to do. There it can also never get out, and here that is the point.

use crate::maze::Maze;

/// The middle of the ball stays in here, and at the left or the right end it is out.
const LEFT: i32 = 3;
const RIGHT: i32 = 126;
const TOP: i32 = 2;
const FOOT: i32 = 62;

/// In tenths of a dot for each step. The ball goes one dot when it has ten, and then begins again from none.
const DOT: i32 = 10;
const BY_ARROW: i32 = 8;
const BY_TILT: (i32, i32) = (10, 7);

pub struct Game {
    pub number: u32,
    pub maze: Maze,
    /// The first dot after its middle. It has four dots each way.
    pub x: i32,
    pub y: i32,
    push: (i32, i32),
    /// It is at a wall, across and down, so that going on against it is not another hit.
    is_against: (bool, bool),
    pub bumps: u32,
    pub steps: u32,
}

/// Which way to go, to the right and down: each is -1, 0 or 1.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Ways {
    pub arrows: (i32, i32),
    pub tilt: (i32, i32),
}

impl Game {
    pub fn new(number: u32) -> Self {
        let (maze, (x, y)) = Maze::number(number);
        Self { number, maze, x, y, push: (0, 0), is_against: (false, false), bumps: 0, steps: 0 }
    }

    /// In portrait the maze is on its side: its right is the foot of the picture. Then it is as large as in landscape,
    /// and the ball stays in its place when the person turns the device.
    ///
    /// Whether it is out now.
    pub fn step(&mut self, ways: Ways, is_portrait: bool) -> bool {
        self.steps += 1;
        let across = ways.arrows.0 * BY_ARROW + ways.tilt.0 * BY_TILT.0;
        let down = ways.arrows.1 * BY_ARROW + ways.tilt.1 * BY_TILT.1;
        let (across, down) = if is_portrait { (down, across) } else { (across, down) };
        let (right, down) = (go(&mut self.push.0, across), go(&mut self.push.1, down));
        if right != 0 {
            let x = (self.x + right).clamp(LEFT, RIGHT);
            if self.is_free(x, self.y) {
                (self.x, self.is_against.0) = (x, false);
            } else {
                self.bumps += u32::from(!self.is_against.0);
                self.is_against.0 = true;
            }
        }
        if down != 0 {
            let y = (self.y + down).clamp(TOP, FOOT);
            if self.is_free(self.x, y) {
                (self.y, self.is_against.1) = (y, false);
            } else {
                self.bumps += u32::from(!self.is_against.1);
                self.is_against.1 = true;
            }
        }
        self.x == LEFT || self.x == RIGHT
    }

    fn is_free(&self, x: i32, y: i32) -> bool {
        // It is as wide as two squares of a wall, so with these none is missed.
        [-2, 0, 1].iter().all(|down| [-2, 0, 1].iter().all(|across| !self.maze.is_wall(x + across, y + down)))
    }
}

/// How many dots it goes now: -1, 0 or 1.
fn go(push: &mut i32, more: i32) -> i32 {
    *push += more;
    if push.abs() < DOT {
        return 0;
    }
    core::mem::take(push).signum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_maze_and_the_paces_are_those_of_momentum() {
        let golden = oxiflipper_golden::open("apps/air_labyrinth");
        let number = |text: &str| text.parse::<i32>().expect("a number");
        for case in golden.cases() {
            let mut game = Game::new(1);
            if case.find("wall").is_some() {
                let mut walls = vec![false; 128 * 64];
                for line in case.all("wall") {
                    let [x, y, width, height] = line.split(' ').map(number).collect::<Vec<_>>()[..] else {
                        panic!("{line}")
                    };
                    for y in y..y + height {
                        walls[(y * 128 + x) as usize..][..width as usize].fill(true);
                    }
                }
                let ours = (0..128 * 64).map(|at| game.maze.is_wall(at % 128, at / 128));
                assert!(ours.eq(walls));
            }
            // The arrows or the tilt, how many steps, and where the ball is then.
            for line in case.all("go") {
                let (kind, rest) = line.split_once(' ').expect("two words");
                let [across, down, steps, x, y] = rest.split(' ').map(number).collect::<Vec<_>>()[..] else {
                    panic!("{line}")
                };
                let ways = match kind {
                    "arrows" => Ways { arrows: (across, down), ..Ways::default() },
                    _ => Ways { tilt: (across, down), ..Ways::default() },
                };
                for _ in 0..steps {
                    game.step(ways, false);
                }
                assert_eq!((game.x, game.y), (x, y), "{} {line}", case.name());
            }
        }
    }

    #[test]
    fn there_is_a_way_out_of_each_maze() {
        const BESIDE: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        for number in 1..60 {
            let game = Game::new(number);
            let mut seen = vec![false; 128 * 64];
            let mut next = vec![(game.x, game.y)];
            let mut is_out = false;
            while let Some((x, y)) = next.pop() {
                let place = &mut seen[(y * 128 + x) as usize];
                if core::mem::replace(place, true) || !game.is_free(x, y) {
                    continue;
                }
                is_out |= x == RIGHT;
                let beside = BESIDE.map(|(across, down)| (x + across, y + down));
                next.extend(beside.iter().filter(|(x, y)| (LEFT..=RIGHT).contains(x) && (TOP..=FOOT).contains(y)));
            }
            assert!(game.is_free(game.x, game.y) && is_out, "{number}");
        }
    }

    #[test]
    fn a_ball_at_a_wall_goes_on_along_it_and_hits_it_once() {
        let mut game = Game::new(1);
        // Down is a wall.
        let down = Ways { arrows: (0, 1), ..Ways::default() };
        while game.bumps == 0 {
            game.step(down, false);
        }
        let (x, y) = (game.x, game.y);
        for _ in 0..20 {
            game.step(Ways { arrows: (-1, 1), ..Ways::default() }, false);
        }
        assert_eq!((game.x, game.y, game.bumps), (x - 10, y, 1));
    }
}
