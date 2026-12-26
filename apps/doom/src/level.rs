// SPDX-License-Identifier: GPL-3.0-only

//! The levels, made for Oxiflipper. Momentum's app has one, after the first of Wolfenstein 3D, in which no door is
//! drawn and nothing ends.

use crate::math::{Angle, Point, QUARTER};

/// No level is wider or higher.
pub const MOST_CELLS: usize = 32;
pub const MOST_FOES: usize = 16;
pub const MOST_ITEMS: usize = 8;
pub const MOST_DOORS: usize = 12;

/// `#` is wall, `.` floor, `D` a door, `L` one that takes a key, `X` the way out, `P` where the person starts, `E` a foe,
/// `M` a medikit and `K` a key.
pub struct Level {
    pub rows: &'static [&'static str],
    /// Where the person looks at first.
    pub looks: Angle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell {
    Floor,
    Wall,
    Door,
    Exit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    Person,
    Foe,
    Medikit,
    Key,
    Door { is_locked: bool },
}

impl Level {
    /// Outside of it all is wall.
    pub fn at(&self, x: i32, y: i32) -> Cell {
        let row = usize::try_from(y).ok().and_then(|y| self.rows.get(y));
        let letter = row.zip(usize::try_from(x).ok()).and_then(|(row, x)| row.as_bytes().get(x));
        match letter {
            None | Some(b'#') => Cell::Wall,
            Some(b'D' | b'L') => Cell::Door,
            Some(b'X') => Cell::Exit,
            Some(_) => Cell::Floor,
        }
    }

    pub fn is_floor(&self, at: Point) -> bool {
        let (x, y) = at.cell();
        self.at(x, y) == Cell::Floor
    }

    /// Row by row.
    pub fn starts(&self) -> impl Iterator<Item = (usize, usize, Start)> {
        self.rows.iter().enumerate().flat_map(|(y, row)| {
            row.bytes().enumerate().filter_map(move |(x, letter)| {
                let start = match letter {
                    b'P' => Start::Person,
                    b'E' => Start::Foe,
                    b'M' => Start::Medikit,
                    b'K' => Start::Key,
                    b'D' => Start::Door { is_locked: false },
                    b'L' => Start::Door { is_locked: true },
                    _ => return None,
                };
                Some((x, y, start))
            })
        })
    }
}

pub const LEVELS: [Level; 3] = [
    Level {
        rows: &[
            "########################",
            "#.....###.......########",
            "#.P...###.......###...##",
            "#.....D.D...E...D.E.M.##",
            "#.....###.......###...##",
            "###L#####.......########",
            "###.########D###########",
            "#.....######.###########",
            "#.E...######.....#######",
            "#.....##########.#######",
            "###X##.......###.#######",
            "######.......D...#######",
            "######..E....###########",
            "######.......###########",
            "######.K...E.###########",
            "########################",
        ],
        looks: 0,
    },
    Level {
        rows: &[
            "##############################",
            "#######.......################",
            "#######..E.E..######......####",
            "#######.......D.....E..M..####",
            "#######.......######......####",
            "##########D#########...E..####",
            "##########.###########D#######",
            "##########.###########.#######",
            "####...........#######.#######",
            "####.E.........#####.....#####",
            "####...........#####.E.K.#####",
            "####.........E.D...D.....#####",
            "####...........#####.....#####",
            "####L#####D###################",
            "####.####...##################",
            "#.....###.P.##################",
            "#.E...###...##################",
            "#.....########################",
            "#...E.D..E.M.#################",
            "#.....#......#################",
            "#######......X################",
            "##############################",
        ],
        looks: 3 * QUARTER,
    },
    Level {
        rows: &[
            "################################",
            "#.......########################",
            "#.E...E.####...........#########",
            "#.......D..D...E...E...#########",
            "#...K...####...........##....K.#",
            "#.......####....M......L..E....#",
            "####D#######...........##......#",
            "####.############D########D#####",
            "####.############.########.#####",
            "#......M#####.......######.#####",
            "#..E....#####.......###.......##",
            "#.......D...D..P....###.E...E.##",
            "#....E..#####.......###.......##",
            "#.......#####.......###.......##",
            "##########################L#####",
            "##########################.#####",
            "##########.........#####.....###",
            "##########.E.....M.#####.E...###",
            "##########.........D.........###",
            "##########....E....#####...E.###",
            "##########.........#####.....###",
            "##############D#################",
            "##############.#################",
            "###########.......##############",
            "###########..E.E..##############",
            "###########.......##############",
            "##############X#################",
            "################################",
        ],
        looks: 3 * QUARTER,
    },
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// Goes through every order in which the locked doors can be opened. Wherever that leads, the way out is still
    /// there, or a key for one more door is.
    #[test]
    fn nobody_is_ever_locked_in() {
        for (number, level) in LEVELS.iter().enumerate() {
            let starts: Vec<_> = level.starts().collect();
            let count = |wanted: fn(&Start) -> bool| starts.iter().filter(|(_, _, start)| wanted(start)).count();
            let wide = level.rows[0].len();
            assert!(wide <= MOST_CELLS && level.rows.len() <= MOST_CELLS);
            assert!(level.rows.iter().all(|row| row.len() == wide));
            assert!(count(|start| *start == Start::Foe) <= MOST_FOES);
            assert!(count(|start| matches!(start, Start::Medikit | Start::Key)) <= MOST_ITEMS);
            assert!(count(|start| matches!(start, Start::Door { .. })) <= MOST_DOORS);

            let what = |place: (usize, usize)| {
                starts.iter().find(|start| (start.0, start.1) == place).map(|(_, _, start)| *start)
            };
            let person = starts.iter().find(|(_, _, start)| *start == Start::Person).expect("a person");
            let mut known = vec![BTreeSet::new()];
            let mut next = 0;
            while let Some(opened) = known.get(next).cloned() {
                next += 1;
                let mut places = vec![(person.0, person.1)];
                let (mut at, mut keys, mut locked, mut is_out) = (0, 0, Vec::new(), false);
                while let Some(&(x, y)) = places.get(at) {
                    at += 1;
                    match what((x, y)) {
                        Some(Start::Key) => keys += 1,
                        Some(Start::Door { is_locked: true }) if !opened.contains(&(x, y)) => {
                            locked.push((x, y));
                            continue;
                        }
                        _ => {}
                    }
                    for (x, y) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                        match level.at(x as i32, y as i32) {
                            Cell::Wall => {}
                            Cell::Exit => is_out = true,
                            _ if places.contains(&(x, y)) => {}
                            _ => places.push((x, y)),
                        }
                    }
                }
                let has_key = keys > opened.len();
                assert!(is_out || has_key && !locked.is_empty(), "level {}: stuck with {opened:?}", number + 1);
                for door in locked.into_iter().filter(|_| has_key) {
                    let more: BTreeSet<_> = opened.iter().copied().chain([door]).collect();
                    if !known.contains(&more) {
                        known.push(more);
                    }
                }
            }
        }
    }
}
