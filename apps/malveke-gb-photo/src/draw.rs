// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use crate::{
    photo::{HEIGHT, Photo, WIDTH},
    words::Words,
};

const BEFORE: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
const AFTER: Drawing = drawing!("#.." "##." "###" "##." "#..");
const DOWN: Drawing = drawing!("#####" ".###." "..#..");

/// How far a step of Up and Down goes over a picture that is larger than the display.
const STEP: usize = 8;
/// The picture at half its size.
const HALF: (i32, i32) = (WIDTH as i32 / 2, HEIGHT as i32 / 2);
/// Which dots of a half picture get dark first.
const MIX: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

pub struct Shown<'a> {
    pub photo: &'a Photo,
    /// From 1.
    pub number: usize,
    pub count: usize,
    pub is_deleted: bool,
    pub is_saved: bool,
    /// None is the whole picture, at half its size.
    pub step: Option<usize>,
    pub words: &'a Words,
}

/// How many steps there are from one end of the picture to the other.
pub const fn steps(is_portrait: bool) -> usize {
    if is_portrait { (WIDTH - 64) / STEP } else { (HEIGHT - 64) / STEP }
}

impl Shown<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        match (self.step, canvas.is_portrait()) {
            (None, false) => self.draw_half_wide(canvas),
            (None, true) => self.draw_half_tall(canvas),
            (Some(step), false) => self.draw_wide(step.min(steps(false)) * STEP, canvas),
            (Some(step), true) => self.draw_tall(step.min(steps(true)) * STEP, canvas),
        }
    }

    fn count(&self) -> Line {
        Line::from_format(format_args!("{}/{}", self.number, self.count))
    }

    /// What there is to say of the picture. That it was saved is newer.
    fn state(&self) -> &str {
        if self.is_saved {
            self.words.saved
        } else if self.is_deleted {
            self.words.deleted
        } else {
            ""
        }
    }

    fn draw_half_wide(&self, canvas: &mut Canvas<'_>) {
        self.draw_half(2, 3, canvas);
        let middle = (HALF.0 + 4 + canvas.width()) / 2;
        self.write_count(middle, 5, canvas);
        canvas.write(self.state(), middle, 21, Align::Center, Weight::Regular);
        write_larger(middle, 38, canvas);
        canvas.write(self.words.ok_saves, middle, 51, Align::Center, Weight::Regular);
    }

    fn draw_half_tall(&self, canvas: &mut Canvas<'_>) {
        let middle = canvas.width() / 2;
        self.write_count(middle, 2, canvas);
        self.draw_half(0, 15, canvas);
        canvas.write(self.state(), middle, 78, Align::Center, Weight::Regular);
        write_larger(middle, 100, canvas);
        canvas.write(self.words.ok_saves, middle, 115, Align::Center, Weight::Regular);
    }

    /// Between the arrows that go to the others.
    fn write_count(&self, middle: i32, y: i32, canvas: &mut Canvas<'_>) {
        let count = self.count();
        let half = Weight::Bold.width(count.as_str()) / 2 + 4;
        canvas.write(count.as_str(), middle, y, Align::Center, Weight::Bold);
        if self.count > 1 {
            canvas.draw(&BEFORE, middle - half - 3, y + 2);
            canvas.draw(&AFTER, middle + half, y + 2);
        }
    }

    fn draw_half(&self, x: i32, y: i32, canvas: &mut Canvas<'_>) {
        for (row, line) in (0..HALF.1).zip(0..) {
            for (column, dot) in (0..HALF.0).zip(0..) {
                let of = |right: usize, down: usize| self.photo.shade(2 * dot + right, 2 * line + down);
                // From 0 to 12, against what 16 dots share.
                let shades = of(0, 0) + of(1, 0) + of(0, 1) + of(1, 1);
                if u32::from(shades) * 4 > u32::from(MIX[line % 4][dot % 4]) * 3 + 1 {
                    canvas.dot(x + column, y + row, Ink::Dark);
                }
            }
        }
    }

    /// As in Momentum: the two darker shades are dark. The camera has mixed its shades already.
    fn draw_whole(&self, from_x: usize, from_y: usize, canvas: &mut Canvas<'_>) {
        for (y, line) in (0..canvas.height()).zip(from_y..HEIGHT) {
            for (x, dot) in (0..canvas.width()).zip(from_x..WIDTH) {
                if self.photo.shade(dot, line) >= 2 {
                    canvas.dot(x, y, Ink::Dark);
                }
            }
        }
    }

    fn draw_wide(&self, from: usize, canvas: &mut Canvas<'_>) {
        self.draw_whole(0, from, canvas);
        let state = self.state();
        let gap = if state.is_empty() { "" } else { " " };
        let text = Line::from_format(format_args!("{}{gap}{state}", self.count().as_str()));
        let (width, y) = (Weight::Regular.width(text.as_str()) + 4, canvas.height() - LINE);
        canvas.fill(Area::new(0, y - 1, width + 1, LINE + 1), Ink::Clear);
        canvas.write(text.as_str(), 2, y, Align::Left, Weight::Regular);
    }

    fn draw_tall(&self, from: usize, canvas: &mut Canvas<'_>) {
        self.draw_whole(from, 0, canvas);
        let y = HEIGHT as i32 + 4;
        canvas.write(self.count().as_str(), 0, y, Align::Left, Weight::Regular);
        canvas.write(self.state(), canvas.width(), y, Align::Right, Weight::Regular);
    }
}

/// Down shows every dot of the camera.
fn write_larger(middle: i32, y: i32, canvas: &mut Canvas<'_>) {
    const TEXT: &str = "1:1";
    let width = Weight::Regular.width(TEXT);
    canvas.draw(&DOWN, middle - (width + 8) / 2, y + 3);
    canvas.write(TEXT, middle - (width + 8) / 2 + 8, y, Align::Left, Weight::Regular);
}
