// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Canvas, Drawing, LINE, Line, NUMERAL_HEIGHT, ROW, Weight, drawing};
use oxiflipper_table::{Mark, draw_foot, draw_mark};

use crate::{colors::Digits, words::Words};

/// What is around the digits.
pub enum Around<'a> {
    /// A round: how long it goes on, its level, how close the guess is, and where the color is.
    Round { time: &'a str, level: &'a str, closeness: u32, note: &'a str },
    /// A color of their own, with its red, green and blue as people write them elsewhere, and where to see it.
    Making { note: &'a str },
}

pub fn draw(digits: &Digits, at: usize, around: &Around<'_>, words: &Words, canvas: &mut Canvas<'_>) {
    let mut room = canvas.area();
    let is_portrait = canvas.is_portrait();
    match around {
        Around::Round { time, level, closeness, note } => {
            let foot = draw_foot(canvas, &[(Mark::Ok, words.options)]);
            room.height = foot;
            let mut line = room.take_top(ROW);
            let close = Line::from_format(format_args!("{closeness}% {}", words.close));
            canvas.write(time, 2, line.y + 2, Align::Left, Weight::Regular);
            if is_portrait {
                canvas.write(level, line.width - 2, line.y + 2, Align::Right, Weight::Regular);
                line = room.take_top(ROW);
                canvas.write(close.as_str(), line.width / 2, line.y + 2, Align::Center, Weight::Bold);
                let line = room.take_bottom(2 * LINE + 2).inset(1, 0);
                canvas.write_lines(*note, line, Align::Center, Weight::Regular);
            } else {
                let right = line.width - 2;
                canvas.write(close.as_str(), right, line.y + 2, Align::Right, Weight::Bold);
                // In the middle of what the other two leave free, so that it does not move with the time.
                let middle = (Weight::Regular.width("00:00") + right - Weight::Bold.width(close.as_str())) / 2;
                canvas.write(level, middle, line.y + 2, Align::Center, Weight::Regular);
                canvas.write(note, 2, foot + 3, Align::Left, Weight::Regular);
            }
        }
        Around::Making { note } => {
            let line = room.take_top(ROW);
            if is_portrait {
                canvas.write(words.your_color, line.width / 2, line.y + 2, Align::Center, Weight::Bold);
                let line = room.take_bottom(2 * LINE + 2).inset(1, 0);
                canvas.write_lines(*note, line, Align::Center, Weight::Regular);
            } else {
                canvas.write(words.your_color, 2, line.y + 2, Align::Left, Weight::Bold);
                canvas.write(note, 2, canvas.height() - ROW + 2, Align::Left, Weight::Regular);
            }
        }
    }

    /// From one digit to the next one, and what is between two parts of a color.
    const DIGIT: i32 = 9;
    const HASH: i32 = 11;
    let air = if is_portrait { 3 } else { 9 };
    let part = 2 * DIGIT + air;
    let hash = if is_portrait { 0 } else { HASH };
    let place = room.center(hash + 3 * part - air - 2, NUMERAL_HEIGHT + 2 * 6 + LINE);
    let y = place.y + 6;
    if !is_portrait {
        canvas.draw(&HASH_SIGN, place.x, y);
    }
    let left = |digit: usize| place.x + hash + (digit / 2) as i32 * part + (digit % 2) as i32 * DIGIT;
    for (digit, value) in digits.iter().enumerate() {
        match LETTERS.get(usize::from(*value).wrapping_sub(10)) {
            Some(letter) => canvas.draw(letter, left(digit), y),
            None => {
                let text = Line::from_format(format_args!("{value}"));
                canvas.write_numerals(text.as_str(), left(digit), y);
            }
        }
    }
    draw_mark(canvas, Mark::Up, left(at) + 1, y - 7);
    draw_mark(canvas, Mark::Down, left(at) + 1, y + NUMERAL_HEIGHT);
    for (part, pair) in digits.chunks(2).enumerate() {
        let value = Line::from_format(format_args!("{}", pair[0] * 16 + pair[1]));
        let said = match around {
            Around::Making { .. } => value.as_str(),
            // Whole words do not fit beside each other in portrait.
            Around::Round { .. } if is_portrait => words.short_parts[part],
            Around::Round { .. } => words.parts[part],
        };
        let middle = left(2 * part) + DIGIT - 1;
        canvas.write(said, middle, y + NUMERAL_HEIGHT + 7, Align::Center, Weight::Regular);
    }
}

const HASH_SIGN: Drawing = drawing!(
    "........"
    "..#..#.."
    "..#..#.."
    "..#..#.."
    "########"
    "########"
    "..#..#.."
    "..#..#.."
    "########"
    "########"
    "..#..#.."
    "..#..#.."
    "..#..#.."
    "........"
);

/// From A to F, as large as the digits of the design system.
const LETTERS: [Drawing; 6] = [
    drawing!(
        "..###.."
        ".#####."
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "#######"
        "#######"
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "##...##"
    ),
    drawing!(
        "######."
        "#######"
        "##...##"
        "##...##"
        "##...##"
        "######."
        "######."
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "#######"
        "######."
    ),
    drawing!(
        ".#####."
        "#######"
        "##...##"
        "##....."
        "##....."
        "##....."
        "##....."
        "##....."
        "##....."
        "##....."
        "##....."
        "##...##"
        "#######"
        ".#####."
    ),
    drawing!(
        "#####.."
        "######."
        "##..###"
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "##...##"
        "##..###"
        "######."
        "#####.."
    ),
    drawing!(
        "#######"
        "#######"
        "##....."
        "##....."
        "##....."
        "######."
        "######."
        "##....."
        "##....."
        "##....."
        "##....."
        "##....."
        "#######"
        "#######"
    ),
    drawing!(
        "#######"
        "#######"
        "##....."
        "##....."
        "##....."
        "######."
        "######."
        "##....."
        "##....."
        "##....."
        "##....."
        "##....."
        "##....."
        "##....."
    ),
];
