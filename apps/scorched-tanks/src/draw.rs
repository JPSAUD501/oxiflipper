// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing, numerals_width};

use crate::{
    Burst,
    game::{COLUMNS, Game, Side},
    words::Words,
};

/// The tanks are drawn after those of Momentum's game. The one on the left is the same, turned around.
const TANK: Drawing = drawing! {
    "..###...."
    "..####..."
    "#########"
    "#########"
    ".#######."
};
const NARROW_TANK: Drawing = drawing! {
    "..##..."
    "..###.."
    "#######"
    "#######"
    ".#####."
};
const BANG: Drawing = drawing! {
    "#...#...#"
    ".#..#..#."
    "..#...#.."
    "........."
    "##.....##"
    "........."
    "..#...#.."
    ".#..#..#."
    "#...#...#"
};
/// The shot is over the display, about here.
const ABOVE: Drawing = drawing! {
    "..#.."
    ".###."
    "#####"
};
const TO_RIGHT: Drawing = drawing! {
    "#.."
    ".#."
    "..#"
    ".#."
    "#.."
};
const TO_LEFT: Drawing = drawing! {
    "..#"
    ".#."
    "#.."
    ".#."
    "..#"
};

/// Where the field is on the display.
#[derive(Clone, Copy)]
struct Field {
    /// How many columns of the field are in one of the display.
    across: i32,
    top: i32,
    /// Where the words end. What is left of a shot does not go over them.
    words: i32,
    tank: &'static Drawing<'static>,
}

const WIDE: Field = Field { across: 1, top: 0, words: 0, tank: &TANK };
/// Half as wide, with every height as it is, so the hills are steep, and the sky is high enough for nearly any shot.
const TALL: Field = Field { across: 2, top: 64, words: 62, tank: &NARROW_TANK };

pub fn draw(game: &Game, burst: Option<&Burst>, words: &Words, canvas: &mut Canvas<'_>) {
    let (field, write): (_, fn(&Game, &Words, &mut Canvas<'_>)) =
        if canvas.is_portrait() { (TALL, write_tall) } else { (WIDE, write_wide) };
    // Nothing can be aimed while a shot flies, so all of the sky is for it.
    if !game.is_flying() {
        write(game, words, canvas);
    }
    field.draw(game, burst, canvas);
    if let Some((x, _)) = game.shot().filter(|(_, y)| field.row(*y) < 0) {
        canvas.draw(&ABOVE, x / field.across - ABOVE.width() / 2, 1);
    }
}

pub fn angle(game: &Game) -> Line {
    Line::from_format(format_args!("{}°", game.tank(game.turn).angle))
}

pub fn power(game: &Game) -> Line {
    Line::from_format(format_args!("{}%", game.tank(game.turn).power))
}

/// Over the one whose turn it is, how it is aimed, and over the other one the wind. The hill is between them.
fn write_wide(game: &Game, words: &Words, canvas: &mut Canvas<'_>) {
    const EDGE: i32 = 2;
    let right = canvas.width() - EDGE;
    let (aim, align, wind, wind_align) = match game.turn {
        Side::Left => (EDGE, Align::Left, right, Align::Right),
        Side::Right => (right, Align::Right, EDGE, Align::Left),
    };
    canvas.write(words.players[game.turn as usize], aim, 1, align, Weight::Bold);
    let line = Line::from_format(format_args!("{}  {}", angle(game).as_str(), power(game).as_str()));
    canvas.write(line.as_str(), aim, 1 + LINE, align, Weight::Regular);
    canvas.write(wind_name(game, words), wind, 1, wind_align, Weight::Regular);
    let x = if game.turn == Side::Left { right - wind_width(game) } else { EDGE };
    draw_wind(game, x, 3 + LINE, canvas);
}

fn write_tall(game: &Game, words: &Words, canvas: &mut Canvas<'_>) {
    const EDGE: i32 = 2;
    let right = canvas.width() - EDGE;
    let (x, align) = if game.turn == Side::Left { (EDGE, Align::Left) } else { (right, Align::Right) };
    canvas.write(words.players[game.turn as usize], x, 1, align, Weight::Bold);
    let power = Line::from_format(format_args!("{}", game.tank(game.turn).power));
    // The digits have no large "%".
    for (name, value, unit, y) in [(words.angle, angle(game), "", 14), (words.power, power, "%", 32)] {
        canvas.write(name, EDGE, y + 7, Align::Left, Weight::Regular);
        canvas.write(unit, right, y + 7, Align::Right, Weight::Bold);
        let value = value.as_str();
        canvas.write_numerals(value, right - Weight::Bold.width(unit) - numerals_width(value), y);
    }
    canvas.write(wind_name(game, words), EDGE, 51, Align::Left, Weight::Regular);
    draw_wind(game, right - wind_width(game), 53, canvas);
}

const APART: i32 = 5;

const fn wind_name(game: &Game, words: &Words) -> &'static str {
    if game.wind == 0 { words.no_wind } else { words.wind }
}

fn wind_width(game: &Game) -> i32 {
    i32::from(game.wind.unsigned_abs()) * APART - 2
}

/// One arrow for each step of it, the way it blows.
fn draw_wind(game: &Game, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    let arrow = if game.wind < 0 { &TO_LEFT } else { &TO_RIGHT };
    for at in 0..i32::from(game.wind.unsigned_abs()) {
        canvas.draw(arrow, x + at * APART, y);
    }
}

impl Field {
    fn draw(&self, game: &Game, burst: Option<&Burst>, canvas: &mut Canvas<'_>) {
        let lost = burst.filter(|burst| burst.is_hit).map(|_| game.turn.other());
        self.draw_ground(game, canvas);
        for side in [Side::Left, Side::Right] {
            if lost != Some(side) {
                self.draw_tank(game, side, canvas);
            }
        }
        let sky = if game.is_flying() { 0 } else { self.words };
        for (x, y) in game.trail().map(|(x, y)| (x / self.across, self.row(y))).filter(|(_, y)| *y >= sky) {
            canvas.dot(x, y, Ink::Dark);
        }
        if let Some((x, y)) = game.shot() {
            canvas.fill(Area::new(x / self.across - 1, self.row(y) - 1, 3, 3), Ink::Dark);
        }
        if let Some(Burst { at: (x, y), .. }) = burst {
            canvas.draw(&BANG, x / self.across - BANG.width() / 2, self.row(*y) - BANG.height() / 2);
        }
    }

    const fn row(&self, y: i32) -> i32 {
        self.top + y
    }

    /// The highest of the columns that are one here.
    fn ground(&self, game: &Game, x: i32) -> i32 {
        let columns = x * self.across..(x + 1) * self.across;
        let highest = columns.filter_map(|column| usize::try_from(column).ok()).map(|column| game.ground(column)).min();
        self.row(highest.unwrap_or_default())
    }

    fn draw_ground(&self, game: &Game, canvas: &mut Canvas<'_>) {
        for x in 0..COLUMNS as i32 / self.across {
            let top = self.ground(game, x);
            // It is a line, so a step is drawn whole, on its lower side.
            let next = |x: i32| if (0..canvas.width()).contains(&x) { self.ground(game, x) } else { top };
            let bottom = next(x - 1).max(next(x + 1)).max(top + 1);
            canvas.fill(Area::new(x, top, 1, bottom - top), Ink::Dark);
            for y in (bottom + 1..canvas.height()).filter(|y| y % 3 == 0 && (x + y) % 4 == 0) {
                canvas.dot(x, y, Ink::Dark);
            }
        }
    }

    fn draw_tank(&self, game: &Game, side: Side, canvas: &mut Canvas<'_>) {
        let x = i32::from(game.tank(side).x) / self.across;
        let size = Area::new(0, 0, self.tank.width(), self.tank.height());
        let place = Area { x: x - size.width / 2, y: self.ground(game, x) - size.height, ..size };
        // It stands in the ground where that is higher beside it.
        canvas.fill(place.inset(-1, 0), Ink::Clear);
        for (column, row) in self.tank.dots() {
            let column = if side == Side::Left { size.width - 1 - column } else { column };
            canvas.dot(place.x + column, place.y + row, Ink::Dark);
        }
        if side == game.turn {
            let ((x, y), (to_x, to_y)) = (game.place(side), game.muzzle());
            // One dot more than its longer way, so that there is no gap in it.
            let steps = (to_x - x).abs().max((to_y - y).abs()).max(1);
            for step in 0..=steps {
                let at =
                    |from: i32, to: i32| from + ((to - from) * step * 2 + steps * (to - from).signum()) / (2 * steps);
                canvas.dot(at(x, to_x) / self.across, self.row(at(y, to_y)), Ink::Dark);
            }
        }
    }
}
