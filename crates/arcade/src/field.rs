// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, Weight};

/// The size of the field, in dots. A game goes along it, and the person moves across it.
pub const ALONG: i32 = 116;
pub const ACROSS: i32 = 52;

/// Where the field is on the display, in both ways to hold it.
const LEFT: i32 = 6;
const TOP: i32 = 11;

/// The place of a game. Along goes to the right in landscape and up in portrait, so the same game fills the display in
/// both, and goes on when the device is turned in the middle of it.
pub struct Field<'a, 'f> {
    canvas: &'a mut Canvas<'f>,
}

impl<'a, 'f> Field<'a, 'f> {
    pub(crate) fn new(canvas: &'a mut Canvas<'f>) -> Self {
        let (width, height) = if canvas.is_portrait() { (ACROSS, ALONG) } else { (ALONG, ACROSS) };
        canvas.outline(Area::new(LEFT - 1, TOP - 1, width + 2, height + 2));
        Self { canvas }
    }

    pub fn dot(&mut self, along: i32, across: i32) {
        self.block(along, across, 1, 1);
    }

    /// Dark from here on, for so much along the field and so much across it. What is outside is left out.
    pub fn block(&mut self, along: i32, across: i32, length: i32, breadth: i32) {
        let (from, to) = (along.max(0), (along + length).min(ALONG));
        let (near, far) = (across.max(0), (across + breadth).min(ACROSS));
        let area = if self.canvas.is_portrait() {
            Area::new(LEFT + near, TOP + ALONG - to, far - near, to - from)
        } else {
            Area::new(LEFT + from, TOP + near, to - from, far - near)
        };
        self.canvas.fill(area, Ink::Dark);
    }

    /// A picture that looks along the field to its right side. It turns with the field.
    pub fn draw(&mut self, drawing: &Drawing, along: i32, across: i32) {
        for (x, y) in drawing.dots() {
            self.dot(along + x, across + y);
        }
    }

    /// The same, with its feet on the other side.
    pub fn draw_over(&mut self, drawing: &Drawing, along: i32, across: i32) {
        for (x, y) in drawing.dots() {
            self.dot(along + x, across + drawing.height() - 1 - y);
        }
    }
}

/// Over the field: how much there is, and a square for each mistake that is left.
pub(crate) fn draw_top(score: &str, left: u8, canvas: &mut Canvas<'_>) {
    canvas.write(score, LEFT, 0, Align::Left, Weight::Bold);
    for at in 0..i32::from(left) {
        canvas.fill(Area::new(canvas.width() - LEFT - 5 - 7 * at, 2, 5, 5), Ink::Dark);
    }
}
