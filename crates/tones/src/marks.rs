// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Key, ROW, Weight};

/// The strip at the end of a picture, as every other screen has it: what OK does, and what Down opens.
#[derive(Clone, Copy)]
pub struct Foot<'a> {
    pub ok: &'a str,
    /// Empty when Down opens nothing.
    pub down: &'a str,
}

impl Foot<'_> {
    /// Draws it, and gives the place that is left.
    pub fn draw(self, canvas: &mut Canvas<'_>) -> Area {
        let (width, is_portrait) = (canvas.width(), canvas.is_portrait());
        let mut area = canvas.area();
        let mark = |canvas: &mut Canvas<'_>, key: Key, words: &str, x: i32, y: i32| {
            let drawing = key.mark();
            canvas.draw(drawing, x, y + 2 + (7 - drawing.height()) / 2);
            canvas.write(words, x + drawing.width() + 3, y + 2, Align::Left, Weight::Regular);
        };
        let wide = |key: Key, words: &str| key.mark().width() + 3 + Weight::Regular.width(words);
        let ok = area.take_bottom(ROW);
        let ok_x = if is_portrait { (width - wide(Key::Ok, self.ok)) / 2 } else { width - 2 - wide(Key::Ok, self.ok) };
        mark(canvas, Key::Ok, self.ok, ok_x, ok.y);
        if !self.down.is_empty() {
            let (x, y) = if is_portrait {
                ((width - wide(Key::Down, self.down)) / 2, area.take_bottom(ROW).y)
            } else {
                (2, ok.y)
            };
            mark(canvas, Key::Down, self.down, x, y);
        }
        let rule = area.take_bottom(1);
        canvas.rule(rule.y);
        area
    }
}

/// Writes a value between the marks of the two keys that change it, around this place.
pub fn beside(canvas: &mut Canvas<'_>, keys: [Key; 2], value: &str, middle: i32, y: i32, weight: Weight) {
    let width = weight.width(value);
    let left = middle - width / 2;
    let marks = keys.map(Key::mark);
    let [first, second] = marks.map(|mark| y + (7 - mark.height()) / 2);
    canvas.write(value, left, y, Align::Left, weight);
    canvas.draw(marks[0], left - 4 - marks[0].width(), first);
    canvas.draw(marks[1], left + width + 4, second);
}
