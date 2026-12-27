// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Touch};

use crate::Grid;

/// The picture, and the pencil over one of its cells.
#[derive(Clone, Debug)]
pub struct Board {
    pub grid: Grid,
    pub x: i32,
    pub y: i32,
    /// Wherever it goes it leaves a line.
    pub is_down: bool,
    /// What it leaves is clear.
    pub erases: bool,
}

/// What a touch did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Did {
    Nothing,
    Moved,
    Dot,
    Lowered,
    Lifted,
}

impl Board {
    /// The pencil begins in the middle, where the person looks.
    pub const fn new(grid: Grid) -> Self {
        let (x, y) = (grid.columns() / 2, grid.rows() / 2);
        Self { grid, x, y, is_down: false, erases: false }
    }

    /// Another picture under the same pencil, which is up. Gives the one that was there.
    pub fn put(&mut self, grid: Grid) -> Grid {
        let old = core::mem::replace(&mut self.grid, grid);
        self.is_down = false;
        self.go(0, 0);
        old
    }

    /// Whether this touch begins something on the picture, which the person may want to undo.
    pub const fn begins(&self, touch: Touch) -> bool {
        !self.is_down && matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok))
    }

    pub fn touch(&mut self, touch: Touch) -> Did {
        match touch {
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) if self.is_down => {
                self.is_down = false;
                Did::Lifted
            }
            Touch::Press(Key::Ok) => {
                self.grid.set(self.x, self.y, !self.grid.is_dark(self.x, self.y));
                Did::Dot
            }
            Touch::Hold(Key::Ok) => {
                self.is_down = true;
                self.go(0, 0);
                Did::Lowered
            }
            Touch::Press(key) | Touch::Repeat(key) => {
                let has_moved = match key {
                    Key::Up => self.go(0, -1),
                    Key::Down => self.go(0, 1),
                    Key::Left => self.go(-1, 0),
                    Key::Right => self.go(1, 0),
                    Key::Ok | Key::Back => false,
                };
                if has_moved { Did::Moved } else { Did::Nothing }
            }
            Touch::Hold(_) | Touch::Release(_) | Touch::Letter(_) => Did::Nothing,
        }
    }

    /// Goes this far, stays in the picture, and says whether it is somewhere else now.
    fn go(&mut self, x: i32, y: i32) -> bool {
        let before = (self.x, self.y);
        self.x = (self.x + x).clamp(0, self.grid.columns() - 1);
        self.y = (self.y + y).clamp(0, self.grid.rows() - 1);
        if self.is_down {
            self.grid.set(self.x, self.y, !self.erases);
        }
        before != (self.x, self.y)
    }
}
