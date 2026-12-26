// SPDX-License-Identifier: GPL-3.0-only

//! The rules, with no time and no display in them.

use oxiflipper_kit::Random;

pub const SIDE: usize = 4;
pub const PLACES: usize = SIDE * SIDE;
/// 2 to this is the most that a tile can become: with two of each half before it, there is no place left.
pub const MOST: u8 = 17;

/// From the top left, row by row. A tile is the power of 2 on it, and an empty place is 0.
pub type Tiles = [u8; PLACES];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub tiles: Tiles,
    pub score: u32,
    pub moves: u32,
    /// The most points of any game, this one too.
    pub best: u32,
}

#[derive(Clone, Copy, Debug)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

impl Way {
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Up, Self::Down];

    /// The places of one row or column, from the side where the tiles go.
    fn places(self, line: usize) -> [usize; SIDE] {
        core::array::from_fn(|at| match self {
            Self::Left => line * SIDE + at,
            Self::Right => line * SIDE + SIDE - 1 - at,
            Self::Up => at * SIDE + line,
            Self::Down => (SIDE - 1 - at) * SIDE + line,
        })
    }
}

/// The tiles after they all went this way, and the points for those that became one.
pub fn shift(tiles: &Tiles, way: Way) -> (Tiles, u32) {
    let (mut after, mut points) = ([0; PLACES], 0);
    for line in 0..SIDE {
        let places = way.places(line);
        let (mut next, mut waiting) = (places.iter(), None);
        for tile in places.map(|place| tiles[place]).into_iter().filter(|tile| *tile != 0).chain([0]) {
            let done = match waiting {
                // Each one becomes another only once.
                Some(before) if before == tile && tile < MOST => {
                    points += 1 << (tile + 1);
                    waiting = None;
                    tile + 1
                }
                before => {
                    waiting = Some(tile);
                    let Some(before) = before else { continue };
                    before
                }
            };
            if let Some(place) = next.next() {
                after[*place] = done;
            }
        }
    }
    (after, points)
}

/// The tiles cannot go anywhere.
pub fn is_over(tiles: &Tiles) -> bool {
    Way::ALL.into_iter().all(|way| shift(tiles, way).0 == *tiles)
}

impl Game {
    /// Gives the place of the last tile too.
    pub fn new(best: u32, random: &mut Random) -> (Self, usize) {
        let mut game = Self { tiles: [0; PLACES], score: 0, moves: 0, best };
        game.add(random);
        let newest = game.add(random);
        (game, newest)
    }

    /// Gives the place of the new tile, or nothing when none can go this way.
    pub fn go(&mut self, way: Way, random: &mut Random) -> Option<usize> {
        let (tiles, points) = shift(&self.tiles, way);
        if tiles == self.tiles {
            return None;
        }
        self.tiles = tiles;
        self.score = self.score.saturating_add(points);
        self.moves = self.moves.saturating_add(1);
        self.best = self.best.max(self.score);
        Some(self.add(random))
    }

    /// A new tile in one of the empty places. It is a 2, and one time in ten a 4.
    fn add(&mut self, random: &mut Random) -> usize {
        let count = self.tiles.iter().filter(|tile| **tile == 0).count();
        let skip = random.below(count as u32) as usize;
        let empty = (0..PLACES).filter(|place| self.tiles[*place] == 0);
        // There is always one, because the tiles have just moved.
        let place = empty.into_iter().nth(skip).unwrap_or_default();
        self.tiles[place] = if random.below(10) == 0 { 2 } else { 1 };
        place
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The computer that asked Momentum's has a digit for each tile, and `f` is the last one.
    fn tiles(text: &str) -> Tiles {
        let digits: Vec<u8> = text.chars().map(|digit| digit.to_digit(16).expect("a digit") as u8).collect();
        digits.try_into().expect("a tile for each place")
    }

    #[test]
    fn tiles_go_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/2048").cases().iter().filter(|case| case.name() != "file") {
            let before = tiles(case.get("board"));
            for (way, name) in Way::ALL.into_iter().zip(["left", "right", "up", "down"]) {
                let (after, points) = shift(&before, way);
                let parts: Vec<&str> = case.get(name).split('/').collect();
                assert_eq!(after, tiles(parts[0]), "{} {name}", case.name());
                assert_eq!(points.to_string(), parts[1], "{} {name}", case.name());
                assert_eq!(after != before, parts[2] == "1", "{} {name}", case.name());
            }
            assert_eq!(is_over(&before), case.get("over") == "1", "{}", case.name());
        }
    }
}
