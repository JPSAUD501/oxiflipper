// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Canvas, Drawing, Key, LINE, Line, Weight, drawing};

use crate::words::Words;

const UP: Drawing = drawing!("..#.." ".###." "#####");
const DOWN: Drawing = drawing!("#####" ".###." "..#..");
const LEFT: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
const RIGHT: Drawing = drawing!("#.." "##." "###" "##." "#..");
const OK: Drawing = drawing!(".###." "#####" "#####" "#####" ".###.");

/// How many letters are on a line in portrait. Half of a password is easier to keep in mind, too.
const HALF: usize = 8;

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
    canvas.write(shown.password, canvas.width() / 2, 18, Align::Center, Weight::Bold);
    let right = canvas.width() - 2;
    draw_kind(shown, words, 2 + width_of_kind(shown, words) / 2, 32, canvas);
    draw_length(shown, words, right - width_of_length(words) / 2, 32, canvas);
    draw_ok(words, right, Align::Right, canvas);
}

fn draw_tall(shown: &Shown<'_>, words: &Words, canvas: &mut Canvas<'_>) {
    let middle = canvas.width() / 2;
    let (first, second) = shown.password.split_at(shown.password.len().min(HALF));
    // One line is in the middle of the place for two.
    let top = if second.is_empty() { 28 } else { 22 };
    canvas.write(first, middle, top, Align::Center, Weight::Bold);
    canvas.write(second, middle, top + LINE + 2, Align::Center, Weight::Bold);
    draw_kind(shown, words, middle, 52, canvas);
    draw_length(shown, words, middle, 84, canvas);
    draw_ok(words, middle, Align::Center, canvas);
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

/// As at the foot of any other screen.
fn draw_ok(words: &Words, x: i32, align: Align, canvas: &mut Canvas<'_>) {
    let top = canvas.height() - LINE - 2;
    canvas.rule(top);
    let width = OK.width() + 3 + Weight::Regular.width(words.another);
    let left = if align == Align::Center { x - width / 2 } else { x - width };
    canvas.draw(&OK, left, top + 4);
    canvas.write(words.another, left + width, top + 3, Align::Right, Weight::Regular);
}
