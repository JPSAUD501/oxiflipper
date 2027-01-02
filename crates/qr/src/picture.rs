// SPDX-License-Identifier: GPL-3.0-only

//! The code on the display.

use oxiflipper_design::{Area, Canvas, Ink};

use crate::Code;

/// How many dots of the code a reader wants to be clear around it.
const CLEAR: i32 = 4;

impl Code {
    /// How large each dot is where this is all the room there is.
    pub fn scale(&self, room: Area) -> i32 {
        (room.width.min(room.height) / self.side() as i32).max(1)
    }

    pub fn draw_at(&self, x: i32, y: i32, scale: i32, canvas: &mut Canvas<'_>) {
        for (row, top) in (0..self.side()).zip((y..).step_by(scale as usize)) {
            for (column, left) in (0..self.side()).zip((x..).step_by(scale as usize)) {
                if self.is_dark(column, row) {
                    canvas.fill(Area::new(left, top, scale, scale), Ink::Dark);
                }
            }
        }
        // A phone does not read it as a negative.
        let (side, clear) = (self.side() as i32 * scale, CLEAR * scale);
        canvas.part(Area::new(x - clear, y - clear, side + 2 * clear, side + 2 * clear)).keep();
    }

    /// As large as the display lets it be: in the middle of one that lies down, and in the square at the top of one that
    /// stands. There is room under it for what it is called and what it says, which are the title and the note of the
    /// [`View`](oxiflipper_design::View).
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let mut area = canvas.area();
        if canvas.is_portrait() {
            area = area.take_top(area.width);
        }
        let scale = self.scale(area);
        let side = scale * self.side() as i32;
        let place = area.center(side, side);
        self.draw_at(place.x, place.y, scale, canvas);
    }
}
