// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, numerals_width};

use crate::{
    art::{BANG, COIN, FLYING, MARK, ROCKET, RUNNING, SCIENTIST, SCIENTIST_DOWN},
    words::Words,
    world::{FLYER, IN_SIGHT, OnWall, Place, World},
};

/// As high as the display is when it lies.
const HEIGHT: i32 = 64;
const CEILING: i32 = 6;
const FLOOR: i32 = 56;
/// From one pillar of the wall to the next.
const PANEL: i32 = 64;

pub struct Scene<'a> {
    pub world: &'a World,
    pub is_up: bool,
    pub has_crashed: bool,
    /// The farthest of all games, in metres.
    pub best: u32,
    /// What to do, while the picture waits for it.
    pub hint: Option<&'a str>,
}

pub fn meters(count: u32) -> Line {
    // Nobody flies for a day, but a file can say so.
    if count < 100_000 {
        Line::from_format(format_args!("{count} m"))
    } else {
        Line::from_format(format_args!("{} km", count / 1_000))
    }
}

pub fn count(count: u32) -> Line {
    Line::from_format(format_args!("{count}"))
}

impl Scene<'_> {
    pub fn draw(&self, words: &Words, canvas: &mut Canvas<'_>) {
        if canvas.is_portrait() { self.draw_tall(words, canvas) } else { self.draw_wide(canvas) }
    }

    fn draw_wide(&self, canvas: &mut Canvas<'_>) {
        self.draw_wall(0, canvas);
        self.draw_harmless(0, canvas);
        // A coin may be behind the numbers, but a rocket is never hidden.
        write_boxed(meters(self.world.meters()).as_str(), 125, 1, Align::Right, canvas);
        write_boxed(count(self.world.coins).as_str(), 12, 1, Align::Left, canvas);
        draw_solid(&COIN, 3, 1, false, canvas);
        self.write_hint(Area::new(0, 20, canvas.width(), LINE), canvas);
        self.draw_rockets_and_flyer(0, canvas);
    }

    /// The flyer is close to the left edge, where there is less to see than behind a rocket that comes. The mark of one
    /// stays until it is there.
    fn draw_tall(&self, words: &Words, canvas: &mut Canvas<'_>) {
        const BEFORE: i32 = 29;
        const EDGE: i32 = 2;
        let (width, height) = (canvas.width(), canvas.height());
        let distance = count(self.world.meters());
        let right = width - EDGE;
        let unit = Weight::Bold.width("m") + 2;
        canvas.write("m", right, 9, Align::Right, Weight::Bold);
        canvas.write_numerals(distance.as_str(), right - unit - numerals_width(distance.as_str()), 2);
        let coins = count(self.world.coins);
        for (name, value, y) in [(words.coins, coins, 24), (words.best, meters(self.best), 36)] {
            let value = value.as_str();
            canvas.write(name, EDGE, y, Align::Left, Weight::Regular);
            // A long one goes under its name.
            let is_long = Weight::Regular.width(name) + Weight::Bold.width(value) + 3 > right - EDGE;
            canvas.write(value, right, if is_long { y + LINE } else { y }, Align::Right, Weight::Bold);
        }
        let field = &mut canvas.part(Area::new(0, height - HEIGHT, width, HEIGHT));
        self.draw_wall(BEFORE, field);
        self.draw_harmless(BEFORE, field);
        self.write_hint(Area::new(1, CEILING + 3, width - 2, 2 * LINE), field);
        self.draw_rockets_and_flyer(BEFORE, field);
    }

    fn write_hint(&self, area: Area, canvas: &mut Canvas<'_>) {
        if let Some(hint) = self.hint {
            canvas.fill(area.inset(0, -2), Ink::Clear);
            canvas.write_lines(hint, area, Align::Center, Weight::Bold);
        }
    }

    /// Without the first dots of the display.
    fn draw_wall(&self, before: i32, canvas: &mut Canvas<'_>) {
        let width = canvas.width();
        canvas.fill(Area::new(0, CEILING, width, 1), Ink::Dark);
        canvas.fill(Area::new(0, FLOOR, width, 2), Ink::Dark);
        let gone = (self.world.distance % PANEL as u32) as i32 + before;
        for x in (-gone..width).step_by(PANEL as usize) {
            draw_pillar(x, canvas);
        }
        for (kind, x) in self.world.on_wall() {
            let x = x - before;
            match kind {
                OnWall::Vent => draw_vent(x, kind, canvas),
                OnWall::Door => draw_door(x, kind, canvas),
            }
        }
    }

    fn draw_harmless(&self, before: i32, canvas: &mut Canvas<'_>) {
        for Place { x, y } in self.world.coins_in_sight() {
            draw_solid(&COIN, x - before, y, false, canvas);
        }
        for scientist in self.world.scientists() {
            let Place { x, y } = scientist.place();
            let drawing = if scientist.is_down { &SCIENTIST_DOWN } else { &SCIENTIST[self.beat(6)] };
            draw_solid(drawing, x - before, y, !scientist.is_down && !scientist.looks_right(), canvas);
        }
        for Place { x, y } in self.world.smoke() {
            canvas.fill(Area::new(x - before, y, 1, 4), Ink::Dark);
        }
    }

    fn draw_rockets_and_flyer(&self, before: i32, canvas: &mut Canvas<'_>) {
        for Place { x, y } in self.world.rockets() {
            if x <= IN_SIGHT.min(before + canvas.width()) {
                draw_solid(&ROCKET, x - before, y, false, canvas);
            } else if (2 * IN_SIGHT - x) / 16 % 2 == 0 {
                // A third of a second there, and a third away, from the moment it comes.
                draw_solid(&MARK, canvas.width() - MARK.width() - 2, y, false, canvas);
            }
        }
        let (x, y) = (FLYER - before, self.world.y);
        let is_on_floor = y == 49 && !self.is_up;
        draw_solid(if is_on_floor { &RUNNING[self.beat(4)] } else { &FLYING }, x, y, false, canvas);
        if self.has_crashed {
            draw_solid(&BANG, x + 1, y + 2, false, canvas);
        }
    }

    /// Which of two pictures it is, when each stays for so many steps.
    const fn beat(&self, steps: u32) -> usize {
        (self.world.distance / steps % 2) as usize
    }
}

/// On clear ground, up to its edge of the display.
fn write_boxed(text: &str, x: i32, y: i32, align: Align, canvas: &mut Canvas<'_>) {
    let width = Weight::Bold.width(text);
    let is_right = matches!(align, Align::Right);
    let (left, right) = if is_right { (x - width - 2, canvas.width()) } else { (0, x + width + 2) };
    canvas.fill(Area::new(left, y - 1, right - left, 9), Ink::Clear);
    canvas.write(text, x, y, align, Weight::Bold);
}

/// With clear ground inside, so that it can be told from what is behind it.
fn draw_solid(drawing: &Drawing, x: i32, y: i32, is_mirrored: bool, canvas: &mut Canvas<'_>) {
    let width = drawing.width();
    let is_dark = |column: i32, row| drawing.is_dark(if is_mirrored { width - 1 - column } else { column }, row);
    for row in 0..drawing.height() {
        let dark = |column: &i32| is_dark(*column, row);
        let (Some(first), Some(last)) = ((0..width).find(dark), (0..width).rfind(dark)) else { continue };
        for column in first..=last {
            canvas.dot(x + column, y + row, if is_dark(column, row) { Ink::Dark } else { Ink::Clear });
        }
    }
}

/// Between two panels, each with round corners.
fn draw_pillar(x: i32, canvas: &mut Canvas<'_>) {
    const WIDTH: i32 = 15;
    let height = FLOOR + 2 - CEILING;
    canvas.fill(Area::new(x, CEILING, WIDTH, height), Ink::Clear);
    for (edge, inward) in [(x + 2, -1), (x + WIDTH - 3, 1)] {
        canvas.fill(Area::new(edge, CEILING + 3, 1, height - 7), Ink::Dark);
        for aside in 1..=2 {
            canvas.dot(edge + inward * aside, CEILING + 3 - aside, Ink::Dark);
            canvas.dot(edge + inward * aside, FLOOR - 2 + aside, Ink::Dark);
        }
    }
}

fn draw_vent(x: i32, kind: OnWall, canvas: &mut Canvas<'_>) {
    let area = Area::new(x, kind.top(), kind.width(), 11);
    draw_frame(area, canvas);
    for y in (area.y + 2..area.bottom() - 2).step_by(2) {
        canvas.fill(Area::new(x + 2, y, area.width - 4, 1), Ink::Dark);
    }
}

fn draw_door(x: i32, kind: OnWall, canvas: &mut Canvas<'_>) {
    let area = Area::new(x, kind.top(), kind.width(), 26);
    draw_frame(area, canvas);
    let middle = x + area.width / 2;
    canvas.fill(Area::new(middle, area.y, 1, area.height), Ink::Dark);
    for knob in [middle - 3, middle + 3] {
        canvas.fill(Area::new(knob, area.y + 11, 1, 5), Ink::Dark);
    }
}

fn draw_frame(area: Area, canvas: &mut Canvas<'_>) {
    canvas.fill(area, Ink::Dark);
    canvas.fill(area.inset(1, 1), Ink::Clear);
}
