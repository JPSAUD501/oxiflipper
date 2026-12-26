// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, ROW, Weight, drawing};

pub const LEFT: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
pub const RIGHT: Drawing = drawing!("#.." "##." "###" "##." "#..");
pub const UP: Drawing = drawing!("..#.." ".###." "#####");
pub const DOWN: Drawing = drawing!("#####" ".###." "..#..");
const OK: Drawing = drawing!(".###." "#####" "#####" "#####" ".###.");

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
        let mark = |canvas: &mut Canvas<'_>, drawing: &Drawing, words: &str, x: i32, y: i32| {
            canvas.draw(drawing, x, y + 2 + (7 - drawing.height()) / 2);
            canvas.write(words, x + drawing.width() + 3, y + 2, Align::Left, Weight::Regular);
        };
        let wide = |drawing: &Drawing, words: &str| drawing.width() + 3 + Weight::Regular.width(words);
        let ok = area.take_bottom(ROW);
        let ok_x = if is_portrait { (width - wide(&OK, self.ok)) / 2 } else { width - 2 - wide(&OK, self.ok) };
        mark(canvas, &OK, self.ok, ok_x, ok.y);
        if !self.down.is_empty() {
            let (x, y) =
                if is_portrait { ((width - wide(&DOWN, self.down)) / 2, area.take_bottom(ROW).y) } else { (2, ok.y) };
            mark(canvas, &DOWN, self.down, x, y);
        }
        let rule = area.take_bottom(1);
        canvas.rule(rule.y);
        area
    }
}

/// Writes a value between the arrows of the two keys that change it, around this place.
pub fn beside(canvas: &mut Canvas<'_>, arrows: [&Drawing; 2], value: &str, middle: i32, y: i32, weight: Weight) {
    let width = weight.width(value);
    let left = middle - width / 2;
    let row = |drawing: &Drawing| y + (7 - drawing.height()) / 2;
    canvas.write(value, left, y, Align::Left, weight);
    canvas.draw(arrows[0], left - 4 - arrows[0].width(), row(arrows[0]));
    canvas.draw(arrows[1], left + width + 4, row(arrows[1]));
}
