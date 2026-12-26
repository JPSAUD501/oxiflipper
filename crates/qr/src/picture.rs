// SPDX-License-Identifier: GPL-3.0-only

//! The code on the display.

use oxiflipper_design::{Align, Area, Canvas, Ink, LINE, Name, Weight, wrap};

use crate::Code;

/// How many dots of the code a reader wants to be clear around it.
const CLEAR: i32 = 4;
/// The most lines under a code, so that there is air left around all of it.
const LINES: usize = 5;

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
    }

    /// As large as the display lets it be. In portrait there is room under it, for what it is called and what it says:
    /// whoever holds it out to be read sees that it is the right one. What it says is there whole, or not at all. In
    /// landscape the code is as tall as the display, and what is beside it stays clear.
    pub fn draw(&self, name: &str, says: &str, canvas: &mut Canvas<'_>) {
        let area = canvas.area();
        let scale = self.scale(area);
        let side = scale * self.side() as i32;
        let mut place = area.center(side, side);
        if !canvas.is_portrait() {
            return self.draw_at(place.x, place.y, scale, canvas);
        }
        let width = area.width - 2;
        let count = |text: &str, weight: Weight| {
            if text.is_empty() { 0 } else { wrap(text, width, weight).take(LINES + 1).count() }
        };
        let of_name = count(name, Weight::Bold).min(LINES);
        let of_words = Some(count(says, Weight::Regular)).filter(|lines| of_name + lines <= LINES).unwrap_or(0);
        let clear = CLEAR * scale;
        if of_name + of_words > 0 {
            place.y = (area.height - side - clear - (of_name + of_words) as i32 * LINE) / 2;
        }
        self.draw_at(place.x, place.y, scale, canvas);
        let mut under = Area::new(1, place.y + side + clear, width, area.height);
        for (text, lines, weight) in [(name, of_name, Weight::Bold), (says, of_words, Weight::Regular)] {
            if lines > 0 {
                canvas.write_lines(Name(text), under.take_top(lines as i32 * LINE), Align::Center, weight);
            }
        }
    }
}
