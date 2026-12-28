// SPDX-License-Identifier: GPL-3.0-only

//! Signs for numbers, beside the letters of the design system. Each is a letter of a text like any other.

use oxiflipper_design::{Align, Canvas, Drawing, Weight, drawing};

/// Takes the last thing away.
pub const ERASE: &str = "⌫";
/// Takes everything away.
pub const CLEAR: &str = "C";
/// The number is there.
pub const DONE: &str = "✓";
/// What is over goes under, and the other way round.
pub const SWAP: &str = "⇅";

macro_rules! sign {
    ($($row:literal)+) => { const { &drawing!($($row)+) } };
}

/// The first row is at the top of the capitals.
const fn sign(letter: char) -> Option<&'static Drawing<'static>> {
    Some(match letter {
        '×' => sign!["....." "#...#" ".#.#." "..#.." ".#.#." "#...#"],
        '÷' => sign!["....." "..#.." "....." "#####" "....." "..#.."],
        '±' => sign!["..#.." "..#.." "#####" "..#.." "..#.." "....." "#####"],
        'π' => sign!["......" "......" "######" ".#..#." ".#..#." ".#..#." ".#...#"],
        'Ω' => sign![".#####." "#.....#" "#.....#" "#.....#" ".#...#." "..#.#.." "###.###"],
        '⌫' => sign!["...######" "..#.....#" ".#..#.#.#" "#....#..#" ".#..#.#.#" "..#.....#" "...######"],
        '✓' => sign![".......#" "......##" "#....##." "##..##.." ".####..." "..##...."],
        '⇅' => sign!["..#...#.." ".###..#.." "#.#.#.#.." "..#...#.." "..#.#.#.#" "..#..###." "..#...#.."],
        _ => return None,
    })
}

/// What stands for a character of a code from 128 on, in the letters of the design system.
const PAST_ASCII: &str = "°·¬ÀÁÂÃÄÇÈÉÊËÌÍÎÏÑÒÓÔÕÖÙÚÛÜàáâãäçèéêëìíîïñòóôõöùúûü";

/// Whether this character can be seen here as itself.
pub fn shows(letter: char) -> bool {
    letter.is_ascii_graphic() || PAST_ASCII.chars().any(|other| other == letter)
}

fn width_of(letter: char, weight: Weight) -> i32 {
    sign(letter).map_or_else(|| weight.width(letter.encode_utf8(&mut [0; 4])), Drawing::width)
}

/// How wide the text is, without the gap after its last letter.
pub fn width(text: &str, weight: Weight) -> i32 {
    text.chars().map(|letter| width_of(letter, weight) + 1).sum::<i32>().max(1) - 1
}

/// Writes with the top of the capitals at `y`.
pub fn write(canvas: &mut Canvas<'_>, text: &str, x: i32, y: i32, align: Align, weight: Weight) {
    let mut left = match align {
        Align::Left => x,
        Align::Center => x - width(text, weight) / 2,
        Align::Right => x - width(text, weight),
    };
    for letter in text.chars() {
        match sign(letter) {
            Some(sign) => canvas.draw(sign, left, y),
            None => canvas.write(letter.encode_utf8(&mut [0; 4]), left, y, Align::Left, weight),
        }
        left += width_of(letter, weight) + 1;
    }
}
