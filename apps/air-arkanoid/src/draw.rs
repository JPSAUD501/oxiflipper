// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_arcade::{Tilt, number};
use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use oxiflipper_kit::{Mark, draw_key};

use crate::{
    game::{Ball, Game},
    words::Words,
};

/// The Flipper leans, and the ball leaves the paddle with it.
pub const PICTURE: Drawing = drawing!(
    "#######.#######.#######.#######"
    "#######.#######.#######.#######"
    "#######.#######.#######.#######"
    "..............................."
    "#######.........#######.#######"
    "#######.........#######.#######"
    "#######.........#######.#######"
    "..............................."
    "............###................"
    "...........#####..............."
    "...........#####..............."
    "...........#####..............."
    "............###................"
    "..............................."
    "...##.........................."
    "...#######....................."
    ".....########.................."
    "..........########............."
    "...............#######........."
    "....................##........."
);

/// All of the display is the field, as in Momentum. `fps` is how many pictures there were in the last second.
pub fn game(game: &Game, fps: Option<u32>, words: &Words, canvas: &mut Canvas<'_>) {
    let shape = game.shape;
    let (width, height) = (shape.width as i32, shape.height as i32);
    for (left, top) in game.bricks() {
        canvas.fill(Area::new(left as i32, top as i32, shape.length as i32, shape.depth as i32), Ink::Dark);
    }
    // Letters go under the ball, and between the wall and where it waits.
    if let Some(fps) = fps {
        canvas.write(number(fps).as_str(), 1, height - 17, Align::Left, Weight::Regular);
    }
    let (x, y) = match game.ball {
        Ball::Waiting => {
            draw_key(canvas, (Mark::Ok, words.throw), width / 2, height - 26, Align::Center);
            (game.paddle, shape.rest())
        }
        Ball::Flying { x, y, .. } => (x, y),
    };
    let length = shape.paddle as i32;
    canvas.fill(Area::new(game.paddle as i32 - length / 2, height - 4, length, 3), Ink::Dark);
    disc(x as i32, y as i32, 2, canvas);
}

/// All dots that are less than half a dot farther than this.
fn disc(x: i32, y: i32, radius: i32, canvas: &mut Canvas<'_>) {
    for (across, down) in square(radius) {
        if across * across + down * down <= radius * radius + 1 {
            canvas.dot(x + across, y + down, Ink::Dark);
        }
    }
}

fn square(radius: i32) -> impl Iterator<Item = (i32, i32)> {
    (-radius..=radius).flat_map(move |down| (-radius..=radius).map(move |across| (across, down)))
}

/// A bubble that goes to the side that is down, and is at the edge with 45 degrees.
pub fn tilt(tilt: Tilt, words: &Words, canvas: &mut Canvas<'_>) {
    const EDGE: i32 = 28;
    const BUBBLE: i32 = 5;
    let (x, y) = if canvas.is_portrait() { (32, 40) } else { (32, 32) };
    for (across, down) in square(EDGE) {
        let far = across * across + down * down;
        let is_edge = far <= EDGE * EDGE + EDGE && far > EDGE * EDGE - EDGE;
        let is_cross = (across == 0 || down == 0) && far <= 9;
        if is_edge || is_cross {
            canvas.dot(x + across, y + down, Ink::Dark);
        }
    }
    let at = |angle: i32| angle.clamp(-450, 450) * (EDGE - BUBBLE) / 450;
    let (mut across, mut down) = (at(tilt.right), at(tilt.down));
    // It stays in the round.
    while across * across + down * down > (EDGE - BUBBLE) * (EDGE - BUBBLE) {
        (across, down) = (across - across.signum(), down - down.signum());
    }
    disc(x + across, y + down, BUBBLE, canvas);

    let angle = |angle: i32| Line::from_format(format_args!("{}°", angle / 10));
    let (left, top) = if canvas.is_portrait() { (4, 82) } else { (68, 12) };
    let right = canvas.width() - 4;
    for (row, (name, value)) in
        [(words.to_the_right, tilt.right), (words.towards_you, tilt.down)].into_iter().enumerate()
    {
        let y = top + row as i32 * (LINE + 6);
        canvas.write(name, left, y, Align::Left, Weight::Regular);
        canvas.write(angle(value).as_str(), right, y, Align::Right, Weight::Bold);
    }
}
