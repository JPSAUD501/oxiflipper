// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Canvas, Drawing, LINE, ROW, Weight, drawing};

/// A key, drawn as the design system draws it on every other screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Ok,
    Up,
    Down,
    Left,
    Right,
    /// Both of them, for more and for less.
    UpDown,
}

impl Mark {
    const fn drawing(self) -> &'static Drawing<'static> {
        match self {
            Self::Ok => const { &drawing!(".###." "#####" "#####" "#####" ".###.") },
            Self::Up => const { &drawing!("..#.." ".###." "#####") },
            Self::Down => const { &drawing!("#####" ".###." "..#..") },
            Self::Left => const { &drawing!("..#" ".##" "###" ".##" "..#") },
            Self::Right => const { &drawing!("#.." "##." "###" "##." "#..") },
            Self::UpDown => const { &drawing!("..#.." ".###." "#####" "....." "#####" ".###." "..#..") },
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

/// Writes what the keys do at the lower edge, as the foot of any other screen, and gives the height where it begins.
/// What OK does comes last. In landscape all of it is one line, and in portrait each has its own.
pub fn draw_foot(canvas: &mut Canvas<'_>, keys: &[(Mark, &str)]) -> i32 {
    let width = |(mark, word): (Mark, &str)| mark.drawing().width() + GAP + Weight::Regular.width(word);
    let lines = if canvas.is_portrait() { keys.len() as i32 } else { 1 };
    let top = canvas.height() - lines * ROW - 1;
    canvas.rule(top);
    let (mut left, mut y) = (2, top + 3);
    for (at, key) in keys.iter().enumerate() {
        let x = if canvas.is_portrait() {
            (canvas.width() - width(*key)) / 2
        } else if at > 0 && key.0 == Mark::Ok || keys.len() == 1 {
            canvas.width() - width(*key) - 2
        } else {
            left
        };
        let start = x + draw_mark(canvas, key.0, x, y) + GAP;
        canvas.write(key.1, start, y, Align::Left, Weight::Regular);
        if canvas.is_portrait() {
            y += ROW;
        } else {
            left = x + width(*key) + LINE;
        }
    }
    top
}
