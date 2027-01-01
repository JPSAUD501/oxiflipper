// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use crate::{
    Drawing,
    canvas::{Area, Canvas},
    frame::{HEIGHT, WIDTH},
    keys::Turn,
};

/// A side of the picture. A thing that is turned has its top there, and a pointed one its tip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Toward {
    Up,
    Right,
    Down,
    Left,
}

impl Toward {
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    /// Where the top of the picture is on the display as it is built.
    pub(crate) const fn of(turn: Turn) -> Self {
        match turn {
            Turn::Landscape => Self::Up,
            Turn::LeftHanded => Self::Down,
            Turn::Portrait => Self::Left,
        }
    }

    /// This side of something whose own top is toward `top`.
    pub(crate) const fn from(self, top: Self) -> Self {
        Self::ALL[(self as usize + top as usize) % 4]
    }

    /// All of the display, when the top of the picture is here.
    pub(crate) const fn whole(self) -> Area {
        match self {
            Self::Up | Self::Down => Area::new(0, 0, WIDTH as i32, HEIGHT as i32),
            Self::Right | Self::Left => Area::new(0, 0, HEIGHT as i32, WIDTH as i32),
        }
    }

    /// From a place in such a picture to the same place on the display as it is built.
    #[inline(always)]
    pub(crate) const fn on_display(self, x: i32, y: i32) -> (i32, i32) {
        const LAST: (i32, i32) = (WIDTH as i32 - 1, HEIGHT as i32 - 1);
        match self {
            Self::Up => (x, y),
            Self::Right => (LAST.0 - y, x),
            Self::Down => (LAST.0 - x, LAST.1 - y),
            Self::Left => (y, LAST.1 - x),
        }
    }

    /// The columns and the rows of the display as it is built that such a picture has here. All of it has to be in sight.
    pub(crate) fn ranges(self, area: Area) -> (Range<usize>, Range<usize>) {
        let (left, top) = (area.x as usize, area.y as usize);
        let (right, bottom) = (left + area.width as usize, top + area.height as usize);
        match self {
            Self::Up => (left..right, top..bottom),
            Self::Right => (WIDTH - bottom..WIDTH - top, left..right),
            Self::Down => (WIDTH - right..WIDTH - left, HEIGHT - bottom..HEIGHT - top),
            Self::Left => (top..bottom, HEIGHT - right..HEIGHT - left),
        }
    }

    /// An area of a picture as large as `whole`, for another picture that has its top on this side of that one.
    pub(crate) const fn turn(self, area: Area, whole: Area) -> Area {
        let Area { x, y, width, height } = area;
        let (after, below) = (whole.width.saturating_sub(area.right()), whole.height.saturating_sub(area.bottom()));
        match self {
            Self::Up => area,
            Self::Right => Area::new(y, after, height, width),
            Self::Down => Area::new(after, below, width, height),
            Self::Left => Area::new(below, x, height, width),
        }
    }
}

impl Canvas<'_> {
    /// The drawing with its top toward this side. The place is the upper left corner of what the person sees.
    pub fn draw_turned(&mut self, drawing: &Drawing<'_>, x: i32, y: i32, toward: Toward) {
        let (width, height) = match toward {
            Toward::Up | Toward::Down => (drawing.width(), drawing.height()),
            Toward::Right | Toward::Left => (drawing.height(), drawing.width()),
        };
        self.turned(Area::new(x, y, width, height), toward).draw(drawing, 0, 0);
    }
}
