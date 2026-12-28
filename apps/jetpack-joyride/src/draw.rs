// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, HEIGHT, Ink, LINE, Line, Turn, WIDTH, Weight};

use crate::{
    art::{BANG, COIN, FLYING, MARK, ROCKET, RUNNING, SCIENTIST, SCIENTIST_DOWN},
    world::{FLYER, IN_SIGHT, OnWall, Place, World},
};

const CEILING: i32 = 6;
const FLOOR: i32 = 56;
/// From one pillar of the wall to the next.
const PANEL: i32 = 64;

pub struct Scene<'a> {
    pub world: &'a World,
    pub is_up: bool,
    pub has_crashed: bool,
    /// What to do, while the picture waits for it.
    pub hint: Option<&'a str>,
}

/// How much higher the hall is than Momentum's, so that it fills the display.
pub const fn higher(turn: Turn) -> i32 {
    if matches!(turn, Turn::Portrait) { (WIDTH - HEIGHT) as i32 } else { 0 }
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
    /// Upright the flyer is close to the left edge, where there is less to see than behind a rocket that comes. The mark of
    /// one stays until it is there.
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let is_portrait = canvas.is_portrait();
        let (width, before) = (canvas.width(), if is_portrait { 29 } else { 0 });
        self.draw_wall(before, canvas);
        self.draw_harmless(before, canvas);
        // A coin may be behind the numbers, but a rocket is never hidden.
        write_boxed(meters(self.world.meters()).as_str(), width - 3, 1, Align::Right, canvas);
        write_boxed(count(self.world.coins).as_str(), 12, 1, Align::Left, canvas);
        draw_solid(&COIN, 3, 1, false, canvas);
        let hint = if is_portrait { Area::new(1, 22, width - 2, 2 * LINE) } else { Area::new(0, 20, width, LINE) };
        self.write_hint(hint, canvas);
        self.draw_rockets_and_flyer(before, canvas);
    }

    /// Where a place of the world is on the display, without its first dots.
    const fn on_display(&self, Place { x, y }: Place, before: i32) -> (i32, i32) {
        (x - before, y + self.world.higher)
    }

    fn write_hint(&self, area: Area, canvas: &mut Canvas<'_>) {
        if let Some(hint) = self.hint {
            canvas.fill(area.inset(0, -2), Ink::Clear);
            canvas.write_lines(hint, area, Align::Center, Weight::Bold);
        }
    }

    fn draw_wall(&self, before: i32, canvas: &mut Canvas<'_>) {
        let (width, floor) = (canvas.width(), FLOOR + self.world.higher);
        canvas.fill(Area::new(0, CEILING, width, 1), Ink::Dark);
        canvas.fill(Area::new(0, floor, width, 2), Ink::Dark);
        let gone = (self.world.distance % PANEL as u32) as i32 + before;
        for x in (-gone..width).step_by(PANEL as usize) {
            draw_pillar(x, floor, canvas);
        }
        for (kind, x) in self.world.on_wall() {
            let x = x - before;
            match kind {
                // As far from the ceiling as Momentum's, and as far from the floor.
                OnWall::Vent => draw_vent(x, kind, canvas),
                OnWall::Door => draw_door(x, kind.top() + self.world.higher, kind, canvas),
            }
        }
    }

    fn draw_harmless(&self, before: i32, canvas: &mut Canvas<'_>) {
        for coin in self.world.coins_in_sight() {
            let (x, y) = self.on_display(coin, before);
            draw_solid(&COIN, x, y, false, canvas);
        }
        for scientist in self.world.scientists() {
            let (x, y) = self.on_display(scientist.place(), before);
            let drawing = if scientist.is_down { &SCIENTIST_DOWN } else { &SCIENTIST[self.beat(6)] };
            draw_solid(drawing, x, y, !scientist.is_down && !scientist.looks_right(), canvas);
        }
        for smoke in self.world.smoke() {
            let (x, y) = self.on_display(smoke, before);
            canvas.fill(Area::new(x, y, 1, 4), Ink::Dark);
        }
    }

    fn draw_rockets_and_flyer(&self, before: i32, canvas: &mut Canvas<'_>) {
        for rocket in self.world.rockets() {
            let (x, y) = self.on_display(rocket, before);
            if rocket.x <= IN_SIGHT.min(before + canvas.width()) {
                draw_solid(&ROCKET, x, y, false, canvas);
            } else if (2 * IN_SIGHT - rocket.x) / 16 % 2 == 0 {
                // A third of a second there, and a third away, from the moment it comes.
                draw_solid(&MARK, canvas.width() - MARK.width() - 2, y, false, canvas);
            }
        }
        let (x, y) = self.on_display(Place { x: FLYER, y: self.world.y }, before);
        let is_on_floor = self.world.y == 49 && !self.is_up;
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
fn draw_pillar(x: i32, floor: i32, canvas: &mut Canvas<'_>) {
    const WIDTH: i32 = 15;
    let height = floor + 2 - CEILING;
    canvas.fill(Area::new(x, CEILING, WIDTH, height), Ink::Clear);
    for (edge, inward) in [(x + 2, -1), (x + WIDTH - 3, 1)] {
        canvas.fill(Area::new(edge, CEILING + 3, 1, height - 7), Ink::Dark);
        for aside in 1..=2 {
            canvas.dot(edge + inward * aside, CEILING + 3 - aside, Ink::Dark);
            canvas.dot(edge + inward * aside, floor - 2 + aside, Ink::Dark);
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

fn draw_door(x: i32, top: i32, kind: OnWall, canvas: &mut Canvas<'_>) {
    let area = Area::new(x, top, kind.width(), 26);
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
