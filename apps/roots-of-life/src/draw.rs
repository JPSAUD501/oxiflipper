// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, Line, Weight, drawing};

use crate::{
    game::{Cell, DOWN, Fits, Game, LEFT, RIGHT, UP},
    words::Words,
};

/// Dots of a cell, on each side.
const CELL: i32 = 3;
/// The ground, with the numbers over it.
const GROUND: i32 = 9;
/// What OK does has its own line at the bottom when the display is not wide enough to have it at the top.
const FOOT: i32 = 12;

const TREE: Drawing = drawing!(
    "..##.##.."
    ".#######."
    "#########"
    "#########"
    ".###.###."
    "...###..."
    "....#...."
    "....#...."
    "...###..."
);
const SWAPS: Drawing = drawing!(
    "..#...."
    ".######"
    "..#...."
    "......."
    "....#.."
    "######."
    "....#.."
);
/// What the design system has beside what OK does.
const PRESS: Drawing = drawing!(
    ".###."
    "#####"
    "#####"
    "#####"
    ".###."
);

/// The part of the field that is in sight, across or down. It goes along with the piece.
#[derive(Clone, Copy)]
struct Window {
    first: i32,
    count: i32,
    /// Where it starts on the display.
    at: i32,
    is_all: bool,
}

impl Window {
    fn new(cells: u8, piece: u8, size: u8, at: i32, room: i32) -> Self {
        let (cells, middle) = (i32::from(cells), i32::from(piece) + i32::from(size) / 2);
        let count = cells.min(room / CELL);
        let first = (middle - count / 2).clamp(0, cells - count);
        Self { first, count, at, is_all: count == cells }
    }

    /// Where a cell starts on the display, when it is in sight.
    fn place(self, cell: u8) -> Option<i32> {
        let cell = i32::from(cell) - self.first;
        (0..self.count).contains(&cell).then_some(self.at + cell * CELL)
    }

    const fn end(self) -> i32 {
        self.at + self.count * CELL
    }
}

pub fn draw(game: &Game, is_over: bool, words: &Words, canvas: &mut Canvas<'_>) {
    let (width, height) = (canvas.width(), canvas.height());
    let is_portrait = canvas.is_portrait();
    draw_numbers(game, canvas);
    draw_ok(game, is_over, words, canvas);
    canvas.fill(Area::new(0, GROUND, width, 1), Ink::Dark);

    let (columns, rows) = game.field.size();
    let piece = &game.piece;
    let top = GROUND + 1;
    let bottom = if is_portrait { height - FOOT } else { height };
    let mut across = Window::new(columns, piece.x, piece.width, 0, width);
    across.at = (width - across.count * CELL) / 2;
    let down = Window::new(rows, piece.y, piece.height, top, bottom - top);
    // Where the field ends before the display does.
    if across.is_all && across.at > 1 {
        for x in [across.at - 2, across.end() + 1] {
            canvas.fill(Area::new(x, top, 1, down.count * CELL), Ink::Dark);
        }
    }
    if is_portrait {
        canvas.fill(Area::new(0, down.end() + 1, width, 1), Ink::Dark);
    }

    let place = |(x, y): (u8, u8)| Some((across.place(x)?, down.place(y)?));
    let all = (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y)));
    for (at, cell) in all.map(|(x, y)| ((x, y), game.cell(x, y))).filter(|(_, cell)| *cell != 0) {
        if let Some(at) = place(at) {
            draw_cell(cell, at, Ink::Dark, canvas);
        }
    }
    for (x, y) in game.water.iter().flatten().filter_map(|water| place(*water)) {
        for (dx, dy) in [(1, 0), (0, 1), (2, 1), (1, 2)] {
            canvas.dot(x + dx, y + dy, Ink::Dark);
        }
    }
    if !is_over {
        for (at, cell) in piece.cells() {
            if let Some((x, y)) = place(at) {
                canvas.fill(Area::new(x, y, CELL, CELL), Ink::Dark);
                draw_cell(cell, (x, y), Ink::Clear, canvas);
            }
        }
    }
    // It stands where the root begins. When that moves, it would be in the way of the numbers.
    if let Some(x) = across.place(columns / 2).filter(|_| across.is_all) {
        canvas.fill(Area::new(x - 4, 0, 11, GROUND), Ink::Clear);
        canvas.draw(&TREE, x - 3, 0);
    }
}

fn draw_cell(cell: Cell, (x, y): (i32, i32), ink: Ink, canvas: &mut Canvas<'_>) {
    canvas.dot(x + 1, y + 1, ink);
    for (way, dx, dy) in [(UP, 1, 0), (DOWN, 1, 2), (LEFT, 0, 1), (RIGHT, 2, 1)] {
        if cell & way != 0 {
            canvas.dot(x + dx, y + dy, ink);
        }
    }
}

/// How many swaps are left, and the score.
fn draw_numbers(game: &Game, canvas: &mut Canvas<'_>) {
    canvas.draw(&SWAPS, 1, 0);
    canvas.write(number(game.swaps.into()).as_str(), 10, 0, Align::Left, Weight::Regular);
    let score = number(game.score());
    if canvas.is_portrait() {
        canvas.write(score.as_str(), canvas.width() - 1, 0, Align::Right, Weight::Bold);
    } else {
        canvas.write(score.as_str(), 38, 0, Align::Center, Weight::Bold);
    }
}

fn draw_ok(game: &Game, is_over: bool, words: &Words, canvas: &mut Canvas<'_>) {
    let word = match game.fits() {
        _ if is_over => words.over,
        Fits::Place => words.place,
        Fits::Swap => words.swap,
        Fits::End => words.end,
    };
    let mark = if is_over { 0 } else { PRESS.width() + 3 };
    let length = mark + Weight::Regular.width(word);
    let (x, y) = if canvas.is_portrait() {
        ((canvas.width() - length) / 2, canvas.height() - FOOT + 2)
    } else {
        (canvas.width() - 1 - length, 0)
    };
    if !is_over {
        canvas.draw(&PRESS, x, y + 1);
    }
    canvas.write(word, x + mark, y, Align::Left, Weight::Regular);
}

pub fn number(number: u32) -> Line {
    Line::from_format(format_args!("{number}"))
}
