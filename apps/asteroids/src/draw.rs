// SPDX-License-Identifier: GPL-3.0-only

use core::f32::consts::FRAC_PI_4;

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use crate::{
    game::{Drone, GIFT_WAITS, Game, Gift, HEIGHT, Kind, Rock, Ship},
    words::Words,
};

type Point = (f32, f32);

const SHIP: [Point; 3] = [(-3.0, -3.0), (0.0, 6.0), (3.0, -3.0)];
const FLAME: [Point; 3] = [(-1.5, -3.0), (0.0, -6.0), (1.5, -3.0)];
const DRONE: [Point; 3] = [(-2.0, -2.0), (0.0, 4.0), (2.0, -2.0)];
const SPARE: Drawing = drawing!(
    "..#.."
    "..#.."
    ".#.#."
    ".#.#."
    "#####"
);

const fn picture(kind: Kind) -> &'static Drawing<'static> {
    match kind {
        Kind::Shield => {
            const {
                &drawing!(
                    "#######"
                    "#.....#"
                    "#.....#"
                    "#.....#"
                    ".#...#."
                    "..#.#.."
                    "...#..."
                )
            }
        }
        Kind::Ship => {
            const {
                &drawing!(
                    ".##.##."
                    "#######"
                    "#######"
                    "#######"
                    ".#####."
                    "..###.."
                    "...#..."
                )
            }
        }
        Kind::Burst => {
            const {
                &drawing!(
                    "...#..."
                    "...#..."
                    ".#.#.#."
                    ".#...#."
                    ".#.#.#."
                    "...#..."
                    "...#..."
                )
            }
        }
        Kind::Bomb => {
            const {
                &drawing!(
                    "....##."
                    "...#..."
                    ".####.."
                    "######."
                    "######."
                    "######."
                    ".####.."
                )
            }
        }
        Kind::Drone => {
            const {
                &drawing!(
                    "...#..."
                    "...#..."
                    "..#.#.."
                    "..#.#.."
                    ".#.#.#."
                    ".#...#."
                    "#######"
                )
            }
        }
    }
}

/// `picked` is what the ship has just got.
pub fn draw(game: &Game, picked: Option<Kind>, words: &Words, canvas: &mut Canvas<'_>) {
    // The number comes before all that flies over it.
    canvas.write(number(game.score).as_str(), 1, 1, Align::Left, Weight::Regular);
    for at in 1..=i32::from(game.spare) {
        canvas.draw(&SPARE, canvas.width() - 6 * at, 1);
    }
    draw_what_is_left(game, canvas);

    let space = Space { is_upright: canvas.is_portrait() };
    for gift in game.gifts.iter().filter(|gift| !gift.is_used) {
        draw_gift(gift, space, canvas);
    }
    for bullet in &game.bullets {
        let (x, y) = space.place((bullet.body.x, bullet.body.y));
        canvas.fill(Area::new(x - 1, y, 3, 1), Ink::Dark);
        canvas.fill(Area::new(x, y - 1, 1, 3), Ink::Dark);
    }
    for rock in &game.rocks {
        draw_rock(rock, space, canvas);
    }
    if let Some(Drone { body, heading, .. }) = &game.drone {
        space.shape((body.x, body.y), &DRONE.map(|point| turn(point, *heading)), canvas);
        let (x, y) = space.place((body.x, body.y));
        canvas.dot(x, y, Ink::Dark);
    }
    draw_ship(game, space, canvas);
    if let Some(kind) = picked {
        draw_name(words.gift(kind), space.place((game.ship.body.x, game.ship.body.y)).1, canvas);
    }
}

/// What the ship has just got, in the half where the ship is not, so that it hides nothing that is about to hit it.
fn draw_name(name: &str, ship: i32, canvas: &mut Canvas<'_>) {
    let (middle, length) = (canvas.width() / 2, Weight::Regular.width(name));
    let y = if ship > canvas.height() / 2 { LINE + 4 } else { canvas.height() - 7 - LINE };
    canvas.fill(Area::new(middle - length / 2 - 2, y - 2, length + 4, LINE + 2), Ink::Clear);
    canvas.write(name, middle, y, Align::Center, Weight::Regular);
}

pub fn number(score: u32) -> Line {
    Line::from_format(format_args!("{score}"))
}

/// Where things are on a picture that is taller than wide: the space itself does not turn.
#[derive(Clone, Copy)]
struct Space {
    is_upright: bool,
}

impl Space {
    fn place(self, (x, y): Point) -> (i32, i32) {
        let (x, y) = (x as i32, y as i32);
        if self.is_upright { (HEIGHT as i32 - 1 - y, x) } else { (x, y) }
    }

    fn offset(self, (x, y): Point) -> (i32, i32) {
        if self.is_upright { (nearest(-y), nearest(x)) } else { (nearest(x), nearest(y)) }
    }

    /// Lines from each point to the next one, and back to the first. The points are from the middle, and what is
    /// around it stays the same wherever it flies.
    fn shape(self, middle: Point, points: &[Point], canvas: &mut Canvas<'_>) {
        for (from, to) in points.iter().zip(points.iter().cycle().skip(1)) {
            self.line(middle, *from, *to, canvas);
        }
    }

    fn line(self, middle: Point, from: Point, to: Point, canvas: &mut Canvas<'_>) {
        let (x, y) = self.place(middle);
        let ((x1, y1), (x2, y2)) = (self.offset(from), self.offset(to));
        draw_line((x + x1, y + y1), (x + x2, y + y2), canvas);
    }
}

fn nearest(place: f32) -> i32 {
    (if place < 0.0 { place - 0.5 } else { place + 0.5 }) as i32
}

/// Bresenham's, with both ends.
fn draw_line((mut x, mut y): (i32, i32), to: (i32, i32), canvas: &mut Canvas<'_>) {
    let (wide, high) = ((to.0 - x).abs(), (to.1 - y).abs());
    let mut error = wide - high;
    loop {
        canvas.dot(x, y, Ink::Dark);
        if (x, y) == to {
            return;
        }
        let twice = 2 * error;
        if twice > -high {
            error -= high;
            x += (to.0 - x).signum();
        }
        if twice < wide {
            error += wide;
            y += (to.1 - y).signum();
        }
    }
}

/// From a thing that looks down to one that looks where `heading` points to.
fn turn((x, y): Point, (across, down): Point) -> Point {
    (x * down + y * across, y * down - x * across)
}

fn draw_ship(game: &Game, space: Space, canvas: &mut Canvas<'_>) {
    let Ship { body, .. } = &game.ship;
    let middle = (body.x, body.y);
    let points = SHIP.map(|point| turn(point, game.ship.heading()));
    let Some(wreck) = game.wreck() else {
        space.shape(middle, &points, canvas);
        if game.is_pushing {
            space.shape(middle, &FLAME.map(|point| turn(point, game.ship.heading())), canvas);
        }
        if game.uses(Kind::Shield) {
            draw_circle(space.place(middle), 8, canvas);
        }
        return;
    };
    // Its three sides fly apart.
    for (from, to) in points.iter().zip(points.iter().cycle().skip(1)) {
        let (dx, dy) = ((from.0 + to.0) * wreck * 2.0, (from.1 + to.1) * wreck * 2.0);
        space.line(middle, (from.0 + dx, from.1 + dy), (to.0 + dx, to.1 + dy), canvas);
    }
}

/// As Bresenham draws one: an eighth, and the others are like it.
fn draw_circle((x, y): (i32, i32), size: i32, canvas: &mut Canvas<'_>) {
    let (mut across, mut down, mut error) = (size, 0, 1 - size);
    while across >= down {
        for (dx, dy) in [(across, down), (down, across)] {
            for (dx, dy) in [(dx, dy), (-dx, dy), (dx, -dy), (-dx, -dy)] {
                canvas.dot(x + dx, y + dy, Ink::Dark);
            }
        }
        down += 1;
        across -= i32::from(error >= 0);
        error += 2 * down + 1 - if error < 0 { 0 } else { 2 * across };
    }
}

/// A circle of eight points, each a little nearer or further. Which ones is always the same for a rock.
fn draw_rock(rock: &Rock, space: Space, canvas: &mut Canvas<'_>) {
    let mut shape = rock.shape;
    let mut points = [(0.0, 0.0); 8];
    let (sin, cos) = (libm::sinf(rock.angle), libm::cosf(rock.angle));
    for (at, point) in points.iter_mut().enumerate() {
        shape = next_shape(shape);
        let far = rock.size * (0.7 + f32::from(shape) / 255.0 * 0.6);
        let angle = FRAC_PI_4 * at as f32;
        *point = turn((libm::sinf(angle) * far, libm::cosf(angle) * far), (-sin, cos));
    }
    space.shape((rock.body.x, rock.body.y), &points, canvas);
}

/// The shift register that gives Momentum's rocks their shape.
const fn next_shape(shape: u8) -> u8 {
    let next = shape >> 1 ^ if shape & 1 == 1 { 0b1100_0111 } else { 0 };
    next ^ next << 7
}

/// In a box, so that nobody takes it for a rock. It blinks before it goes away.
fn draw_gift(gift: &Gift, space: Space, canvas: &mut Canvas<'_>) {
    const HALF: i32 = 5;
    if gift.left < GIFT_WAITS / 2 && gift.left % 8 < 2 {
        return;
    }
    let (x, y) = space.place((gift.x, gift.y));
    // The ship gets it from a little further away, so it can be moved to where all of it is in sight.
    let x = x.clamp(HALF, canvas.width() - 1 - HALF);
    let y = y.clamp(LINE + HALF, canvas.height() - 1 - HALF);
    canvas.outline(Area::new(x - HALF, y - HALF, 2 * HALF + 1, 2 * HALF + 1));
    canvas.draw(picture(gift.kind), x - 3, y - 3);
}

/// How long the shield and the rapid fire still work, at the bottom.
fn draw_what_is_left(game: &Game, canvas: &mut Canvas<'_>) {
    const LONGEST: i32 = 20;
    const SHIELD: Drawing = drawing!("#####" "#...#" "#...#" ".#.#." "..#..");
    const BURST: Drawing = drawing!("..#.." "#.#.#" "#...#" "#.#.#" "..#..");
    for gift in game.gifts.iter().filter(|gift| gift.is_used) {
        let (picture, x) = match gift.kind {
            Kind::Shield => (&SHIELD, 1),
            Kind::Burst => (&BURST, canvas.width() - 8 - LONGEST),
            Kind::Ship | Kind::Bomb | Kind::Drone => continue,
        };
        let y = canvas.height() - 6;
        let length = LONGEST * i32::from(gift.left) / i32::from(gift.kind.lasts());
        canvas.draw(picture, x, y);
        canvas.fill(Area::new(x + 7, y + 1, length, 3), Ink::Dark);
    }
}
