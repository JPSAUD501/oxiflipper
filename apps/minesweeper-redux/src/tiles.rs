// SPDX-License-Identifier: GPL-3.0-only

use core::{
    iter,
    ops::{BitAnd, BitOr, Not},
};

/// The most tiles on a side.
pub const MOST: usize = 32;

/// Where a tile is, from the top left.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct At {
    pub x: u8,
    pub y: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    pub width: u8,
    pub height: u8,
}

impl Size {
    pub const fn tiles(self) -> u32 {
        self.width as u32 * self.height as u32
    }

    pub fn all(self) -> Tiles {
        let row = u32::MAX >> (MOST as u32 - u32::from(self.width));
        let mut all = Tiles::NONE;
        all.0[..usize::from(self.height)].fill(row);
        all
    }

    pub fn corners(self) -> Tiles {
        let (right, bottom) = (self.width - 1, self.height - 1);
        [(0, 0), (right, 0), (0, bottom), (right, bottom)].into_iter().map(|(x, y)| At { x, y }).collect()
    }
}

/// Some of the tiles of a field: one number for each row, with the tile at the left in its lowest bit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tiles(pub [u32; MOST]);

impl Tiles {
    pub const NONE: Self = Self([0; MOST]);

    pub fn one(at: At) -> Self {
        iter::once(at).collect()
    }

    pub const fn has(&self, at: At) -> bool {
        self.0[at.y as usize] >> at.x & 1 == 1
    }

    pub fn flip(&mut self, at: At) {
        self.0[usize::from(at.y)] ^= 1 << at.x;
    }

    pub fn count(&self) -> u32 {
        self.0.iter().map(|row| row.count_ones()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.0 == [0; MOST]
    }

    /// These and all that touch them. Some of those may be outside of the field.
    pub fn spread(&self) -> Self {
        let wide = |y: usize| self.0.get(y).map_or(0, |row| row | row << 1 | row >> 1);
        Self(core::array::from_fn(|y| wide(y) | wide(y + 1) | y.checked_sub(1).map_or(0, wide)))
    }

    /// How many of them are at this place and around it.
    pub fn around(&self, at: At) -> u32 {
        let y = usize::from(at.y);
        let three = |row: u32| (u64::from(row) << 1 >> at.x) as u32 & 7;
        let above = y.checked_sub(1).map_or(0, |y| three(self.0[y]));
        let under = self.0.get(y + 1).map_or(0, |row| three(*row));
        (above << 6 | three(self.0[y]) << 3 | under).count_ones()
    }

    pub fn each(self) -> impl Iterator<Item = At> {
        (0_u8..).zip(self.0).flat_map(|(y, mut row)| {
            iter::from_fn(move || {
                let x = row.trailing_zeros();
                row &= row.wrapping_sub(1);
                (x < u32::BITS).then_some(At { x: x as u8, y })
            })
        })
    }
}

impl FromIterator<At> for Tiles {
    fn from_iter<T: IntoIterator<Item = At>>(places: T) -> Self {
        let mut tiles = Self::NONE;
        for at in places {
            tiles.0[usize::from(at.y)] |= 1 << at.x;
        }
        tiles
    }
}

impl BitAnd for Tiles {
    type Output = Self;

    fn bitand(self, other: Self) -> Self {
        Self(core::array::from_fn(|y| self.0[y] & other.0[y]))
    }
}

impl BitOr for Tiles {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(core::array::from_fn(|y| self.0[y] | other.0[y]))
    }
}

impl Not for Tiles {
    type Output = Self;

    fn not(self) -> Self {
        Self(self.0.map(|row| !row))
    }
}
