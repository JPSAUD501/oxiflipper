// SPDX-License-Identifier: GPL-3.0-only

//! The pictures that no piece of the design system has: the code, the PIN, the faces and the QR code.

use oxiflipper_design::{Align, Area, Canvas, Drawing, Icon, Ink, LINE, Line, Name, Weight, drawing, wrap};
use oxiflipper_qr::Code as Qr;

use crate::config::Groups;
use crate::faces;

/// OK, as every other screen has it.
const PRESS: Drawing = drawing!(".###." "#####" "#####" "#####" ".###.");
const DOWN: Drawing = drawing!("#####" ".###." "..#..");
const LEFT: Drawing = drawing!("...#" "..##" ".###" "####" ".###" "..##" "...#");
const RIGHT: Drawing = drawing!("#..." "##.." "###." "####" "###." "##.." "#...");

/// One account with its code.
pub struct Home<'a> {
    pub name: &'a str,
    /// Its place, and how many there are.
    pub place: (usize, usize),
    /// None is that its secret cannot be used, and then the words say so.
    pub code: Result<&'a str, &'a str>,
    pub face: u8,
    pub groups: Groups,
    pub under: Under<'a>,
    pub use_it: &'a str,
    pub more: &'a str,
}

pub enum Under<'a> {
    /// How many seconds are left, of how many, and what they are called.
    Time { left: u8, of: u8, unit: &'a str },
    /// The number of this code.
    Count { word: &'a str, counter: u64 },
}

/// What a key does, in the middle of these rows or at one side of them.
fn hint(canvas: &mut Canvas<'_>, mark: &Drawing, word: &str, x: i32, y: i32) {
    canvas.draw(mark, x, y + 1 + (5 - mark.height()) / 2);
    canvas.write(word, x + 8, y, Align::Left, Weight::Regular);
}

fn hint_width(word: &str) -> i32 {
    8 + Weight::Regular.width(word)
}

impl Home<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let mut area = canvas.area();
        let portrait = canvas.is_portrait();
        let (at, count) = self.place;
        let place = Line::from_format(format_args!("{}/{count}", at + 1));

        let mut title = area.inset(2, 0);
        if count > 1 {
            canvas.write(place.as_str(), title.right(), 1, Align::Right, Weight::Regular);
            title.take_right(Weight::Regular.width(place.as_str()) + 4);
        }
        // A long name gets the lines that the code leaves.
        let feet = if portrait { 2 * LINE + 3 } else { LINE };
        let code = self.code.map_or(2 * LINE, |code| faces::height(area.width, code, self.face, self.groups));
        let most = ((area.height - 2 - feet - LINE - code) / LINE).clamp(1, 4) as usize;
        let is_short = wrap(self.name, title.width, Weight::Bold).nth(1).is_none();
        let weight = if is_short { Weight::Bold } else { Weight::Regular };
        let lines = wrap(self.name, title.width, weight).take(most).count().max(1) as i32;
        title.height = area.take_top(lines * LINE).height;
        canvas.write_lines(Name(self.name), title, Align::Left, weight);
        let line = area.take_top(2);
        canvas.part(line).rule(1);

        if portrait {
            for (mark, word) in [(&DOWN, self.more), (&PRESS, self.use_it)] {
                let row = area.take_bottom(LINE);
                hint(canvas, mark, word, row.center(hint_width(word), 0).x, row.y + 1);
            }
            area.take_bottom(3);
        } else {
            let row = area.take_bottom(LINE);
            hint(canvas, &PRESS, self.use_it, 2, row.y + 1);
            hint(canvas, &DOWN, self.more, row.right() - 2 - hint_width(self.more), row.y + 1);
        }

        self.draw_under(canvas, area.take_bottom(LINE).inset(2, 0));
        if count > 1 {
            // In portrait five letters are as wide as the picture, so there they are under them.
            let y = if portrait { area.bottom() - LEFT.height() } else { area.center(0, LEFT.height()).y };
            canvas.draw(&LEFT, area.x, y);
            canvas.draw(&RIGHT, area.right() - RIGHT.width(), y);
            if !portrait {
                area = area.inset(LEFT.width() + 1, 0);
            }
        }
        match self.code {
            Ok(code) => faces::draw(canvas, area.inset(0, 1), code, self.face, self.groups),
            Err(words) => {
                let lines = area.center(area.width, 2 * LINE);
                canvas.write_lines(words, lines, Align::Center, Weight::Regular);
            }
        }
    }

    fn draw_under(&self, canvas: &mut Canvas<'_>, mut row: Area) {
        match self.under {
            Under::Time { left, of, unit } if self.code.is_ok() => {
                let words = Line::from_format(format_args!("{left} {unit}"));
                // Always as wide, so that the bar does not move as the number gets shorter.
                let widest = Weight::Regular.width("000 ") + Weight::Regular.width(unit) + 2;
                canvas.write(words.as_str(), row.right(), row.y + 1, Align::Right, Weight::Regular);
                row.take_right(widest);
                let bar = Area::new(row.x, row.y + 2, row.width, 5);
                canvas.outline(bar);
                let full = (bar.width - 4) * i32::from(left) / i32::from(of.max(1));
                canvas.fill(Area::new(bar.x + 2, bar.y + 2, full, 1), Ink::Dark);
            }
            Under::Time { .. } => {}
            Under::Count { word, counter } => {
                let words = Line::from_format(format_args!("{word} {counter}"));
                let x = row.center(0, 0).x;
                canvas.write(words.as_str(), x, row.y + 1, Align::Center, Weight::Regular);
            }
        }
    }
}

/// The arrows of a PIN. How many there are shows, and which ones never does.
pub struct Arrows<'a> {
    pub heading: &'a str,
    pub given: usize,
    /// What to do, or what was wrong.
    pub hint: &'a str,
    /// What OK does, once there is something to do it with.
    pub action: &'a str,
}

impl Arrows<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        const SLOT: i32 = 7;
        let area = canvas.area();
        let portrait = canvas.is_portrait();
        let middle = area.width / 2;
        let in_row = if portrait { 8 } else { 16 };
        let top = if portrait { 26 } else { 3 };
        canvas.draw(Icon::Lock.drawing(), middle - Icon::SIZE / 2, top);
        canvas.write(self.heading, middle, top + 13, Align::Center, Weight::Bold);
        let given = self.given as i32;
        for at in 0..given {
            let of_row = (given - at / in_row * in_row).min(in_row);
            let x = middle - (of_row * SLOT - 2) / 2 + at % in_row * SLOT;
            let y = top + 27 + at / in_row * SLOT;
            canvas.fill(Area::new(x + 1, y, 3, 5), Ink::Dark);
            canvas.fill(Area::new(x, y + 1, 5, 3), Ink::Dark);
        }
        if given == 0 {
            let below = Area::new(2, top + 25, area.width - 4, 3 * LINE);
            canvas.write_lines(self.hint, below, Align::Center, Weight::Regular);
        } else {
            hint(canvas, &PRESS, self.action, middle - hint_width(self.action) / 2, area.bottom() - LINE + 1);
        }
    }
}

/// How the digits look, for who chooses.
pub fn draw_face(canvas: &mut Canvas<'_>, title: &str, face: u8, groups: Groups) {
    let mut area = canvas.area();
    let place = Line::from_format(format_args!("{}/{}", face + 1, faces::COUNT));
    let title_row = area.take_top(LINE).inset(2, 0);
    canvas.write(title, title_row.x, 1, Align::Left, Weight::Bold);
    canvas.write(place.as_str(), title_row.right(), 1, Align::Right, Weight::Regular);
    let line = area.take_top(2);
    canvas.part(line).rule(1);
    let y = area.center(0, LEFT.height()).y;
    canvas.draw(&LEFT, area.x, y);
    canvas.draw(&RIGHT, area.right() - RIGHT.width(), y);
    faces::draw(canvas, area.inset(LEFT.width() + 1, 1), "123456", face, groups);
}

pub fn draw_qr(canvas: &mut Canvas<'_>, code: &Qr) {
    let area = canvas.area();
    let side = code.side() as i32;
    let dot = area.width.min(area.height) / side;
    let place = area.center(dot * side, dot * side);
    for (x, y) in (0..code.side()).flat_map(|y| (0..code.side()).map(move |x| (x, y))) {
        if code.is_dark(x, y) {
            canvas.fill(Area::new(place.x + x as i32 * dot, place.y + y as i32 * dot, dot, dot), Ink::Dark);
        }
    }
}
