// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Area, Canvas, Drawing, Ink, drawing};

use crate::game::{Cell, End, Game, HEIGHT, Place, WIDTH, Walker};

const SIZE: i32 = 10;

const BOX: Drawing = drawing!(
    "#########."
    "##.....##."
    "#.#...#.#."
    "#..#.#..#."
    "#...#...#."
    "#..#.#..#."
    "#.#...#.#."
    "##.....##."
    "#########."
    ".........."
);
const WALL: Drawing = drawing!(
    ".#######.."
    "#########."
    "##.###.##."
    "#########."
    "#########."
    "#########."
    "##.###.##."
    "#########."
    ".#######.."
    ".........."
);
const FLAG: Drawing = drawing!(
    "..##......"
    "..####...."
    "..######.."
    "..#######."
    "..#####..."
    "..###....."
    "..#......."
    "..#......."
    ".####....."
    ".........."
);
const DUCK: Drawing = drawing!(
    "....###..."
    "...#####.."
    "...##.####"
    "...#####.."
    "#...###..."
    "##.#####.."
    "#########."
    "#########."
    ".#######.."
    "...#.#...."
);
const CAT: Drawing = drawing!(
    ".#.....#.."
    ".##...##.."
    ".#.###.#.."
    ".#.....#.."
    ".#..#.##.."
    ".#..#.##.."
    ".#.....#.."
    ".#..##.#.."
    "..#####..."
    ".........."
);
/// The one that swallowed another.
const FAT_CAT: Drawing = drawing!(
    "##......##"
    "###....###"
    "##########"
    "##########"
    "###.##.###"
    "###.##.###"
    "##########"
    "###....###"
    "##########"
    ".########."
);
/// It grows until it goes off.
const BOMBS: [Drawing; 3] = [
    drawing!(
        ".........."
        "......#..."
        ".....#...."
        "...###...."
        "..#####..."
        "..#.###..."
        "..#####..."
        "...###...."
        ".........."
        ".........."
    ),
    drawing!(
        "......##.."
        ".....#...."
        "...###...."
        "..#####..."
        ".#######.."
        ".#.#####.."
        ".#.#####.."
        "..#####..."
        "...###...."
        ".........."
    ),
    drawing!(
        "...####..."
        ".########."
        ".########."
        "##########"
        "##.#######"
        "##.#######"
        "###.######"
        ".########."
        ".########."
        "...####..."
    ),
];
const BLAST: Drawing = drawing!(
    "#...#...#."
    ".#..#..#.."
    "..#.#.#..."
    "...###...."
    "####.####."
    "...###...."
    "..#.#.#..."
    ".#..#..#.."
    "#...#...#."
    ".........."
);

/// What a cell shows of what is there.
struct Tile<'a> {
    drawing: &'a Drawing<'a>,
    is_mirrored: bool,
    is_upside_down: bool,
}

impl<'a> Tile<'a> {
    const fn of(drawing: &'a Drawing<'a>) -> Self {
        Self { drawing, is_mirrored: false, is_upside_down: false }
    }
}

/// Each cell shows one thing. `end` is there when the game is over.
pub fn draw(game: &Game, end: Option<End>, canvas: &mut Canvas<'_>) {
    let is_portrait = canvas.is_portrait();
    // Held the other way, the field is on its side: its rows are columns.
    let (columns, rows) = if is_portrait { (HEIGHT, WIDTH) } else { (WIDTH, HEIGHT) };
    let area = canvas.area().center(SIZE * i32::from(columns), SIZE * i32::from(rows));
    for (column, row) in (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row))) {
        let place = if is_portrait { Place { x: row, y: column } } else { Place { x: column, y: row } };
        let Some(tile) = tile(game, place, end, is_portrait) else { continue };
        let (x, y) = (area.x + i32::from(column) * SIZE, area.y + i32::from(row) * SIZE);
        for (dx, dy) in tile.drawing.dots() {
            let dx = if tile.is_mirrored { SIZE - 1 - dx } else { dx };
            let dy = if tile.is_upside_down { SIZE - 1 - dy } else { dy };
            canvas.dot(x + dx, y + dy, Ink::Dark);
        }
        // The duck stands over the bomb that it left, so a corner of the cell says that there is one.
        if place == game.duck.place && game.bombs.iter().any(|bomb| bomb.place == place) {
            canvas.fill(Area::new(x + 5, y + 5, 5, 5), Ink::Clear);
            canvas.select(Area::new(x + 6, y + 6, 4, 4));
        }
    }
}

fn tile(game: &Game, place: Place, end: Option<End>, is_portrait: bool) -> Option<Tile<'static>> {
    let looks = |walker: &Walker, drawing| Tile {
        is_mirrored: !if is_portrait { walker.looks_down } else { walker.looks_right },
        ..Tile::of(drawing)
    };
    let is_blast = |place| game.blasts.iter().any(|blast| blast.place.blast().any(|at| at == place));
    if place == game.duck.place {
        // One that lost lies on its back, whatever else is there.
        return Some(Tile { is_upside_down: end == Some(End::Died), ..looks(&game.duck, &DUCK) });
    }
    if let Some(enemy) = game.enemies.iter().find(|enemy| enemy.walker.place == place) {
        return Some(looks(&enemy.walker, if enemy.swallowed > 0 { &FAT_CAT } else { &CAT }));
    }
    match game.cell(place) {
        Cell::Wall => return Some(Tile::of(&WALL)),
        Cell::Box => return Some(Tile::of(&BOX)),
        Cell::Free => {}
    }
    if let Some(bomb) = game.bombs.iter().find(|bomb| bomb.place == place) {
        return BOMBS.get(usize::from(bomb.stage)).map(Tile::of);
    }
    if is_blast(place) {
        return Some(Tile::of(&BLAST));
    }
    (place == game.exit).then(|| Tile::of(&FLAG))
}
