// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{HEIGHT, Turn, WIDTH};

/// Which way a picture was begun. It keeps that when the person turns the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Wide,
    Tall,
}

impl Shape {
    pub const fn of(turn: Turn) -> Self {
        if matches!(turn, Turn::Portrait) { Self::Tall } else { Self::Wide }
    }

    /// The whole display, in dots.
    pub const fn size(self) -> (i32, i32) {
        match self {
            Self::Wide => (WIDTH as i32, HEIGHT as i32),
            Self::Tall => (HEIGHT as i32, WIDTH as i32),
        }
    }
}

/// A picture made of cells, each dark or clear.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Grid {
    /// How many dots wide and high each cell is.
    cell: i32,
    shape: Shape,
    /// Row by row.
    bits: [u8; Self::ROOM],
}

impl Grid {
    const SMALLEST: usize = 2;
    /// For the smallest cells that there are.
    const ROOM: usize = WIDTH * HEIGHT / (Self::SMALLEST * Self::SMALLEST) / 8;

    pub const fn new(cell: i32, shape: Shape) -> Self {
        assert!(cell >= Self::SMALLEST as i32, "there is no room for so many cells");
        Self { cell, shape, bits: [0; _] }
    }

    pub const fn cell(&self) -> i32 {
        self.cell
    }

    pub const fn shape(&self) -> Shape {
        self.shape
    }

    pub const fn columns(&self) -> i32 {
        self.shape.size().0 / self.cell
    }

    pub const fn rows(&self) -> i32 {
        self.shape.size().1 / self.cell
    }

    pub fn is_empty(&self) -> bool {
        self.bits.iter().all(|bits| *bits == 0)
    }

    /// Every cell, by its column and its row.
    pub fn cells(&self) -> impl Iterator<Item = (i32, i32)> + use<> {
        let columns = self.columns();
        (0..self.rows()).flat_map(move |y| (0..columns).map(move |x| (x, y)))
    }

    /// The byte and the bit of a cell. Outside of the picture there is none.
    fn place(&self, x: i32, y: i32) -> Option<(usize, u8)> {
        let is_inside = (0..self.columns()).contains(&x) && (0..self.rows()).contains(&y);
        let at = (y * self.columns() + x) as usize;
        is_inside.then_some((at / 8, 0x80 >> (at % 8)))
    }

    pub fn is_dark(&self, x: i32, y: i32) -> bool {
        self.place(x, y).is_some_and(|(byte, bit)| self.bits[byte] & bit != 0)
    }

    pub fn set(&mut self, x: i32, y: i32, is_dark: bool) {
        if let Some((byte, bit)) = self.place(x, y) {
            if is_dark {
                self.bits[byte] |= bit;
            } else {
                self.bits[byte] &= !bit;
            }
        }
    }
}
