// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Canvas, Drawing, LINE, ROW, Weight, drawing};

/// A key, drawn as the design system draws it on every other screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Ok,
    /// OK, when it is held.
    Hold,
    Back,
    Up,
    Down,
    Left,
    Right,
    /// Both of them, for more and for less.
    UpDown,
    /// The same to the sides.
    LeftRight,
}

impl Mark {
    const fn drawing(self) -> &'static Drawing<'static> {
        match self {
            Self::Ok => const { &drawing!(".###." "#####" "#####" "#####" ".###.") },
            Self::Hold => const { &drawing!(".###......." "#####.#####" "#####.#...#" "#####.#####" ".###.......") },
            Self::Back => const { &drawing!("..#...." ".##...." "######." ".##...#" "..#...#" "......#" "..####.") },
            Self::Up => const { &drawing!("..#.." ".###." "#####") },
            Self::Down => const { &drawing!("#####" ".###." "..#..") },
            Self::Left => const { &drawing!("..#" ".##" "###" ".##" "..#") },
            Self::Right => const { &drawing!("#.." "##." "###" "##." "#..") },
            Self::UpDown => const { &drawing!("..#.." ".###." "#####" "....." "#####" ".###." "..#..") },
            Self::LeftRight => const { &drawing!("..#.#.." ".##.##." "###.###" ".##.##." "..#.#..") },
        }
    }
}

/// In the middle of a line of text that starts at this height, and gives how wide it is.
pub fn draw_mark(canvas: &mut Canvas<'_>, mark: Mark, x: i32, y: i32) -> i32 {
    let drawing = mark.drawing();
    canvas.draw(drawing, x, y + (7 - drawing.height()) / 2);
    drawing.width()
}

const GAP: i32 = 3;

/// Of what [`draw_key`] draws.
pub fn key_width((mark, word): (Mark, &str)) -> i32 {
    mark.drawing().width() + GAP + Weight::Regular.width(word)
}

/// A key and what it does, for a picture that has its own place for that. Gives how wide it is.
pub fn draw_key(canvas: &mut Canvas<'_>, key: (Mark, &str), x: i32, y: i32, align: Align) -> i32 {
    let width = key_width(key);
    let x = match align {
        Align::Left => x,
        Align::Center => x - width / 2,
        Align::Right => x - width,
    };
    let start = x + draw_mark(canvas, key.0, x, y) + GAP;
    canvas.write(key.1, start, y, Align::Left, Weight::Regular);
    width
}

/// Writes what the keys do at the lower edge, as the foot of any other screen, and gives the height where it begins.
/// What OK does comes last. In landscape all of it is one line, and in portrait each has its own.
pub fn draw_foot(canvas: &mut Canvas<'_>, keys: &[(Mark, &str)]) -> i32 {
    let lines = if canvas.is_portrait() { keys.len() as i32 } else { 1 };
    let top = canvas.height() - lines * ROW - 1;
    canvas.rule(top);
    let (mut left, mut y) = (2, top + 3);
    for (at, key) in keys.iter().enumerate() {
        if canvas.is_portrait() {
            draw_key(canvas, *key, canvas.width() / 2, y, Align::Center);
            y += ROW;
        } else if at + 1 == keys.len() && matches!(key.0, Mark::Ok | Mark::Hold) {
            draw_key(canvas, *key, canvas.width() - 2, y, Align::Right);
        } else {
            left += draw_key(canvas, *key, left, y, Align::Left) + LINE;
        }
    }
    top
}
