// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use crate::{
    game::{Game, LIVES, PERSON, Place, SHOTS, START, WALL},
    words::Words,
};

/// How much of the display the field takes, from the person to the zombies. What counts has the rest, so no zombie
/// walks behind it.
const LONG: i32 = 96;

/// Where on the display this is. The way to the wall is as long as in Momentum, where it has the whole display, and here
/// it is only drawn shorter.
const fn shown(along: i32) -> i32 {
    if along <= WALL { along } else { WALL + (along - WALL) * (LONG - 2 - WALL) / (START - WALL) }
}

/// From the side, on its way to the left.
pub const ZOMBIE: Drawing = drawing!(
    "...###."
    "...###."
    "....#.."
    "######."
    "...###."
    "...###."
    "..#..#."
    ".#...#."
);
const STEPPING: Drawing = drawing!(
    "...###."
    "...###."
    "....#.."
    "######."
    "...###."
    "...###."
    "...##.."
    "...##.."
);
/// From the front, on its way down.
const COMING: Drawing = drawing!(
    "...##..."
    "..####.."
    "...##..."
    "########"
    "#.####.#"
    "#.####.#"
    "..#..#.."
    "..#....."
);
const STEPPING_DOWN: Drawing = drawing!(
    "...##..."
    "..####.."
    "...##..."
    "########"
    "#.####.#"
    "#.####.#"
    "..#..#.."
    ".....#.."
);
/// With the gun to the right, at the height of its middle.
const PERSON_ASIDE: Drawing = drawing!(
    "..##....."
    ".####...."
    "..##....."
    ".#####..."
    ".########"
    ".####...."
    "..##....."
    ".#..#...."
    ".#..#...."
);
/// From above, with the gun up.
const PERSON_ABOVE: Drawing = drawing!(
    "....#...."
    "....#...."
    "....#...."
    ".#..#..#."
    ".#.###.#."
    ".#######."
    "..#####.."
    "...###..."
);
const HEART: Drawing = drawing!(
    ".##.##."
    "#######"
    "#######"
    ".#####."
    "..###.."
    "...#..."
);
const SHOT: Drawing = drawing!(".###." "#####" "#####" "#####" ".###.");

pub fn draw(game: &Game, words: &Words, canvas: &mut Canvas<'_>) {
    let mut area = canvas.area();
    if canvas.is_portrait() {
        let field = area.take_bottom(LONG);
        draw_field(game, &mut canvas.part(field));
        draw_tall_counts(game, words, &mut canvas.part(area));
    } else {
        let field = area.take_left(LONG);
        draw_field(game, &mut canvas.part(field));
        draw_wide_counts(game, words, &mut canvas.part(area));
    }
}

/// The zombies come from the right, or from the top.
fn draw_field(game: &Game, canvas: &mut Canvas<'_>) {
    let (width, height) = (canvas.width(), canvas.height());
    let is_tall = canvas.is_portrait();
    canvas.outline(canvas.area());
    for across in 0..if is_tall { width } else { height } {
        // Two rows of bricks.
        let joint = across % 8;
        for (along, is_dark) in [(0, true), (1, joint == 2), (2, true), (3, joint == 6), (4, true)] {
            let along = WALL - 4 + along;
            let (x, y) = if is_tall { (across, height - 1 - along) } else { (along, across) };
            if is_dark {
                canvas.dot(x, y, Ink::Dark);
            }
        }
    }
    if is_tall {
        canvas.draw(&PERSON_ABOVE, game.person - 4, height - PERSON - 4);
    } else {
        canvas.draw(&PERSON_ASIDE, PERSON - 7, game.person - 4);
    }
    for Place { along, across } in game.zombies.into_iter().flatten() {
        let is_stepping = along % 4 < 2;
        let along = shown(along);
        if is_tall {
            canvas.draw(if is_stepping { &STEPPING_DOWN } else { &COMING }, across, height - along - 8);
        } else {
            canvas.draw(if is_stepping { &STEPPING } else { &ZOMBIE }, along, across);
        }
    }
    for Place { along, across } in game.shots.into_iter().flatten() {
        let along = shown(along);
        let (x, y) = if is_tall { (across, height - 1 - along) } else { (along, across) };
        canvas.draw(&SHOT, x - 2, y - 2);
    }
}

pub fn count(count: u16) -> Line {
    Line::from_format(format_args!("{count}"))
}

fn draw_wide_counts(game: &Game, words: &Words, canvas: &mut Canvas<'_>) {
    let middle = canvas.width() / 2;
    canvas.write(count(game.points).as_str(), middle, 1, Align::Center, Weight::Bold);
    draw_heart(game, 3, 18, canvas);
    canvas.write(count(game.lives).as_str(), 13, 17, Align::Left, Weight::Regular);
    if game.is_empty() {
        canvas.write(words.hold, middle, 34, Align::Center, Weight::Regular);
        canvas.write("OK", middle, 34 + LINE, Align::Center, Weight::Bold);
    } else {
        draw_shots(game, middle - 9, 34, 5, canvas);
    }
}

fn draw_tall_counts(game: &Game, words: &Words, canvas: &mut Canvas<'_>) {
    draw_heart(game, 1, 3, canvas);
    canvas.write(count(game.lives).as_str(), 11, 2, Align::Left, Weight::Regular);
    canvas.write(count(game.points).as_str(), canvas.width() - 1, 2, Align::Right, Weight::Bold);
    if game.is_empty() {
        canvas.write(words.hold_ok, canvas.width() / 2, 4 + LINE, Align::Center, Weight::Regular);
    } else {
        draw_shots(game, 12, 7 + LINE, SHOTS, canvas);
    }
}

/// It runs out from the top. The first lives fill it, and those from a reload are only in the number.
fn draw_heart(game: &Game, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    let gone = HEART.height() - (i32::from(game.lives.min(LIVES)) * HEART.height() + 19) / i32::from(LIVES);
    for (column, row) in HEART.dots() {
        let is_edge = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(right, down)| {
            // Outside of the picture is clear too.
            !HEART.is_dark(column + right, row + down)
        });
        if row >= gone || is_edge {
            canvas.dot(x + column, y + row, Ink::Dark);
        }
    }
}

/// Those that are left, in rows of this many.
fn draw_shots(game: &Game, x: i32, y: i32, wide: usize, canvas: &mut Canvas<'_>) {
    for at in 0..SHOTS - game.used {
        let (column, row) = ((at % wide) as i32, (at / wide) as i32);
        canvas.fill(Area::new(x + 4 * column, y + 7 * row, 2, 5), Ink::Dark);
    }
}
