// SPDX-License-Identifier: GPL-3.0-only

//! What the person sees. For each column of the picture one line goes out into the level, and how far it gets says how
//! high the wall is there. Then come the things, from the farthest one on, where no wall is in front of them.

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight};

use crate::{
    art::{
        BALL, BRICKS, DOOR, EXIT, FLASH, FOE_FIRES, FOE_HURTS, FOE_ICON, FOE_LIES, FOE_STANDS, FOE_WALKS, GUN, HEART,
        KEY, KEY_ICON, LOCKED, MEDIKIT, Sprite,
    },
    level::{MOST_CELLS, MOST_FOES, MOST_ITEMS},
    math::{Few, ONE, Point, QUARTER, over, sine, swing, times, way},
    words::Words,
    world::{Foe, GUN_READY, HEALTHY, Hit, Mood, Note, PACE, Surface, World},
};

/// As wide as the display can be.
const COLUMNS: usize = 128;
/// How high a wall is, in dots of the pictures.
const WALL: i32 = 56;
/// Nothing is closer to the eyes than this.
const NEAR: i32 = ONE / 8;
/// No level is longer, so every line meets something.
const FAR: u32 = 2 * MOST_CELLS as u32;
/// How high the band with the numbers is.
const BAND: i32 = 9;
/// How many cells the map shows at once, and how large they are.
const MAP_CELL: i32 = 4;
/// The body goes up and down by 0.005 radians in each millisecond.
const SWAY: u32 = PACE * 65_536 * 5 / 6_283;

/// How dark the four by four dots of a shade get, one after the other.
const SHADES: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

pub fn draw(world: &World, words: &Words, canvas: &mut Canvas<'_>) {
    let (width, height) = (canvas.width(), canvas.height());
    if canvas.is_portrait() {
        let view = 84;
        draw_view(world, words, (58, 76), &mut canvas.part(Area::new(0, 0, width, view)));
        // Its walls are darker the further away they are.
        canvas.part(Area::new(0, 0, width, view)).keep();
        draw_band(world, &mut canvas.part(Area::new(0, view, width, BAND)));
        let map = Area::new(0, view + BAND + 1, width, height - view - BAND - 1);
        draw_map(world, &mut canvas.part(map));
    } else {
        let view = height - BAND;
        draw_view(world, words, (97, 80), &mut canvas.part(Area::new(0, 0, width, view)));
        // Its walls are darker the further away they are.
        canvas.part(Area::new(0, 0, width, view)).keep();
        draw_band(world, &mut canvas.part(Area::new(0, view, width, BAND)));
    }
}

/// The eyes of the person, and where what they see is in the picture.
struct Eyes {
    at: Point,
    ahead: Point,
    /// How wide a cell is at the distance of one.
    wide: i32,
    /// How high a wall is there. In Momentum it is 56 dots, which makes a cell almost twice as wide as it is high.
    high: i32,
    width: i32,
    height: i32,
    /// How far the body went up in its step, or down for good, at the distance of one.
    sway: i32,
}

#[derive(Clone, Copy)]
struct Thing {
    sprite: &'static Sprite,
    depth: i32,
    aside: i32,
    /// How far under the middle its top is, in dots of the picture.
    under: i32,
}

/// `scale` is how wide and how high a cell is, a cell away from the person.
fn draw_view(world: &World, words: &Words, (wide, high): (i32, i32), canvas: &mut Canvas<'_>) {
    let angle = (world.steps.wrapping_mul(SWAY) & 0xffff) as u16;
    let haste = world.haste();
    let sway = if world.is_dead() { -10 * world.sunk() } else { 6 * times(swing(angle), haste) };
    let (width, height) = (canvas.width(), canvas.height());
    let eyes = Eyes { at: world.at, ahead: way(world.looks), wide, high, width, height, sway };
    let far = eyes.draw_walls(world, canvas);
    eyes.draw_things(world, &far, canvas);

    let cosine = swing(angle.wrapping_add(QUARTER));
    let x = (eyes.width - GUN.width) / 2 + ((10 * times(sine(angle), haste)) >> 16);
    let y = eyes.height - i32::from(world.gun) / 2 + ((8 * times(cosine, haste)) >> 16);
    if world.gun > GUN_READY + 4 {
        draw_sprite(&FLASH, x + (GUN.width - FLASH.width) / 2, y - FLASH.height + 3, canvas);
    }
    draw_sprite(&GUN, x, y, canvas);

    if world.is_hurt() {
        canvas.fill(canvas.area(), Ink::Flip);
    } else if let Some(note) = world.note() {
        write_note(note, words, canvas);
    }
}

impl Eyes {
    /// Where something at this height is, when it is that far: down from the top of the picture.
    fn row(&self, under: i32, depth: i32) -> i32 {
        self.height / 2 + (over(under * ONE / WALL * self.high + self.sway, depth) >> 16)
    }

    /// Gives how far the wall is in each column.
    fn draw_walls(&self, world: &World, canvas: &mut Canvas<'_>) -> [i32; COLUMNS] {
        let mut far = [i32::MAX; COLUMNS];
        let aside = self.ahead.turned();
        let mut before: Option<Hit> = None;
        for (x, far) in (0..self.width).zip(&mut far) {
            let line = self.ahead.plus(aside.times((2 * x + 1 - self.width) * ONE / (2 * self.wide)));
            let Some(mut hit) = world.cast(self.at, line, FAR, |_, _| {}) else { continue };
            hit.distance = hit.distance.max(NEAR);
            *far = hit.distance;
            let is_edge = before.is_some_and(|before| {
                (before.cell, before.is_across) != (hit.cell, hit.is_across) && !is_same_wall(&before, &hit)
            });
            self.draw_column(x, &hit, is_edge, canvas);
            before = Some(hit);
        }
        far
    }

    fn draw_column(&self, x: i32, hit: &Hit, is_edge: bool, canvas: &mut Canvas<'_>) {
        let (top, bottom) = (self.row(-WALL / 2, hit.distance), self.row(WALL / 2, hit.distance));
        let picture = match hit.what {
            Surface::Wall => &BRICKS,
            Surface::Door { is_locked: false } => &DOOR,
            Surface::Door { is_locked: true } => &LOCKED,
            Surface::Exit => &EXIT,
        };
        // From here on the bricks are finer than the dots. What can be opened is worth seeing for longer.
        let sight = if hit.what == Surface::Wall { 2 * ONE } else { 5 * ONE };
        let picture = (hit.distance < sight).then_some(picture);
        // Light enough for a foe to stand out in front of the farthest one.
        let shade = (hit.distance / ONE).min(3) + if hit.is_across { 4 } else { 0 };
        let column = (hit.along * 16) >> 16;
        let step = 16 * ONE / (bottom - top).max(1);
        for y in top.max(0)..bottom.min(self.height) {
            let is_line = picture.is_some_and(|picture: &Drawing| picture.is_dark(column, ((y - top) * step) >> 16));
            let is_shade = SHADES[(y & 3) as usize][(x & 3) as usize] < shade;
            if is_edge || y == top || y == bottom - 1 || is_line || is_shade {
                canvas.dot(x, y, Ink::Dark);
            }
        }
    }

    fn draw_things(&self, world: &World, far: &[i32; COLUMNS], canvas: &mut Canvas<'_>) {
        let mut things = Few::<Option<Thing>, { 2 * MOST_FOES + MOST_ITEMS }>::default();
        let mut add = |sprite, at: Point, under| {
            let to = self.at.to(at);
            let depth = to.along(self.ahead);
            if depth >= NEAR {
                things.push(Some(Thing { sprite, depth, aside: to.along(self.ahead.turned()), under }));
            }
        };
        for foe in world.foes.iter() {
            add(pose(foe, world.steps), foe.at, WALL / 2 - 4 - FOE_STANDS.height);
        }
        for item in world.items.iter().filter(|item| !item.is_taken) {
            add(if item.is_key { &KEY } else { &MEDIKIT }, item.at, 5);
        }
        for ball in world.balls.iter() {
            add(&BALL, ball.at, -BALL.height / 2);
        }
        things.sort_unstable_by_key(|thing| thing.as_ref().map_or(0, |thing| -thing.depth));
        things.iter().flatten().for_each(|thing| self.draw_thing(thing, far, canvas));
    }

    fn draw_thing(&self, thing: &Thing, far: &[i32; COLUMNS], canvas: &mut Canvas<'_>) {
        let Thing { sprite, depth, aside, under } = *thing;
        let long = |dots: i32| over(dots * ONE / WALL * self.high, depth) >> 16;
        let (width, height) = (long(sprite.width), long(sprite.height));
        if width == 0 || height == 0 {
            return;
        }
        let left = self.width / 2 + ((over(aside, depth).clamp(-8 * ONE, 8 * ONE) * self.wide) >> 16) - width / 2;
        let top = self.row(under, depth);
        // One dot more on each side, for the line around it.
        let columns = (left - 1).max(0)..(left + width + 1).min(self.width);
        let rows = (top - 1).max(0)..(top + height + 1).min(self.height);
        // From the middle of a dot, so that both sides of a small one are alike.
        let from = |place: i32, dots: i32, all: i32| ((2 * place + 1) * dots).div_euclid(2 * all);
        for x in columns.filter(|x| far.get(*x as usize).is_some_and(|far| *far > depth)) {
            // One that is near fills the picture, so each place in it is worked out once.
            let [before, column, after] = [x - 1, x, x + 1].map(|x| from(x - left, sprite.width, width));
            let row = |y: i32| from(y - top, sprite.height, height);
            let (mut above, mut here) = (row(rows.start - 1), row(rows.start));
            for y in rows.clone() {
                let below = row(y + 1);
                let around = [(column, above), (column, below), (before, here), (after, here)];
                match sprite.at(column, here) {
                    Some(true) => canvas.dot(x, y, Ink::Dark),
                    Some(false) => canvas.dot(x, y, Ink::Clear),
                    None if around.iter().any(|(x, y)| sprite.at(*x, *y).is_some()) => canvas.dot(x, y, Ink::Clear),
                    None => {}
                }
                (above, here) = (here, below);
            }
        }
    }
}

/// Whether the wall goes on from one column to the next, so that no edge is between them.
fn is_same_wall(one: &Hit, other: &Hit) -> bool {
    let is_in_line = if one.is_across { one.cell.1 == other.cell.1 } else { one.cell.0 == other.cell.0 };
    let is_close = (one.cell.0 - other.cell.0).abs() + (one.cell.1 - other.cell.1).abs() <= 1;
    one.is_across == other.is_across && one.what == other.what && is_in_line && is_close
}

fn pose(foe: &Foe, steps: u32) -> &'static Sprite {
    match foe.mood {
        Mood::Stands => &FOE_STANDS,
        // Half a second for each foot.
        Mood::Walks if (steps / 12).is_multiple_of(2) => &FOE_WALKS,
        Mood::Walks => &FOE_STANDS,
        Mood::Fires => &FOE_FIRES,
        Mood::Reaches if foe.waits > 20 => &FOE_FIRES,
        Mood::Reaches => &FOE_WALKS,
        Mood::Hurts => &FOE_HURTS,
        Mood::Dead if foe.waits > 0 => &FOE_HURTS,
        Mood::Dead => &FOE_LIES,
    }
}

fn draw_sprite(sprite: &Sprite, x: i32, y: i32, canvas: &mut Canvas<'_>) {
    for row in 0..sprite.height {
        for column in 0..sprite.width {
            if let Some(is_dark) = sprite.at(column, row) {
                canvas.dot(x + column, y + row, if is_dark { Ink::Dark } else { Ink::Clear });
            }
        }
    }
}

fn write_note(note: Note, words: &Words, canvas: &mut Canvas<'_>) {
    let text = match note {
        Note::Healed => words.healed,
        Note::Key => words.found_key,
        Note::NeedsKey => words.needs_key,
    };
    let (width, middle) = (canvas.width(), canvas.width() / 2);
    let lines = if Weight::Bold.width(text) > width - 8 { 2 } else { 1 };
    let wide = if lines == 1 { Weight::Bold.width(text) + 8 } else { width };
    let ground = Area::new(middle - wide / 2, 0, wide, lines * LINE + 3);
    canvas.fill(ground, Ink::Clear);
    canvas.outline(ground);
    let place = Area::new(ground.x + 3, 2, wide - 6, lines * LINE);
    canvas.write_lines(text, place, Align::Center, Weight::Bold);
}

/// Dark, with the health, the keys and the foes that are down.
fn draw_band(world: &World, canvas: &mut Canvas<'_>) {
    let (width, is_wide) = (canvas.width(), !canvas.is_portrait());
    let gap = if is_wide { 2 } else { 1 };
    let write = |canvas: &mut Canvas<'_>, icon: &Drawing, text: &str, x: i32| {
        canvas.draw(icon, x, 1 + (7 - icon.height()) / 2);
        canvas.write(text, x + icon.width() + gap, 1, Align::Left, Weight::Regular);
    };
    let number = |count: usize| Line::from_format(format_args!("{count}"));
    write(canvas, &HEART, number(world.health.min(HEALTHY).into()).as_str(), gap);
    if world.keys > 0 {
        write(canvas, &KEY_ICON, number(world.keys.into()).as_str(), if is_wide { 44 } else { 28 });
    }
    let foes = if is_wide {
        Line::from_format(format_args!("{}/{}", world.foes_down(), world.foes.len()))
    } else {
        number(world.foes.len() - world.foes_down())
    };
    let wide = FOE_ICON.width() + gap + Weight::Regular.width(foes.as_str());
    write(canvas, &FOE_ICON, foes.as_str(), width - gap - wide);
    canvas.fill(canvas.area(), Ink::Flip);
}

/// What the person saw of the level, with them in the middle.
fn draw_map(world: &World, canvas: &mut Canvas<'_>) {
    let (width, height) = (canvas.width(), canvas.height());
    let (middle_x, middle_y) = (width / 2, height / 2);
    let on_map = |place: i32| (place * MAP_CELL) >> 16;
    let (left, top) = (middle_x - on_map(world.at.x), middle_y - on_map(world.at.y));
    let across = |from: i32, room: i32| -from.div_euclid(MAP_CELL) - 1..(room - from).div_euclid(MAP_CELL) + 1;
    for y in across(top, height) {
        for x in across(left, width) {
            if !world.has_seen(x, y) {
                continue;
            }
            let (from_x, from_y) = (left + x * MAP_CELL, top + y * MAP_CELL);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let side = match (dx, dy) {
                    (1, _) => Area::new(from_x + MAP_CELL, from_y, 1, MAP_CELL + 1),
                    (-1, _) => Area::new(from_x, from_y, 1, MAP_CELL + 1),
                    (_, 1) => Area::new(from_x, from_y + MAP_CELL, MAP_CELL + 1, 1),
                    _ => Area::new(from_x, from_y, MAP_CELL + 1, 1),
                };
                if world.is_wall(x + dx, y + dy) {
                    canvas.fill(side, Ink::Dark);
                } else if world.is_closed(x + dx, y + dy) {
                    canvas.dot(side.x + side.width / 2, side.y + side.height / 2, Ink::Dark);
                }
            }
        }
    }
    let ahead = way(world.looks);
    canvas.fill(Area::new(middle_x - 1, middle_y - 1, 3, 3), Ink::Dark);
    for far in 2..=4 {
        let by = |side: i32| (side * far + ONE / 2) >> 16;
        canvas.dot(middle_x + by(ahead.x), middle_y + by(ahead.y), Ink::Dark);
    }
}
