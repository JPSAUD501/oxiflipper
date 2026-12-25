// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Ink, LINE, Line, Weight};

use crate::{
    game::{COLUMNS, Game, ROWS, Shape},
    words::Words,
};

pub fn draw(game: &Game, best: u16, words: &Words, canvas: &mut Canvas<'_>) {
    if canvas.is_portrait() { draw_tall(game, words, canvas) } else { draw_wide(game, best, words, canvas) }
}

/// As in Momentum: the field is as large as the display lets it, and the rest is over it.
fn draw_tall(game: &Game, words: &Words, canvas: &mut Canvas<'_>) {
    const SIZE: i32 = 5;
    let field = Area::new(6, canvas.height() - 102, 52, 102);
    draw_field(game, field, SIZE, canvas);
    canvas.write(words.lines, field.x, 2, Align::Left, Weight::Regular);
    canvas.write(count(game.lines).as_str(), field.x, 2 + LINE, Align::Left, Weight::Bold);
    draw_next(game.next, field.right() - 4 * SIZE, 8, SIZE, canvas);
}

/// Smaller, but whole, with the rest at its sides.
fn draw_wide(game: &Game, best: u16, words: &Words, canvas: &mut Canvas<'_>) {
    const SIZE: i32 = 5;
    let field = Area::new((canvas.width() - 32) / 2, 1, 32, 62);
    draw_field(game, field, 3, canvas);
    canvas.write(words.next, field.x / 2, 4, Align::Center, Weight::Regular);
    draw_next(game.next, field.x / 2 - 2 * SIZE, 6 + LINE, SIZE, canvas);
    let middle = (field.right() + canvas.width()) / 2;
    for (name, lines, y) in [(words.lines, game.lines, 4), (words.best, best.max(game.lines), 34)] {
        canvas.write(name, middle, y, Align::Center, Weight::Regular);
        canvas.write(count(lines).as_str(), middle, y + LINE, Align::Center, Weight::Bold);
    }
}

pub fn count(lines: u16) -> Line {
    Line::from_format(format_args!("{lines}"))
}

fn draw_field(game: &Game, area: Area, size: i32, canvas: &mut Canvas<'_>) {
    canvas.outline(area);
    let all = (0..ROWS).flat_map(|y| (0..COLUMNS).map(move |x| (x, y)));
    for cell in all.filter(|cell| game.is_taken(*cell) || game.piece.cells.contains(cell)) {
        draw_cell(cell, area.x + 1, area.y + 1, size, canvas);
    }
}

/// As it comes into the field, but from this corner. It is up to four wide and two high.
fn draw_next(shape: Shape, x: i32, y: i32, size: i32, canvas: &mut Canvas<'_>) {
    for (column, row) in shape.cells() {
        draw_cell((column - 4, row), x, y, size, canvas);
    }
}

/// With a dot between two, so that each can be counted.
fn draw_cell((column, row): (i8, i8), x: i32, y: i32, size: i32, canvas: &mut Canvas<'_>) {
    let area = Area::new(x + i32::from(column) * size, y + i32::from(row) * size, size - 1, size - 1);
    canvas.fill(area, Ink::Dark);
}
