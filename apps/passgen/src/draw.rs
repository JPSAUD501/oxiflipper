// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Key, LINE, Line, Weight, drawing};
use oxiflipper_kit::{Mark, draw_foot};

use crate::words::Words;

const UP: Drawing = drawing!("..#.." ".###." "#####");
const DOWN: Drawing = drawing!("#####" ".###." "..#..");
const LEFT: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
const RIGHT: Drawing = drawing!("#.." "##." "###" "##." "#..");
/// So many letters stand together, so that nobody loses the place while typing them from here.
const GROUP: usize = 4;
/// Between two of these.
const GAP: i32 = 6;

/// What is on the screen.
pub struct Shown<'a> {
    pub password: &'a str,
    pub kind: &'a str,
    pub length: u8,
    /// The arrows that do something.
    pub arrows: &'a dyn Fn(Key) -> bool,
}

pub fn draw(shown: &Shown<'_>, words: &Words, canvas: &mut Canvas<'_>) {
    canvas.write(words.title, 2, 1, Align::Left, Weight::Bold);
    canvas.rule(LINE + 1);
    if canvas.is_portrait() { draw_tall(shown, words, canvas) } else { draw_wide(shown, words, canvas) }
}

fn draw_wide(shown: &Shown<'_>, words: &Words, canvas: &mut Canvas<'_>) {
    draw_password(shown.password, Area::new(2, 12, canvas.width() - 4, 20), canvas);
    let right = canvas.width() - 2;
    draw_kind(shown, words, 2 + width_of_kind(shown, words) / 2, 32, canvas);
    draw_length(shown, words, right - width_of_length(words) / 2, 32, canvas);
    draw_foot(canvas, &[(Mark::Ok, words.another)]);
}

fn draw_tall(shown: &Shown<'_>, words: &Words, canvas: &mut Canvas<'_>) {
    let middle = canvas.width() / 2;
    draw_password(shown.password, Area::new(0, 11, canvas.width(), 40), canvas);
    draw_kind(shown, words, middle, 52, canvas);
    draw_length(shown, words, middle, 84, canvas);
    draw_foot(canvas, &[(Mark::Ok, words.another)]);
}

/// The groups of four letters from this one on, as many as a line has.
fn line(password: &str, first: usize, count: usize) -> impl Iterator<Item = &str> {
    (first..first + count).filter_map(|at| {
        let start = at * GROUP;
        password.get(start..password.len().min(start + GROUP)).filter(|group| !group.is_empty())
    })
}

fn width_of_line(password: &str, first: usize, count: usize) -> i32 {
    line(password, first, count).map(|group| Weight::Bold.width(group) + GAP).sum::<i32>() - GAP
}

/// In the middle of its place, two groups beside each other. Only the widest letters, with the device held upright, need
/// a line for each.
fn draw_password(password: &str, place: Area, canvas: &mut Canvas<'_>) {
    let groups = password.len().div_ceil(GROUP);
    let is_narrow = (0..groups).step_by(2).any(|first| width_of_line(password, first, 2) > place.width);
    let count = if is_narrow { 1 } else { 2 };
    let lines = groups.div_ceil(count) as i32;
    let pitch = (place.height / lines).min(LINE + 2);
    let mut y = place.y + (place.height - lines * pitch) / 2 + (pitch - LINE) / 2 + 1;
    for first in (0..groups).step_by(count) {
        let mut x = place.x + (place.width - width_of_line(password, first, count)) / 2;
        for group in line(password, first, count) {
            canvas.write(group, x, y, Align::Left, Weight::Bold);
            x += Weight::Bold.width(group) + GAP;
        }
        y += pitch;
    }
}

fn width_of_kind(shown: &Shown<'_>, words: &Words) -> i32 {
    Weight::Regular.width(words.letters) + 4 + Weight::Bold.width(shown.kind)
}

/// Room for two digits, so that the arrows stay where they are.
const NUMBER: i32 = 12;

fn width_of_length(words: &Words) -> i32 {
    Weight::Regular.width(words.length) + 4 + 6 + NUMBER + 6
}

/// The letters, between the arrows that change them.
fn draw_kind(shown: &Shown<'_>, words: &Words, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    let width = width_of_kind(shown, words);
    let left = x - width / 2;
    canvas.write(words.letters, left, y + 5, Align::Left, Weight::Regular);
    let right = left + width;
    canvas.write(shown.kind, right, y + 5, Align::Right, Weight::Bold);
    let middle = right - Weight::Bold.width(shown.kind) / 2 - 2;
    for (key, arrow, y) in [(Key::Up, &UP, y), (Key::Down, &DOWN, y + 14)] {
        if (shown.arrows)(key) {
            canvas.draw(arrow, middle, y);
        }
    }
}

fn draw_length(shown: &Shown<'_>, words: &Words, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    let number = Line::from_format(format_args!("{}", shown.length));
    let width = width_of_length(words);
    let left = x - width / 2;
    canvas.write(words.length, left, y + 5, Align::Left, Weight::Regular);
    let right = left + width;
    canvas.write(number.as_str(), right - 6 - NUMBER / 2, y + 5, Align::Center, Weight::Bold);
    for (key, arrow, x) in [(Key::Left, &LEFT, right - 12 - NUMBER + 3), (Key::Right, &RIGHT, right - 3)] {
        if (shown.arrows)(key) {
            canvas.draw(arrow, x, y + 6);
        }
    }
}
