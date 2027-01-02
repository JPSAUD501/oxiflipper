// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Drawing, Icon,
    canvas::{Area, Canvas},
    frame::Ink,
    message::Scale,
};

/// The place of a scene. It is counted from its middle, so a scene looks alike in a narrow place and in a wide one.
/// What leaves it is cut, and never gets to the words.
pub(super) struct Stage<'a> {
    canvas: Canvas<'a>,
    x: i32,
    y: i32,
    /// How far it goes to each side.
    pub half: i32,
}

/// Round waves around a place.
#[derive(Clone, Copy)]
pub(super) struct Waves {
    /// Where they come from.
    pub x: i32,
    pub y: i32,
    /// How far from there the first dot is, and the last one.
    pub from: i32,
    pub to: i32,
    /// Which side of it has some.
    pub sides: &'static [i32],
    /// How far they open: this many rows for eight columns.
    pub open: i32,
    pub thick: i32,
    pub apart: i32,
    /// How far they went.
    pub shift: i32,
}

/// They go around it.
pub(super) const ROUND: i32 = 1_000;
pub(super) const BOTH: &[i32] = &[-1, 1];
/// More than this is not above or under any scene.
const TALL: i32 = 16;

impl<'a> Stage<'a> {
    /// `middle` is a row of the canvas.
    pub fn new(canvas: &'a mut Canvas<'_>, place: Area, middle: i32) -> Self {
        let half = place.width / 2;
        Self { canvas: canvas.part(place), x: half, y: middle - place.y, half }
    }

    /// The same without what is under this row, or without what is over it.
    pub fn over(&mut self, row: i32) -> Stage<'_> {
        let part = Area { height: self.y + row, ..self.canvas.area() };
        Stage { canvas: self.canvas.part(part), ..*self }
    }

    pub fn under(&mut self, row: i32) -> Stage<'_> {
        let top = self.y + row;
        let part = Area { y: top, height: self.canvas.height() - top, ..self.canvas.area() };
        Stage { canvas: self.canvas.part(part), y: -row, ..*self }
    }

    pub fn fill(&mut self, x: i32, y: i32, width: i32, height: i32, ink: Ink) {
        self.canvas.fill(Area::new(self.x + x, self.y + y, width, height), ink);
    }

    pub fn dark(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.fill(x, y, width, height, Ink::Dark);
    }

    pub fn dot(&mut self, x: i32, y: i32) {
        self.canvas.dot(self.x + x, self.y + y, Ink::Dark);
    }

    /// Dark, without its corners.
    pub fn body(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.dark(x + 1, y, width - 2, height);
        self.dark(x, y + 1, width, height - 2);
    }

    /// A line around it, without its corners, with nothing in it of what is behind.
    pub fn frame(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.body(x, y, width, height);
        self.fill(x + 1, y + 1, width - 2, height - 2, Ink::Clear);
    }

    pub fn draw(&mut self, drawing: &Drawing<'_>, x: i32, y: i32) {
        self.canvas.draw(drawing, self.x + x, self.y + y);
    }

    /// At twice its size, with its middle there.
    pub fn icon(&mut self, icon: Icon, x: i32, y: i32) {
        self.canvas.draw_large(&self.canvas.icon(icon), self.x + x - Icon::SIZE, self.y + y - Icon::SIZE);
    }

    /// The same with ours, whatever theme there is: what goes on is drawn around its shape.
    pub fn own_icon(&mut self, icon: Icon, scale: Scale, x: i32, y: i32) {
        let half = scale.icon() / 2;
        scale.draw(&mut self.canvas, icon.drawing(), self.x + x - half, self.y + y - half);
    }

    pub fn disc(&mut self, x: i32, y: i32, radius: i32, ink: Ink) {
        for row in -radius..=radius {
            let mut half = 0;
            while (half + 1) * (half + 1) + row * row <= radius * (radius + 1) {
                half += 1;
            }
            self.fill(x - half, y + row, 2 * half + 1, 1, ink);
        }
    }

    pub fn circle(&mut self, x: i32, y: i32, radius: i32) {
        self.disc(x, y, radius, Ink::Dark);
        self.disc(x, y, radius - 1, Ink::Clear);
    }

    /// From one place to the other, as thick as a square of this size.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), thick: i32) {
        let (wide, high) = (to.0 - from.0, to.1 - from.1);
        let steps = wide.abs().max(high.abs()).max(1);
        let along = |from: i32, way: i32, step: i32| from + (2 * way * step + way.signum() * steps) / (2 * steps);
        for step in 0..=steps {
            self.dark(along(from.0, wide, step), along(from.1, high, step), thick, thick);
        }
    }

    pub fn waves(&mut self, waves: Waves) {
        let Waves { x, y, from, to, sides, open, thick, apart, shift } = waves;
        // What goes all around is whole or not there: no part of it is cut where the words begin.
        let room = (self.y + y).min(self.canvas.height() - 1 - self.y - y);
        let to = if open == ROUND { to.min(room) } else { to };
        // One quarter of the round, and the others are the same.
        for up in 0..=to.min(TALL) {
            // How far the dot is from there, to the nearest. Each column is one further at most.
            let mut far = up;
            for aside in 0..=to.min(self.half + x.abs()) {
                far += i32::from(aside * aside + up * up > far * (far + 1));
                if up * 8 > aside * open && open != ROUND {
                    continue;
                }
                if far < from || far > to || (far - shift).rem_euclid(apart) >= thick {
                    continue;
                }
                for side in sides {
                    self.dot(x + side * aside, y + up);
                    self.dot(x + side * aside, y - up);
                }
            }
        }
    }

    /// Leaves every second dot in this place.
    pub fn thin(&mut self, x: i32, y: i32, width: i32, height: i32) {
        for row in y..y + height {
            for column in x..x + width {
                if (column + row) % 2 == 0 {
                    self.fill(column, row, 1, 1, Ink::Clear);
                }
            }
        }
    }

    /// Presses all that is there, from `base` on `tall` rows up or down, into the first `low` of them.
    pub fn press(&mut self, base: i32, way: i32, tall: i32, low: i32) {
        // What is above or under its place is not of the scene.
        let edge = self.y + base;
        let tall = tall.min(if way < 0 { edge + 1 } else { self.canvas.height() - edge });
        let low = low.min(tall);
        for step in 0..tall {
            // It reads further away than it writes, so nothing is lost that is still needed.
            let read = if step < low { step * tall / low } else { tall };
            for x in self.x - self.half..self.x + self.half {
                let is_dark = read < tall && self.canvas.is_dark(x, self.y + base + way * read);
                let ink = if is_dark { Ink::Dark } else { Ink::Clear };
                self.canvas.dot(x, self.y + base + way * step, ink);
            }
        }
    }
}
