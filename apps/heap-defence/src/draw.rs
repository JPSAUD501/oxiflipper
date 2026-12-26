// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_arcade::number;
use oxiflipper_design::{
    Align, Area, Canvas, Drawing, Ink, LINE, Line, NUMERAL_HEIGHT, Weight, drawing, numerals_width,
};

use crate::{
    game::{COLUMNS, FALL, Game, LOOKS, Leap, Look, ROWS, STRIDE, Way},
    words::Words,
};

/// The pictures of a field, and how large a cell is.
struct Set {
    wide: i32,
    high: i32,
    whole: [Drawing<'static>; LOOKS],
    broken: Drawing<'static>,
    /// They look to the right.
    stands: Drawing<'static>,
    walks: Drawing<'static>,
    leaps: Drawing<'static>,
}

const LARGE: Set = Set {
    wide: 10,
    high: 9,
    whole: [
        drawing!("#########" "##.....##" "#.#...#.#" "#..###..#" "#..###..#" "#.#...#.#" "##.....##" "#########"),
        drawing!("#########" "#.......#" "#.......#" "#########" "#########" "#.......#" "#.......#" "#########"),
        drawing!("#########" "#.......#" "#..###..#" "#.#####.#" "#.#####.#" "#..###..#" "#.......#" "#########"),
        drawing!("#########" "#########" "##.....##" "##.....##" "##.....##" "##.....##" "#########" "#########"),
        drawing!("#########" "#...#...#" "#...#...#" "#...#...#" "#########" "#...#...#" "#...#...#" "#########"),
    ],
    broken: drawing!(
        "#..#....#" "...#..#.." ".#.....#." "....#...." "#.#....#." ".....#..." "..#.....#" ".#...#..."
    ),
    stands: drawing!(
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
    ),
    walks: drawing!(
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
    ),
    leaps: drawing!(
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
    ),
};

const SMALL: Set = Set {
    wide: 5,
    high: 7,
    whole: [
        drawing!("####" "#..#" "#..#" "#..#" "#..#" "####"),
        drawing!("####" "#..#" "####" "####" "#..#" "####"),
        drawing!("####" "####" "####" "####" "####" "####"),
        drawing!("####" "####" "#..#" "#..#" "####" "####"),
        drawing!("####" "#..#" "##.#" "#.##" "#..#" "####"),
    ],
    broken: drawing!("#..#" ".#.." "...#" "#..." "..#." ".#.#"),
    stands: drawing!(
        ".###."
        ".####"
        ".#.#."
        ".###."
        "..#.."
        ".###."
        "#####"
        "#.#.#"
        "#.#.#"
        "..#.."
        ".#.#."
        ".#.#."
        ".#.#."
        ".#.##"
    ),
    walks: drawing!(
        ".###."
        ".####"
        ".#.#."
        ".###."
        "..#.."
        ".###."
        "#####"
        "#.#.#"
        "..#.."
        "..#.."
        ".#.#."
        ".#.#."
        "#...#"
        "#...#"
    ),
    leaps: drawing!(
        "#####"
        "#####"
        "##.##"
        "#####"
        "#.#.#"
        "#####"
        ".###."
        "..#.."
        "..#.."
        "..#.."
        ".#.#."
        ".#.#."
        "#..#."
        "....."
    ),
};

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

pub fn draw(game: &Game, best: u32, words: &Words, canvas: &mut Canvas<'_>) {
    if canvas.is_portrait() { draw_tall(game, best, words, canvas) } else { draw_wide(game, best, words, canvas) }
}

/// The field is as large as the display lets it, with one line over it.
fn draw_wide(game: &Game, best: u32, words: &Words, canvas: &mut Canvas<'_>) {
    let (right, height) = (canvas.width() - 4, canvas.height());
    let line = Line::from_format(format_args!("{}: {}", words.rows, game.rows));
    canvas.write(line.as_str(), 4, 0, Align::Left, Weight::Bold);
    let line = Line::from_format(format_args!("{}: {best}", words.best));
    canvas.write(line.as_str(), right, 0, Align::Right, Weight::Regular);
    for x in [0, 1, right + 2, right + 3] {
        canvas.fill(Area::new(x, 0, 1, height), Ink::Dark);
    }
    canvas.rule(height - 1);
    draw_field(game, &LARGE, &mut canvas.part(Area::new(4, LINE - 1, right - 4, height - LINE)));
}

fn draw_tall(game: &Game, best: u32, words: &Words, canvas: &mut Canvas<'_>) {
    let (width, height) = (canvas.width(), canvas.height());
    let field = Area::new(2, height - 8 - ROWS as i32 * SMALL.high, 5 * COLUMNS as i32, ROWS as i32 * SMALL.high);
    let rows = number(game.rows.into());
    canvas.write(words.rows, width / 2, 8, Align::Center, Weight::Regular);
    canvas.write_numerals(rows.as_str(), (width - numerals_width(rows.as_str())) / 2, 10 + LINE);
    let line = Line::from_format(format_args!("{}: {best}", words.best));
    canvas.write(line.as_str(), width / 2, 16 + LINE + NUMERAL_HEIGHT, Align::Center, Weight::Regular);
    // A beam that the boxes come from, and the ground.
    let top = field.y - 6;
    for y in [top, top + 4] {
        canvas.fill(Area::new(0, y, width, 1), Ink::Dark);
    }
    for x in (0..width).step_by(4) {
        canvas.fill(Area::new(x + (x / 4 % 2), top + 1, 2, 3), Ink::Dark);
    }
    draw_field(game, &SMALL, &mut canvas.part(field));
    for y in field.bottom()..height {
        for x in 0..width {
            if y == field.bottom() || (x + y) % 4 == 0 {
                canvas.dot(x, y, Ink::Dark);
            }
        }
    }
}

fn draw_field(game: &Game, set: &Set, canvas: &mut Canvas<'_>) {
    let Set { wide, high, whole, broken, stands, walks, leaps } = set;
    for (row, blocks) in (0i32..).zip(&game.field) {
        for (column, block) in (0i32..).zip(blocks) {
            let Some(block) = block else { continue };
            let picture = match block.look {
                Look::Whole(look) => &whole[usize::from(look) % LOOKS],
                Look::Broken => broken,
            };
            let left = i32::from(block.falls) * high / i32::from(FALL);
            canvas.draw(picture, column * wide, row * high - left);
        }
    }
    let person = game.person;
    let part = |steps: u8, whole: &i32| i32::from(STRIDE.saturating_sub(steps)) * whole / i32::from(STRIDE);
    let mut x = person.column as i32 * wide;
    let mut picture = stands;
    if let Some((way, steps @ 2..)) = person.walk {
        x += if way == Way::Left { part(steps, wide) } else { -part(steps, wide) };
        picture = if steps % 2 == 0 { walks } else { stands };
    }
    let mut y = (person.row as i32 - 1) * high;
    match person.leap {
        Leap::Up(steps @ 1..) => {
            y += part(steps, high);
            picture = leaps;
        }
        Leap::Down(steps @ 1..) => y -= part(steps, high),
        _ => {}
    }
    for (column, row) in picture.dots() {
        let column = if person.faces == Way::Left { picture.width() - 1 - column } else { column };
        canvas.dot(x + column, y + row, Ink::Dark);
    }
}
