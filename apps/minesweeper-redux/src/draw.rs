// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, Line, Weight, drawing};
use oxiflipper_kit::{Mark, draw_key};

use crate::{
    field::Field,
    tiles::{At, Size},
    words::Words,
};

const DIGITS: [Drawing; 8] = [
    drawing!(".#." "##." ".#." ".#." "###"),
    drawing!("##." "..#" ".#." "#.." "###"),
    drawing!("##." "..#" ".#." "..#" "##."),
    drawing!("#.#" "#.#" "###" "..#" "..#"),
    drawing!("###" "#.." "##." "..#" "##."),
    drawing!(".##" "#.." "###" "#.#" "###"),
    drawing!("###" "..#" ".#." ".#." ".#."),
    drawing!("###" "#.#" "###" "#.#" "###"),
];
const FLAG: Drawing = drawing!(".##." ".###" ".##." ".#.." ".#.." "###.");
const MINE: Drawing = drawing!("#.##.#" ".####." "##.###" "######" ".####." "#.##.#");
const WRONG: Drawing = drawing!("#...#" ".#.#." "..#.." ".#.#." "#...#");

/// From one tile to the next. A row of dots between two belongs to neither.
const STEP: i32 = 7;
/// A tile without that row.
const TILE: i32 = STEP - 1;

/// Where a tile is on the glass. In portrait the field is turned with the device, so that a field that is whole in
/// landscape is whole there too.
fn seen(at: At, size: Size, is_portrait: bool) -> (i32, i32) {
    let (x, y) = (i32::from(at.x), i32::from(at.y));
    if is_portrait { (i32::from(size.height) - 1 - y, x) } else { (x, y) }
}

/// The tiles that a side has room for, with the cursor in their middle until the field ends.
struct Side {
    first: i32,
    count: i32,
    is_whole: bool,
}

impl Side {
    fn new(room: i32, all: u8, cursor: i32) -> Self {
        let all = i32::from(all);
        let count = all.min((room - 1) / STEP);
        Self { first: (cursor - count / 2).clamp(0, all - count), count, is_whole: count == all }
    }

    const fn dots(&self) -> i32 {
        self.count * STEP + 1
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Playing,
    /// The mines are being laid.
    Making,
    Over,
}

pub struct Look<'a> {
    pub field: &'a Field,
    pub at: At,
    pub seconds: u32,
    pub moment: Moment,
    pub words: &'a Words,
}

pub fn clock(seconds: u32) -> Line {
    let seconds = seconds.min(99 * 60 + 59);
    Line::from_format(format_args!("{}:{:02}", seconds / 60, seconds % 60))
}

impl Look<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let (size, is_portrait) = (self.field.plan.size, canvas.is_portrait());
        let cursor = seen(self.at, size, is_portrait);
        let (wide, tall) = if is_portrait { (size.height, size.width) } else { (size.width, size.height) };
        let mut area = canvas.area();
        // The words end on the row over the first tiles.
        let head = area.take_top(if is_portrait { 15 } else { 7 });
        let (across, down) = (Side::new(area.width, wide, cursor.0), Side::new(area.height, tall, cursor.1));
        // Where one is in a field that has more than what is in sight.
        let place = (!across.is_whole || !down.is_whole)
            .then(|| Line::from_format(format_args!("X{} Y{}", cursor.0 + 1, cursor.1 + 1)));
        self.write(place, &mut canvas.part(head));

        let area = area.center(across.dots(), down.dots());
        for at in size.all().each() {
            let (x, y) = seen(at, size, is_portrait);
            let (column, row) = (x - across.first, y - down.first);
            if (0..across.count).contains(&column) && (0..down.count).contains(&row) {
                self.tile(at, area.x + column * STEP, area.y + row * STEP, canvas);
            }
        }
    }

    fn write(&self, place: Option<Line>, canvas: &mut Canvas<'_>) {
        let (middle, right, words) = (canvas.width() / 2, canvas.width() - 1, self.words);
        let time = clock(self.seconds);
        let note = match self.moment {
            Moment::Over => Line::default(),
            Moment::Making => Line::from_format(format_args!("{}", words.makes)),
            Moment::Playing => place.unwrap_or_default(),
        };
        let is_over = self.moment == Moment::Over;
        let result = if self.field.is_lost() { words.has_lost } else { words.has_won };
        let line = if canvas.is_portrait() { 8 } else { 0 };
        // Between what is on both sides of it.
        let shift = if is_over && !canvas.is_portrait() {
            (Weight::Bold.width(result) - Weight::Regular.width(time.as_str())) / 2
        } else {
            0
        };
        canvas.write(note.as_str(), middle, line, Align::Center, Weight::Regular);
        if is_over {
            draw_key(canvas, (Mark::Ok, words.ok), middle + shift, line, Align::Center);
        }
        if is_over && canvas.is_portrait() {
            return canvas.write(result, middle, 0, Align::Center, Weight::Bold);
        }
        canvas.write(time.as_str(), right, 0, Align::Right, Weight::Regular);
        if is_over {
            canvas.write(result, 1, 0, Align::Left, Weight::Bold);
        } else {
            canvas.draw(&FLAG, 0, 0);
            let flags = Line::from_format(format_args!("{}", self.field.flags_left()));
            canvas.write(flags.as_str(), 7, 0, Align::Left, Weight::Regular);
        }
    }

    /// `x` and `y` are on the row of dots before the tile.
    fn tile(&self, at: At, x: i32, y: i32, canvas: &mut Canvas<'_>) {
        let field = self.field;
        let (frame, inside) = (Area::new(x, y, STEP + 1, STEP + 1), Area::new(x + 1, y + 1, TILE, TILE));
        let (is_open, has_flag, has_mine) = (field.open.has(at), field.flags.has(at), field.mines.has(at));
        let is_over = self.moment == Moment::Over;
        let mut is_solid = false;
        match (is_open, has_flag) {
            (true, _) if has_mine => {
                canvas.draw(&MINE, inside.x, inside.y);
                canvas.fill(frame, Ink::Flip);
            }
            (true, _) => {
                if let Some(digit) = (field.number(at) as usize).checked_sub(1).and_then(|at| DIGITS.get(at)) {
                    canvas.draw(digit, x + 3, y + 2);
                }
            }
            (false, true) if is_over && !has_mine => canvas.draw(&WRONG, x + 1, y + 1),
            (false, true) => {
                canvas.draw(&FLAG, x + 2, y + 1);
                is_solid = true;
            }
            (false, false) if is_over && has_mine => canvas.draw(&MINE, inside.x, inside.y),
            (false, false) => {
                let dots = (0..TILE).flat_map(|down| (0..TILE).map(move |right| (right, down)));
                for (right, down) in dots.filter(|(right, down)| (right + down) % 2 == 0) {
                    canvas.dot(inside.x + right, inside.y + down, Ink::Dark);
                }
                is_solid = true;
            }
        }
        if at == self.at {
            // What is still covered is dark under the cursor, and what is open has a frame around it.
            match (is_solid, has_flag) {
                (true, true) => canvas.fill(frame, Ink::Flip),
                (true, false) => canvas.fill(frame, Ink::Dark),
                (false, _) => canvas.outline(frame),
            }
        }
    }
}
