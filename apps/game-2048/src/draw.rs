// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use crate::{
    game::{Game, SIDE},
    words::Words,
};

/// From one tile to the next, with the line between them.
const STEP: i32 = 16;
const BOARD: i32 = STEP * SIDE as i32 - 1;

/// Three digits have to fit in a tile, and those of the design system do not.
const DIGITS: [(char, Drawing); 7] = [
    ('1', drawing!(".#" "##" ".#" ".#" ".#" ".#" ".#")),
    ('2', drawing!(".##." "#..#" "...#" "..#." ".#.." "#..." "####")),
    ('3', drawing!("###." "...#" "...#" ".##." "...#" "...#" "###.")),
    ('5', drawing!("####" "#..." "###." "...#" "...#" "#..#" ".##.")),
    ('6', drawing!(".##." "#..." "#..." "###." "#..#" "#..#" ".##.")),
    ('8', drawing!(".##." "#..#" "#..#" ".##." "#..#" "#..#" ".##.")),
    ('k', drawing!("#..." "#..." "#..#" "#.#." "##.." "#.#." "#..#")),
];

/// `newest` is the place of the tile that has just come, which is dark.
pub fn draw(game: &Game, newest: Option<usize>, words: &Words, canvas: &mut Canvas<'_>) {
    let (width, height) = (canvas.width(), canvas.height());
    let facts = [(words.score, game.score), (words.best, game.best), (words.moves, game.moves)];
    let (board, mut rest) = if canvas.is_portrait() {
        (Area::new(0, height - BOARD, BOARD, BOARD), Area::new(2, 1, width - 4, height - BOARD))
    } else {
        (Area::new(0, 0, BOARD, BOARD), Area::new(BOARD + 5, 2, width - BOARD - 7, height))
    };
    draw_board(game, newest, &mut canvas.part(board));
    for (name, count) in facts {
        let name_line = rest.take_top(LINE - 1);
        canvas.write(name, name_line.x, name_line.y, Align::Left, Weight::Regular);
        let count_line = rest.take_top(LINE + 1);
        canvas.write(number(count).as_str(), count_line.right(), count_line.y, Align::Right, Weight::Bold);
    }
}

pub fn number(count: u32) -> Line {
    Line::from_format(format_args!("{count}"))
}

fn draw_board(game: &Game, newest: Option<usize>, canvas: &mut Canvas<'_>) {
    for line in (1..SIDE as i32).map(|line| line * STEP - 1) {
        for dot in (0..BOARD).step_by(2) {
            canvas.dot(line, dot, Ink::Dark);
            canvas.dot(dot, line, Ink::Dark);
        }
    }
    for (place, tile) in game.tiles.into_iter().enumerate().filter(|(_, tile)| *tile != 0) {
        let area = Area::new((place % SIDE) as i32 * STEP, (place / SIDE) as i32 * STEP, STEP - 1, STEP - 1);
        draw_tile(1 << tile, &mut canvas.part(area));
        if newest == Some(place) {
            canvas.select(area);
        }
    }
}

fn draw_tile(count: u32, canvas: &mut Canvas<'_>) {
    let text = match count / 1000 {
        0 => number(count),
        thousands => Line::from_format(format_args!("{thousands}k")),
    };
    let middle = canvas.width() / 2;
    if text.count() < 3 {
        return canvas.write(text.as_str(), middle, 4, Align::Center, Weight::Bold);
    }
    let digits = || text.as_str().chars().filter_map(|digit| DIGITS.iter().find(|(name, _)| *name == digit));
    let mut x = middle - (digits().map(|(_, digit)| digit.width() + 1).sum::<i32>() - 1) / 2;
    for (_, digit) in digits() {
        canvas.draw(digit, x, 4);
        x += digit.width() + 1;
    }
}
