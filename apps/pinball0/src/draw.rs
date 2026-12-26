// SPDX-License-Identifier: GPL-3.0-only

use core::f32::consts::FRAC_1_SQRT_2;

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Weight, drawing};

use oxiflipper_kit::{Mark, draw_key, draw_mark, key_width};

use crate::game::{Arch, BUMPER_GLOW, Game, Phase, flipper_end};
use crate::point::{Point, root};
use crate::table::{Ball, HEIGHT, Thing, WIDTH};
use crate::words::Words;

/// Dots of the whole table at its full size.
const TALL: i32 = HEIGHT as i32 / 10;
const WIDE: i32 = WIDTH as i32 / 10;
/// Half of the time a word that blinks is there, and half of it not.
const BLINK: u32 = 500;

const DIGITS: [Drawing; 10] = [
    drawing!("###" "#.#" "#.#" "#.#" "###"),
    drawing!(".#." "##." ".#." ".#." "###"),
    drawing!("###" "..#" "###" "#.." "###"),
    drawing!("###" "..#" ".##" "..#" "###"),
    drawing!("#.#" "#.#" "###" "..#" "..#"),
    drawing!("###" "#.." "###" "..#" "###"),
    drawing!("###" "#.." "###" "#.#" "###"),
    drawing!("###" "..#" ".#." ".#." ".#."),
    drawing!("###" "#.#" "###" "#.#" "###"),
    drawing!("###" "#.#" "###" "..#" "###"),
];

pub fn draw(game: &Game, words: &Words, canvas: &mut Canvas<'_>) {
    if canvas.is_portrait() { draw_tall(game, words, canvas) } else { draw_wide(game, words, canvas) }
}

/// The table fills the display, and shows what it wants to show.
fn draw_tall(game: &Game, words: &Words, canvas: &mut Canvas<'_>) {
    Paint { canvas, top: 0, per_dot: 10.0 }.table(game);
    let table = &game.table;
    if table.lives.is_shown {
        let first = table.lives.position * 0.1;
        let (x, y) = (round(first.x) + 2, round(first.y) + 2);
        draw_lives(game, x, y, table.lives.goes_down, canvas);
    }
    if table.score.is_shown {
        draw_score(game.score, table.score.position.x as i32, table.score.position.y as i32, canvas);
    }
    match game.phase {
        // It says how to go on where no ball is.
        Phase::Waiting => {
            let ball = table.balls.first().map_or(0, |ball| round(ball.at.y / 10.0));
            let y = if ball < TALL / 2 { TALL * 5 / 8 } else { TALL / 4 };
            let key = (Mark::Ok, words.launch);
            let sign = clear_sign(key_width(key), y, canvas);
            draw_key(canvas, key, sign.x, sign.y, Align::Left);
        }
        Phase::Tilted => draw_sign(words.tilt, Weight::Bold, TALL * 3 / 8, blinks(canvas), canvas),
        Phase::Rolling if game.warns() && blinks(canvas) => draw_sign("!", Weight::Bold, TALL / 4, true, canvas),
        Phase::Rolling | Phase::Over => {}
    }
}

/// A window as wide as the table goes along with the lowest ball. On its left is what counts, and on its right all of
/// the table at half its size.
fn draw_wide(game: &Game, words: &Words, canvas: &mut Canvas<'_>) {
    const SIDE: i32 = 31;
    const AHEAD: i32 = 24;
    let height = canvas.height();
    let lowest = game.table.balls.iter().filter(|ball| !ball.is_lost).map(|ball| ball.at.y).fold(0.0, f32::max);
    let top = (round(lowest / 10.0) - AHEAD).clamp(0, TALL - height);

    let mut side = canvas.part(Area::new(0, 0, SIDE, height));
    let middle = SIDE / 2;
    draw_score_in(SIDE, game.score, &mut side);
    let row = 6 * i32::from(game.lives.min(6)) - 6 - 2;
    draw_lives(game, middle - row / 2 + 2, 16, false, &mut side);
    let is_seen = blinks(&side);
    match game.phase {
        Phase::Waiting => {
            draw_mark(&mut side, Mark::Ok, middle - 2, height - 2 * LINE - 2);
            side.write(words.launch, middle, height - LINE - 1, Align::Center, Weight::Regular);
        }
        Phase::Tilted if is_seen => side.write(words.tilt, middle, height - LINE - 6, Align::Center, Weight::Bold),
        Phase::Rolling if game.warns() && is_seen => {
            side.write("!", middle, height - LINE - 6, Align::Center, Weight::Bold);
        }
        _ => {}
    }

    let mut window = canvas.part(Area::new(SIDE + 1, 0, WIDE, height));
    Paint { canvas: &mut window, top, per_dot: 10.0 }.table(game);
    let map = Area::new(canvas.width() - WIDE / 2, 0, WIDE / 2, height);
    // Beside the part of the map that is in the window.
    canvas.fill(Area::new(map.x - 1, top / 2, 1, height / 2), Ink::Dark);
    (0..height).step_by(4).for_each(|y| canvas.dot(SIDE, y, Ink::Dark));
    Paint { canvas: &mut canvas.part(map), top: 0, per_dot: 20.0 }.table(game);
}

fn blinks(canvas: &Canvas<'_>) -> bool {
    (canvas.moment().now / BLINK).is_multiple_of(2)
}

/// Words over the table, in a box, so that they can be read whatever is there.
fn draw_sign(text: &str, weight: Weight, y: i32, is_seen: bool, canvas: &mut Canvas<'_>) {
    let sign = clear_sign(weight.width(text), y, canvas);
    if is_seen {
        canvas.write(text, sign.x, sign.y, Align::Left, weight);
    }
}

/// A frame over the table with room for so many dots of a line, which it gives.
fn clear_sign(wide: i32, y: i32, canvas: &mut Canvas<'_>) -> Area {
    let area = Area::new((canvas.width() - wide - 7) / 2, y, wide + 7, LINE + 4);
    canvas.fill(area, Ink::Clear);
    canvas.outline(area);
    Area::new(area.x + 4, y + 3, wide, LINE)
}

/// The digits from the last to the first.
fn digits(score: u32) -> impl Iterator<Item = usize> {
    core::iter::successors(Some(score), |rest| (*rest > 9).then_some(rest / 10)).map(|rest| (rest % 10) as usize)
}

fn score_width(score: u32) -> i32 {
    4 * digits(score).count() as i32 - 1
}

/// In the middle of so many dots. The digits that do not fit beside the others are over them.
fn draw_score_in(width: i32, score: u32, canvas: &mut Canvas<'_>) {
    const FIT: u32 = 10_000_000;
    let middle = |score| width / 2 + score_width(score) / 2 + 1;
    if score < FIT {
        return draw_score(score, middle(score), 3, canvas);
    }
    draw_score(score / FIT, middle(score / FIT), 1, canvas);
    // A one in front keeps the zeros of the rest. It is not in sight.
    for (at, digit) in digits(score % FIT + FIT).take(7).enumerate() {
        canvas.draw(&DIGITS[digit], middle(FIT - 1) - 2 - 4 * at as i32, 7);
    }
}

/// This is the place of the top right dot of the digits.
fn draw_score(score: u32, right: i32, top: i32, canvas: &mut Canvas<'_>) {
    let width = score_width(score);
    canvas.fill(Area::new(right - width, top - 1, width + 2, 7), Ink::Clear);
    for (at, digit) in digits(score).enumerate() {
        canvas.draw(&DIGITS[digit], right - 2 - 4 * at as i32, top);
    }
}

/// One for each life but the one that is played.
fn draw_lives(game: &Game, x: i32, y: i32, goes_down: bool, canvas: &mut Canvas<'_>) {
    // More than these are never in sight.
    for at in 0..i32::from(game.lives - 1).min(TALL / 6) {
        let (x, y) = if goes_down { (x, y + 6 * at) } else { (x + 6 * at, y) };
        fill_disc(Point::new(x as f32, y as f32), 2.0, canvas);
    }
}

const fn round(number: f32) -> i32 {
    (number + if number < 0.0 { -0.5 } else { 0.5 }) as i32
}

/// The dots of a line of the display that are not further than this from there.
fn within(center: f32, reach: f32, end: i32) -> core::ops::Range<i32> {
    let (from, to) = (round(center - reach).max(0), round(center + reach).min(end - 1));
    from..to + 1
}

fn fill_disc(center: Point, radius: f32, canvas: &mut Canvas<'_>) {
    for y in within(center.y, radius, canvas.height()) {
        let aside = y as f32 - center.y;
        // Half a dot more, or a small one looks like a star.
        let half = root((radius + 0.3) * (radius + 0.3) - aside * aside);
        let (from, to) = (round(center.x - half), round(center.x + half));
        canvas.fill(Area::new(from, y, to - from + 1, 1), Ink::Dark);
    }
}

/// A table on a part of the display, from this many dots down on.
struct Paint<'a, 'f> {
    canvas: &'a mut Canvas<'f>,
    top: i32,
    /// How much of the table is on one dot.
    per_dot: f32,
}

impl Paint<'_, '_> {
    fn is_small(&self) -> bool {
        self.per_dot > 10.0
    }

    /// Where a place of the table is on the canvas, in dots.
    fn at(&self, place: Point) -> Point {
        place * (1.0 / self.per_dot) - Point::new(0.0, self.top as f32)
    }

    fn table(&mut self, game: &Game) {
        let table = &game.table;
        // Letters need clear ground, so they come before all else.
        for thing in table.things.iter() {
            if let Thing::Rollover { position, symbol, is_lit, .. } = *thing {
                self.rollover(position, symbol, is_lit);
            }
        }
        for thing in table.things.iter() {
            self.thing(thing);
        }
        if let Some(plunger) = table.plunger {
            self.circle(plunger, 20.0, None);
        }
        table.balls.iter().filter(|ball| !ball.is_lost).for_each(|ball| self.ball(ball));
    }

    fn ball(&mut self, ball: &Ball) {
        let radius = (ball.radius / self.per_dot).max(1.0);
        fill_disc(self.at(ball.at), radius, self.canvas);
    }

    fn rollover(&mut self, position: Point, symbol: char, is_lit: bool) {
        let middle = self.at(position);
        if self.is_small() || !is_lit {
            return fill_disc(middle, if self.is_small() { 0.0 } else { 1.0 }, self.canvas);
        }
        let symbol = if symbol.is_ascii_graphic() { symbol } else { '*' };
        let mut letter = [0; 1];
        let letter = symbol.encode_utf8(&mut letter);
        let width = Weight::Bold.width(letter);
        let (x, y) = (round(middle.x) - width / 2, round(middle.y) - 3);
        // One at the edge of the window comes when all of it is there. A letter goes from one dot over its capitals to
        // two under its line.
        let place = Area::new(x, y - 1, width, LINE);
        let is_whole = place.x >= 0 && place.y >= 0 && place.right() <= self.canvas.width();
        if is_whole && place.bottom() <= self.canvas.height() {
            self.canvas.fill(place, Ink::Clear);
            self.canvas.write(letter, x, y, Align::Left, Weight::Bold);
        }
    }

    fn thing(&mut self, thing: &Thing) {
        match *thing {
            Thing::Bumper { position, radius, now, glow, .. } if now.is_seen => {
                self.circle(position, radius, None);
                if glow > 0 {
                    // The disc in it gets smaller.
                    let part = 0.53 + 0.24 * f32::from(glow) / f32::from(BUMPER_GLOW);
                    fill_disc(self.at(position), radius * part / self.per_dot, self.canvas);
                }
            }
            Thing::Arc { position, radius, start, sweep, .. } => {
                self.circle(position, radius, Some(Arch::new(start, sweep)));
            }
            Thing::Rail { start, end, .. } => self.line(start, end, 1),
            Thing::Gate { start, end, glow, entry, .. } => {
                self.line(start, end, 2);
                if self.is_small() {
                    return;
                }
                let front = (end - start).way().map(Point::to_left).unwrap_or_default();
                for part in [1.0 / 3.0, 2.0 / 3.0] {
                    let foot = start + (end - start) * part;
                    self.line(foot, foot + front * 20.0, 1);
                }
                if glow > 0 {
                    self.circle(start + (end - start) * entry, 20.0, None);
                }
            }
            Thing::Turbo { position, way, .. } if !self.is_small() => {
                for tip in [position + way * 25.0, position] {
                    for side in [way.to_left(), -way.to_left()] {
                        self.line(tip, tip + (side - way) * 20.0, 1);
                    }
                }
            }
            Thing::Turbo { position, .. } => fill_disc(self.at(position), 0.0, self.canvas),
            Thing::Flipper { pivot, size, side, raised } => {
                let end = flipper_end(pivot, size, side, raised);
                if self.is_small() { self.line(pivot, end, 1) } else { self.bar(pivot, end) }
            }
            Thing::Bumper { .. } | Thing::Rollover { .. } => {}
        }
    }

    /// Three dots thick, with round ends.
    fn bar(&mut self, start: Point, end: Point) {
        const HALF: f32 = 1.6;
        let (start, end) = (self.at(start), self.at(end));
        let (middle, reach) = ((start + end) * 0.5, (end - start) * 0.5);
        for y in within(middle.y, reach.y.abs() + HALF, self.canvas.height()) {
            for x in within(middle.x, reach.x.abs() + HALF, self.canvas.width()) {
                let dot = Point::new(x as f32, y as f32);
                let gap = dot - dot.closest(start, end);
                if gap.dot(gap) < HALF * HALF {
                    self.canvas.dot(x, y, Ink::Dark);
                }
            }
        }
    }

    /// One dot, and then none until `every` of them.
    fn line(&mut self, start: Point, end: Point, every: usize) {
        let (from, to) = (self.at(start), self.at(end));
        let way = to - from;
        let steps = way.x.abs().max(way.y.abs());
        if steps < 1.0 {
            return self.canvas.dot(round(from.x), round(from.y), Ink::Dark);
        }
        let one = way * (1.0 / steps);
        // Only the steps that are in sight, however long it is.
        let (mut first, mut last) = (0.0, steps);
        for (at, by, end) in [(from.x, one.x, self.canvas.width()), (from.y, one.y, self.canvas.height())] {
            let (low, high) = (-1.0 - at, end as f32 - at);
            if by == 0.0 {
                if low >= 0.0 || high <= 0.0 {
                    return;
                }
                continue;
            }
            let (enters, leaves) = if by > 0.0 { (low / by, high / by) } else { (high / by, low / by) };
            (first, last) = (enters.max(first), leaves.min(last));
        }
        // The gaps stay where they are when the window moves.
        let first = first as i32 / every as i32 * every as i32;
        for step in (first..=round(last)).step_by(every) {
            let place = from + one * step as f32;
            self.canvas.dot(round(place.x), round(place.y), Ink::Dark);
        }
    }

    /// A circle, or the part of it that an arch has.
    fn circle(&mut self, center: Point, radius: f32, arch: Option<Arch>) {
        let (center, radius) = (self.at(center), radius / self.per_dot);
        let (width, height) = (self.canvas.width(), self.canvas.height());
        // Up to where it goes down as much as it goes aside, each row has one dot of a side, and then each column.
        let reach = radius * FRAC_1_SQRT_2;
        for y in within(center.y, reach, height) {
            let aside = y as f32 - center.y;
            let half = root(radius * radius - aside * aside);
            for x in [-half, half] {
                self.arch_dot(center, Point::new(x, aside), arch.as_ref());
            }
        }
        for x in within(center.x, reach, width) {
            let aside = x as f32 - center.x;
            let half = root(radius * radius - aside * aside);
            for y in [-half, half] {
                self.arch_dot(center, Point::new(aside, y), arch.as_ref());
            }
        }
    }

    fn arch_dot(&mut self, center: Point, way: Point, arch: Option<&Arch>) {
        if arch.is_none_or(|arch| arch.has(way)) {
            let place = center + way;
            self.canvas.dot(round(place.x), round(place.y), Ink::Dark);
        }
    }
}
