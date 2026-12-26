// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing, numerals_width};

use crate::{
    level::{Kind, Level},
    run::{CELL, GROUND, PLAYER, PORTAL, Run, Shape},
};

const CUBE: Drawing = drawing! {
    "########"
    "#......#"
    "#.#..#.#"
    "#.#..#.#"
    "#......#"
    "#.####.#"
    "#......#"
    "########"
};
/// Its feet are on the side to which it falls.
const SHIP: Drawing = drawing! {
    "###....."
    "#..###.."
    "#..#..#."
    "#..####."
    "#......#"
    "########"
    "..#..#.."
    ".##.##.."
};
const CRASH: Drawing = drawing! {
    "#....#....#"
    ".#...#...#."
    "..#.....#.."
    "..........."
    "##.......##"
    "..........."
    "..#.....#.."
    ".#...#...#."
    "#....#....#"
};
const SPIKE: Drawing = drawing! {
    "...##..."
    "...##..."
    "..####.."
    "..####.."
    ".######."
    ".######."
    "########"
    "########"
};
/// What is in the middle of a portal.
const A_SHIP: Drawing = drawing! {
    "#..."
    "##.."
    "####"
    "####"
};
const A_CUBE: Drawing = drawing! {
    "####"
    "#..#"
    "#..#"
    "####"
};
const UP: Drawing = drawing! {
    ".##."
    "####"
    ".##."
    ".##."
};

/// Dots of the level for each one of the map.
const HALF: i32 = 2;
/// Upright what is behind the player is left out, and there is more of what comes.
const BEFORE: i32 = PLAYER - 8;

pub struct Scene<'a> {
    pub level: &'a Level,
    pub run: &'a Run,
    pub has_crashed: bool,
    /// What OK does, while the picture waits for it.
    pub hint: Option<&'a str>,
}

impl Scene<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        if canvas.is_portrait() { self.draw_tall(canvas) } else { self.draw_wide(canvas) }
    }

    fn draw_wide(&self, canvas: &mut Canvas<'_>) {
        let (width, height) = (canvas.width(), canvas.height());
        // What is there after a pause goes over the words, or it would come as a surprise.
        self.write_hint(3, canvas);
        self.draw_field(0, &mut canvas.part(Area::new(0, 0, width, GROUND + 1)));
        self.draw_way(Area::new(0, height - 4, width, 3), canvas);
    }

    /// The field is only as wide as the display, which is not far enough to see what comes. So all of it is over that,
    /// half as large.
    fn draw_tall(&self, canvas: &mut Canvas<'_>) {
        let (width, height) = (canvas.width(), canvas.height());
        let percent = Line::from_format(format_args!("{}", self.run.percent(self.level)));
        let numerals = numerals_width(percent.as_str());
        let x = (width - numerals - 8) / 2;
        canvas.write_numerals(percent.as_str(), x, 2);
        canvas.write("%", x + numerals + 2, 9, Align::Left, Weight::Bold);
        self.draw_way(Area::new(0, 20, width, 3), canvas);
        self.draw_map(&mut canvas.part(Area::new(0, 28, width, GROUND / HALF + 1)));
        self.write_hint(height - GROUND + 2, canvas);
        self.draw_field(BEFORE, &mut canvas.part(Area::new(0, height - GROUND - 2, width, GROUND + 1)));
    }

    /// How much of the level is gone.
    fn draw_way(&self, area: Area, canvas: &mut Canvas<'_>) {
        for x in (area.x..area.right()).step_by(2) {
            canvas.dot(x, area.y + 1, Ink::Dark);
        }
        let gone = area.width * i32::from(self.run.percent(self.level)) / 100;
        canvas.fill(Area { width: gone, ..area }, Ink::Dark);
    }

    fn write_hint(&self, y: i32, canvas: &mut Canvas<'_>) {
        let Some(hint) = self.hint else { return };
        let middle = canvas.width() / 2;
        let half = Weight::Bold.width(hint) / 2 + 3;
        canvas.fill(Area::new(middle - half, y - 2, 2 * half, LINE + 1), Ink::Clear);
        canvas.write(hint, middle, y, Align::Center, Weight::Bold);
    }

    /// Without the first dots of the display.
    fn draw_field(&self, before: i32, canvas: &mut Canvas<'_>) {
        let scrolled = self.run.scrolled() + before;
        canvas.fill(Area::new(0, GROUND, canvas.width(), 1), Ink::Dark);
        for thing in self.level.between(scrolled, canvas.width()) {
            let (x, y) = (thing.left(scrolled), thing.top());
            match thing.kind {
                Kind::Block => canvas.fill(Area::new(x, y, thing.right(scrolled) - x, CELL), Ink::Dark),
                _ if thing.is_portal() => draw_portal(thing.kind, x, y, canvas),
                kind => draw_spike(kind, x, y, canvas),
            }
        }
        let (x, y) = (PLAYER - before, self.run.top());
        if self.has_crashed {
            let (x, y) = (x - (CRASH.width() - CELL) / 2, y - (CRASH.height() - CELL) / 2);
            canvas.fill(Area::new(x, y, CRASH.width(), CRASH.height()), Ink::Clear);
            return canvas.draw(&CRASH, x, y);
        }
        canvas.fill(Area::new(x + 1, y + 1, CELL - 2, CELL - 2), Ink::Clear);
        match self.run.shape {
            Shape::Cube => canvas.draw(&CUBE, x, y),
            Shape::Ship => {
                for (column, row) in SHIP.dots() {
                    let row = if self.run.falls_up { CELL - 1 - row } else { row };
                    canvas.dot(x + column, y + row, Ink::Dark);
                }
            }
        }
    }

    fn draw_map(&self, canvas: &mut Canvas<'_>) {
        const CELL: i32 = crate::run::CELL / HALF;
        let scrolled = self.run.scrolled() + BEFORE;
        canvas.fill(Area::new(0, GROUND / HALF, canvas.width(), 1), Ink::Dark);
        for thing in self.level.between(scrolled, canvas.width() * HALF) {
            let place = |x: i32| x.div_euclid(HALF);
            let (x, y) = (place(thing.left(scrolled)), place(thing.top()));
            match thing.kind {
                Kind::Block => canvas.fill(Area::new(x, y, i32::from(thing.length) * CELL, CELL), Ink::Dark),
                _ if thing.is_portal() => {
                    let height = PORTAL * CELL;
                    frame(Area::new(x, y + CELL - height, CELL, height), canvas);
                }
                kind => draw_small_spike(kind, x, y, canvas),
            }
        }
        frame(Area::new((PLAYER - BEFORE) / HALF, self.run.top() / HALF, CELL, CELL), canvas);
    }
}

/// As [`Canvas::outline`], but some of it may be beside the display.
fn frame(area: Area, canvas: &mut Canvas<'_>) {
    canvas.fill(Area { height: 1, ..area }, Ink::Dark);
    canvas.fill(Area { y: area.bottom() - 1, height: 1, ..area }, Ink::Dark);
    canvas.fill(Area { width: 1, ..area }, Ink::Dark);
    canvas.fill(Area { x: area.right() - 1, width: 1, ..area }, Ink::Dark);
}

fn draw_portal(kind: Kind, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    let height = PORTAL * CELL;
    let top = y + CELL - height;
    frame(Area::new(x, top, CELL, height), canvas);
    let (x, y) = (x + 2, top + (height - A_CUBE.height()) / 2);
    match kind {
        Kind::ToShip => canvas.draw(&A_SHIP, x, y),
        Kind::ToCube => canvas.draw(&A_CUBE, x, y),
        Kind::FallUp => canvas.draw(&UP, x, y),
        _ => UP.dots().for_each(|(column, row)| canvas.dot(x + column, y + UP.height() - 1 - row, Ink::Dark)),
    }
}

/// The point is where its name says.
fn draw_spike(kind: Kind, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    for dot in SPIKE.dots() {
        let (column, row) = turned(kind, dot, CELL);
        canvas.dot(x + column, y + row, Ink::Dark);
    }
}

fn draw_small_spike(kind: Kind, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    const SMALL: Drawing = drawing!(".##." ".##." "####" "####");
    for dot in SMALL.dots() {
        let (column, row) = turned(kind, dot, SMALL.width());
        canvas.dot(x + column, y + row, Ink::Dark);
    }
}

const fn turned(kind: Kind, (column, row): (i32, i32), size: i32) -> (i32, i32) {
    match kind {
        Kind::SpikeDown => (column, size - 1 - row),
        Kind::SpikeLeft => (row, column),
        Kind::SpikeRight => (size - 1 - row, column),
        _ => (column, row),
    }
}
