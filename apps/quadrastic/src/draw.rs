// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_arcade::number;
use oxiflipper_design::{Align, Canvas, Drawing, Ink, Weight, drawing};

use crate::game::{DOT, Game, HEIGHT, Place, START, WIDTH};

const PLAYER: Drawing = drawing!("######" "#....#" "#....#" "#....#" "#....#" "######");
const ENEMY: Drawing = drawing!("#.#.#." ".#.#.#" "#.#.#." ".#.#.#" "#.#.#." ".#.#.#");
const TARGET: Drawing = drawing!(".#." "###" ".#.");

pub const PICTURE: Drawing = drawing!(
    "............................."
    ".......................#.#.#."
    "........................#.#.#"
    ".......................#.#.#."
    "............#...........#.#.#"
    "...........###.........#.#.#."
    "............#...........#.#.#"
    "............................."
    "............................."
    "#.#.#........................"
    ".#.#.#......######..........."
    "#.#.#.......#....#..........."
    ".#.#.#......#....#..........."
    "#.#.#.......#....#..........."
    ".#.#.#......#....#..........."
    "............######..........."
    "............................."
);

/// How long the ring around a new target takes to close, in steps, and how far out it begins.
const CLOSES: u32 = 30;
const RING: i32 = 10;

pub fn draw(game: &Game, canvas: &mut Canvas<'_>) {
    let is_portrait = canvas.is_portrait();
    // In portrait the field is on its side.
    let seen = |place: Place| {
        let (x, y) = (i32::from(place.x / DOT), i32::from(place.y / DOT));
        if is_portrait { (y, x) } else { (x, y) }
    };
    // It is under all of the field, so what moves goes over it.
    canvas.write(number(game.score).as_str(), canvas.width() / 2, 1, Align::Center, Weight::Bold);

    let (x, y) = seen(game.target);
    let age = game.steps - game.target_since;
    if age < CLOSES {
        ring(x, y, (RING - RING * age as i32 / CLOSES as i32).max(2), canvas);
        canvas.dot(x, y, Ink::Dark);
    } else {
        canvas.draw(&TARGET, x - 1, y - 1);
    }

    for (x, y) in game.enemies().map(seen) {
        canvas.draw(&ENEMY, x - 3, y - 3);
    }
    if game.steps < START {
        // Two of them come from the ends, and are one in the middle.
        let on = i16::try_from(game.steps).unwrap_or(0) * (WIDTH / 2 - 3) / START as i16 + 3;
        for x in [on, WIDTH - on] {
            let (x, y) = seen(Place { x: x * DOT, y: HEIGHT / 2 * DOT });
            canvas.draw(&PLAYER, x - 3, y - 3);
        }
    } else {
        let (x, y) = seen(game.player);
        canvas.draw(&PLAYER, x - 3, y - 3);
    }
}

fn ring(x: i32, y: i32, radius: i32, canvas: &mut Canvas<'_>) {
    for down in -radius..=radius {
        for across in -radius..=radius {
            let far = across * across + down * down;
            if far <= radius * radius + radius && far > radius * radius - radius {
                canvas.dot(x + across, y + down, Ink::Dark);
            }
        }
    }
}
