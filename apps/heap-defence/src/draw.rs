// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_arcade::number;
use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use crate::{
    game::{Game, LOOKS, Leap, Look, STRIDE, Way},
    words::Words,
};

/// How large a cell is.
const CELL_WIDTH: i32 = 10;
const CELL_HEIGHT: i32 = 9;

const WHOLE: [Drawing<'static>; LOOKS] = [
    drawing!("#########" "##.....##" "#.#...#.#" "#..###..#" "#..###..#" "#.#...#.#" "##.....##" "#########"),
    drawing!("#########" "#.......#" "#.......#" "#########" "#########" "#.......#" "#.......#" "#########"),
    drawing!("#########" "#.......#" "#..###..#" "#.#####.#" "#.#####.#" "#..###..#" "#.......#" "#########"),
    drawing!("#########" "#########" "##.....##" "##.....##" "##.....##" "##.....##" "#########" "#########"),
    drawing!("#########" "#...#...#" "#...#...#" "#...#...#" "#########" "#...#...#" "#...#...#" "#########"),
];
const BROKEN: Drawing = drawing!(
    "#..#....#" "...#..#.." ".#.....#." "....#...." "#.#....#." ".....#..." "..#.....#" ".#...#..."
);
/// The person looks to the right.
const STANDS: Drawing = drawing!(
    "..#####..."
    "..#######."
    "..#....#.."
    "..#..#.#.."
    "..#....#.."
    "...####..."
    "....##...."
    "..######.."
    ".########."
    ".#.####.#."
    ".#.####.#."
    ".#.####.#."
    "...####..."
    "...#..#..."
    "...#..#..."
    "...#..#..."
    "...#..#..."
    "...##.##.."
);
const WALKS: Drawing = drawing!(
    "..#####..."
    "..#######."
    "..#....#.."
    "..#..#.#.."
    "..#....#.."
    "...####..."
    "....##...."
    "..######.."
    ".########."
    "##.####.##"
    "#..####..#"
    "...####..."
    "...####..."
    "...#..#..."
    "..#....#.."
    "..#....#.."
    ".#......#."
    ".##.....##"
);
const LEAPS: Drawing = drawing!(
    "#.#####..."
    "#.#######."
    "#.#....#.#"
    "#.#..#.#.#"
    "#.#....#.#"
    "#..####..#"
    "##..##..##"
    ".########."
    "..######.."
    "...####..."
    "...####..."
    "...####..."
    "...####..."
    "..#....#.."
    "..#....#.."
    "...#....#."
    "...##...##"
    ".........."
);

/// Who it is about, for the screen before the first game.
pub const PORTER: Drawing = drawing!(
    "....##########........"
    "....##########........"
    "....#........#........"
    "....#........#........"
    "....#........#........"
    "....#........#........"
    "....##########........"
    "....##########........"
    "......................"
    "#..#####...#.........."
    "#..#######.#.........."
    "#..#....#..#.........."
    "#..#..#.#..#.........."
    "#..#....#..#.........."
    "##..####..##.........."
    ".####..####..#########"
    "...######....##.....##"
    "....####.....#.#...#.#"
    "....####.....#..###..#"
    "....####.....#..###..#"
    "....#..#.....#.#...#.#"
    "...#....#....##.....##"
    "...##...##...#########"
);

/// The field is as large as the display lets it, with one line over it, or two when it is upright.
pub fn draw(game: &Game, best: u32, words: &Words, canvas: &mut Canvas<'_>) {
    const EDGE: i32 = 4;
    let (width, height) = (canvas.width(), canvas.height());
    let rows = number(game.rows.into());
    // Between two walls, over a line that is the ground. The head of whoever is on top goes behind nothing.
    let over = height - 1 - game.shape.rows as i32 * CELL_HEIGHT;
    let wall = if canvas.is_portrait() {
        let best = number(best);
        for (name, value, weight, y) in
            [(words.rows, rows.as_str(), Weight::Bold, 0), (words.best, best.as_str(), Weight::Regular, LINE)]
        {
            canvas.write(name, 2, y, Align::Left, weight);
            canvas.write(value, width - 2, y, Align::Right, weight);
        }
        1
    } else {
        let line = Line::from_format(format_args!("{}: {}", words.rows, rows.as_str()));
        canvas.write(line.as_str(), EDGE, 0, Align::Left, Weight::Bold);
        let line = Line::from_format(format_args!("{}: {best}", words.best));
        canvas.write(line.as_str(), width - EDGE, 0, Align::Right, Weight::Regular);
        2
    };
    // Upright the walls leave the numbers free.
    let top = if canvas.is_portrait() { over + CELL_HEIGHT } else { 0 };
    for x in [0, width - wall] {
        canvas.fill(Area::new(x, top, wall, height - top), Ink::Dark);
    }
    canvas.rule(height - 1);
    let wide = game.shape.columns as i32 * CELL_WIDTH;
    draw_field(game, &mut canvas.part(Area::new((width - wide) / 2, over, wide, height - 1 - over)));
}

fn draw_field(game: &Game, canvas: &mut Canvas<'_>) {
    for (row, blocks) in (0i32..).zip(&game.field) {
        for (column, block) in (0i32..).zip(blocks) {
            let Some(block) = block else { continue };
            let picture = match block.look {
                Look::Whole(look) => &WHOLE[usize::from(look) % LOOKS],
                Look::Broken => &BROKEN,
            };
            let left = i32::from(block.falls) * CELL_HEIGHT / i32::from(game.shape.falls);
            canvas.draw(picture, column * CELL_WIDTH, row * CELL_HEIGHT - left);
        }
    }
    let person = game.person;
    let part = |steps: u8, whole: i32| i32::from(STRIDE.saturating_sub(steps)) * whole / i32::from(STRIDE);
    let mut x = person.column as i32 * CELL_WIDTH;
    let mut picture = &STANDS;
    if let Some((way, steps @ 2..)) = person.walk {
        x += if way == Way::Left { part(steps, CELL_WIDTH) } else { -part(steps, CELL_WIDTH) };
        picture = if steps % 2 == 0 { &WALKS } else { &STANDS };
    }
    let mut y = (person.row as i32 - 1) * CELL_HEIGHT;
    match person.leap {
        Leap::Up(steps @ 1..) => {
            y += part(steps, CELL_HEIGHT);
            picture = &LEAPS;
        }
        Leap::Down(steps @ 1..) => y -= part(steps, CELL_HEIGHT),
        _ => {}
    }
    for (column, row) in picture.dots() {
        let column = if person.faces == Way::Left { picture.width() - 1 - column } else { column };
        canvas.dot(x + column, y + row, Ink::Dark);
    }
}
