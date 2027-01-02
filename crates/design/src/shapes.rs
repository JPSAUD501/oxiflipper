// SPDX-License-Identifier: GPL-3.0-only

//! Lines, circles, triangles and boxes, for the drawings of apps. A shape can be anywhere and of any size: only what is
//! in sight costs time. Each dot is drawn once, so all of them can be turned over with [`Ink::Flip`].

use core::{array, mem::swap, ops::Range};

use crate::{
    canvas::{Area, Canvas, Way},
    frame::Ink,
    list,
    toward::Toward,
};

/// The first and the last dot of some in a row, or of some in a column.
type Run = (i64, i64);

/// The corners of a [`Canvas::bubble`], how far its tail goes out of it, and how far the tail goes to each side.
const BUBBLE: i32 = 3;
const TAIL: i32 = 4;
const HALF_TAIL: i32 = 2;

/// The dots from one place to another: one for each step along the longer way, and on the other one the nearest to
/// where the line goes by. Halfway it is the one on the side of the beginning, so two lines that leave the same place
/// can be each other's mirror.
struct Slope {
    from: (i64, i64),
    to: (i64, i64),
}

impl Slope {
    fn new(from: (i32, i32), to: (i32, i32)) -> Self {
        Self { from: (from.0.into(), from.1.into()), to: (to.0.into(), to.1.into()) }
    }

    /// Its dots in this row.
    fn run(&self, y: i64) -> Option<Run> {
        let ((left, top), (right, bottom)) = (self.from, self.to);
        if y < top.min(bottom) || y > top.max(bottom) {
            return None;
        }
        // Each is less than 2^32, so two of them make less than 2^64.
        let (wide, high, down) = (left.abs_diff(right), top.abs_diff(bottom), top.abs_diff(y));
        let (first, last) = if wide > high {
            // The first step along that is this far down.
            let step = |down: u64| if down == 0 { 0 } else { quotient(down * wide - (wide - 1) / 2 + high - 1, high) };
            (step(down), if down == high { wide } else { step(down + 1) - 1 })
        } else {
            let aside = quotient(down * wide + high.saturating_sub(1) / 2, high.max(1));
            (aside, aside)
        };
        let place = |step: u64| if right < left { left - step as i64 } else { left + step as i64 };
        let (first, last) = (place(first), place(last));
        Some((first.min(last), first.max(last)))
    }
}

/// The first by the second, which is not 0. The chip has no division for 64 bits, and the numbers of a shape in sight are
/// small.
fn quotient(all: u64, by: u64) -> u64 {
    match (u32::try_from(all), u32::try_from(by)) {
        (Ok(all), Ok(by)) => (all / by).into(),
        _ => long_quotient(all, by),
    }
}

/// Bit by bit, which is short and slow.
#[inline(never)]
fn long_quotient(all: u64, by: u64) -> u64 {
    let (mut steps, mut left) = (0, all);
    for bit in (0..by.leading_zeros()).rev() {
        if by << bit <= left {
            (steps, left) = (steps | 1 << bit, left - (by << bit));
        }
    }
    steps
}

/// The largest number whose square is no more than this one.
fn root(square: i64) -> i64 {
    u32::try_from(square).map_or_else(|_| long_root(square), |square| short_root(square).into())
}

/// The same, two bits at a time. The one of `core` has a table of half a kilobyte.
fn short_root(square: u32) -> u32 {
    let (mut rest, mut root) = (square, 0);
    let mut step = 1 << (31 - (square | 1).leading_zeros() & !1);
    while step > 0 {
        let more = root + step;
        root >>= 1;
        if rest >= more {
            (rest, root) = (rest - more, root + step);
        }
        step >>= 2;
    }
    root
}

#[inline(never)]
fn long_root(square: i64) -> i64 {
    let mut root = 0;
    for bit in (0..=(63 - (square | 1).leading_zeros()) / 2).rev() {
        let more = root | 1 << bit;
        if more * more <= square {
            root = more;
        }
    }
    root
}

/// How far from its middle a circle has its first dot and its last one, in the row that is so far from the middle.
///
/// They are the dots of the midpoint algorithm, which goes along an eighth of the circle one by one. Here a row alone
/// says them, as most of the rows of a large circle are out of sight. `row` is no more than `radius`, and that is less
/// than 2^31.
fn arc(radius: i64, row: i64) -> Run {
    let square = radius * radius;
    // On its side it is the largest `x` with x² - x < radius² - row².
    let beside = match square - row * row {
        0 => 0,
        rest => {
            let root = root(rest - 1);
            root + i64::from(root * (root + 1) < rest)
        }
    };
    if beside > row {
        return (beside, beside);
    }
    // At its top it is the same with both ways changed over, so here more dots than one can be in a row.
    let over = |row: i64| match square - row * (row - 1) - 1 {
        ..0 => -1,
        rest => root(rest),
    };
    (over(row + 1) + 1, over(row).min(row))
}

/// The columns and the rows where a box begins and ends, whatever its size, and how round its corners are.
#[derive(Clone, Copy)]
struct Edges {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
    radius: i64,
}

impl Edges {
    /// None when there is nothing in it. A corner takes half of the shorter side at most.
    fn of(area: Area, radius: i32) -> Option<Self> {
        let [left, top, width, height] = [area.x, area.y, area.width, area.height].map(i64::from);
        let radius = i64::from(radius).clamp(0, (width.min(height) - 1).max(0) / 2);
        let edges = Self { left, top, right: left + width - 1, bottom: top + height - 1, radius };
        (width > 0 && height > 0).then_some(edges)
    }

    fn around(x: i32, y: i32, radius: i32) -> Option<Self> {
        let (x, y, radius) = (i64::from(x), i64::from(y), i64::from(radius));
        let edges = Self { left: x - radius, top: y - radius, right: x + radius, bottom: y + radius, radius };
        (radius >= 0).then_some(edges)
    }

    /// The [`arc`] of the corners in this row, when it goes through them.
    fn corners(self, y: i64) -> Option<Run> {
        let row = (self.top + self.radius - y).max(y - self.bottom + self.radius);
        (row > 0 && row <= self.radius).then(|| arc(self.radius, row))
    }
}

impl Canvas<'_> {
    /// The dots from one place to another, with both of them.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), ink: Ink) {
        let slope = Slope::new(from, to);
        if from.0 == to.0 {
            let (one, other) = (slope.from.1, slope.to.1);
            return self.block((slope.from.0, slope.from.0), (one.min(other), one.max(other)), ink);
        }
        for y in self.rows_in_sight() {
            if let Some(run) = slope.run(y.into()) {
                self.run(y, run, ink);
            }
        }
    }

    /// The line around a triangle. The two sides that leave its first corner are alike, so an arrow has its tip there.
    pub fn triangle(&mut self, corners: [(i32, i32); 3], ink: Ink) {
        for y in self.rows_in_sight() {
            let mut next = i64::MIN;
            for (first, last) in sides(corners, y) {
                self.run(y, (first.max(next), last), ink);
                next = next.max(last + 1);
            }
        }
    }

    /// The same with all that is in it.
    pub fn filled_triangle(&mut self, corners: [(i32, i32); 3], ink: Ink) {
        for y in self.rows_in_sight() {
            if let Some(run) = sides(corners, y).reduce(|all, side| (all.0.min(side.0), all.1.max(side.1))) {
                self.run(y, run, ink);
            }
        }
    }

    /// The line around a circle that has this place in the middle. It is `2 * radius + 1` dots wide.
    pub fn circle(&mut self, x: i32, y: i32, radius: i32, ink: Ink) {
        self.ring(Edges::around(x, y, radius), ink);
    }

    /// The same with all that is in it.
    pub fn disc(&mut self, x: i32, y: i32, radius: i32, ink: Ink) {
        self.solid(Edges::around(x, y, radius), ink);
    }

    /// The line along the edge of an area, with the four dots of its corners. The pieces of a screen have
    /// [`outline`](Self::outline).
    pub fn frame(&mut self, area: Area, ink: Ink) {
        self.ring(Edges::of(area, 0), ink);
    }

    /// The same with round corners.
    pub fn round_frame(&mut self, area: Area, radius: i32, ink: Ink) {
        self.ring(Edges::of(area, radius), ink);
    }

    /// An area with round corners, and all that is in it. Without them it is [`fill`](Self::fill).
    pub fn round_box(&mut self, area: Area, radius: i32, ink: Ink) {
        self.solid(Edges::of(area, radius), ink);
    }

    /// What somebody says: a clear area for the words, with a line around it. Its tail comes 4 dots out of this side,
    /// and `at` is where along the side it is, from the left or from the top.
    pub fn bubble(&mut self, area: Area, toward: Toward, at: i32) {
        self.round_box(area, BUBBLE, Ink::Clear);
        self.round_frame(area, BUBBLE, Ink::Dark);
        let around = Area::new(
            area.x.saturating_sub(TAIL),
            area.y.saturating_sub(TAIL),
            area.width.saturating_add(2 * TAIL),
            area.height.saturating_add(2 * TAIL),
        );
        let mut side = self.turned(around, toward);
        let end = side.width().saturating_sub(1);
        let at = match toward {
            Toward::Up | Toward::Right => at.saturating_add(TAIL),
            Toward::Down | Toward::Left => end.saturating_sub(TAIL).saturating_sub(at),
        };
        let corner = TAIL + BUBBLE + HALF_TAIL;
        let at = at.clamp(corner, end.saturating_sub(corner).max(corner));
        let (tip, feet) = ((at, 0), [-HALF_TAIL, HALF_TAIL].map(|aside| (at.saturating_add(aside), TAIL)));
        side.filled_triangle([tip, feet[0], feet[1]], Ink::Clear);
        feet.into_iter().for_each(|foot| side.line(tip, foot, Ink::Dark));
    }

    /// Takes every other dot away, so that what is there steps back behind what comes over it.
    pub fn dim(&mut self, area: Area) {
        const EVERY_OTHER: u16 = 0x5555;
        /// How many rows go together.
        const TOGETHER: usize = 8;
        let (rows, columns) = (self.rows_in_sight(), self.columns_in_sight());
        let (first, end) = (columns.start.max(area.x), columns.end.min(area.right()));
        let (top, bottom) = (rows.start.max(area.y), rows.end.min(area.bottom()));
        let mut clear = self.with_ink(Ink::Clear);
        for y in (top..bottom).step_by(TOGETHER) {
            for x in (first..end).step_by(16) {
                let there = ((1_u32 << (end - x).min(16)) - 1) as u16;
                let rows: [u16; TOGETHER] = array::from_fn(|row| EVERY_OTHER << ((x + y + row as i32) & 1) & there);
                clear.strokes(x, y, &rows[..TOGETHER.min((bottom - y) as usize)], Way::Across);
            }
        }
    }

    /// Says along the right edge where the part in sight is in the whole: which thing is the first in sight, how many of
    /// them are, and how many there are in all.
    pub fn scroll_bar(&mut self, first: i32, shown: i32, count: i32) {
        list::scroll_bar(self, first, shown, count);
    }

    /// The same along the lower edge, for what goes from left to right.
    pub fn scroll_bar_across(&mut self, first: i32, shown: i32, count: i32) {
        // Seen from the right side of the picture, its left is at the end.
        let first = count.saturating_sub(shown).saturating_sub(first);
        list::scroll_bar(&mut self.turned(self.area(), Toward::Right), first, shown, count);
    }

    fn ring(&mut self, edges: Option<Edges>, ink: Ink) {
        let Some(edges) = edges else { return };
        let Edges { left, top, right, bottom, radius } = edges;
        for y in self.rows_in_sight() {
            let row = i64::from(y);
            let (first, last) = match edges.corners(row) {
                Some(run) => run,
                None if row == top || row == bottom => (0, 0),
                None => continue,
            };
            if first == 0 {
                self.run(y, (left + radius - last, right - radius + last), ink);
            } else {
                self.run(y, (left + radius - last, left + radius - first), ink);
                self.run(y, (right - radius + first, right - radius + last), ink);
            }
        }
        let rows = (top + radius.max(1), bottom - radius.max(1));
        self.block((left, left), rows, ink);
        if right > left {
            self.block((right, right), rows, ink);
        }
    }

    fn solid(&mut self, edges: Option<Edges>, ink: Ink) {
        let Some(edges) = edges else { return };
        let Edges { left, top, right, bottom, radius } = edges;
        for y in self.rows_in_sight() {
            if let Some((_, last)) = edges.corners(y.into()) {
                self.run(y, (left + radius - last, right - radius + last), ink);
            }
        }
        self.block((left, right), (top + radius, bottom - radius), ink);
    }

    fn run(&mut self, y: i32, run: Run, ink: Ink) {
        self.block(run, (y.into(), y.into()), ink);
    }

    fn block(&mut self, columns: Run, rows: Run, ink: Ink) {
        let in_sight = |(first, last): Run, sight: Range<i32>| {
            let (first, end) = (first.max(sight.start.into()), (last + 1).min(sight.end.into()));
            // Both are in sight now, so they are small.
            (first < end).then_some((first as i32, (end - first) as i32))
        };
        let columns = in_sight(columns, self.columns_in_sight());
        let rows = in_sight(rows, self.rows_in_sight());
        if let (Some((x, width)), Some((y, height))) = (columns, rows) {
            self.fill(Area::new(x, y, width, height), ink);
        }
    }
}

/// The dots that the sides of a triangle have in this row, from left to right. Some of them may be of two sides.
fn sides([first, second, third]: [(i32, i32); 3], y: i32) -> impl Iterator<Item = Run> {
    let sides = [(first, second), (first, third), (second, third)];
    let [mut left, mut middle, mut right] = sides.map(|(from, to)| Slope::new(from, to).run(y.into()));
    // By hand, as every row of every triangle comes here, and the sort of `core` is either large or slow.
    order(&mut left, &mut middle);
    order(&mut middle, &mut right);
    order(&mut left, &mut middle);
    [left, middle, right].into_iter().flatten()
}

fn order(first: &mut Option<Run>, last: &mut Option<Run>) {
    if first > last {
        swap(first, last);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::collections::BTreeSet;

    use super::*;
    use crate::{Align, Font, Frame, Icon, Moment, Turn, Weight, drawing};

    type Dots = BTreeSet<(i32, i32)>;

    /// The dots that are dark for a person who holds the device like this.
    fn seen(frame: &Frame, turn: Turn) -> Dots {
        let dots = (0..128).flat_map(|x| (0..64).map(move |y| (x, y)));
        let dark = dots.filter(|(x, y)| frame.is_dark(*x as usize, *y as usize));
        dark.map(|(x, y)| match turn {
            Turn::Landscape => (x, y),
            Turn::LeftHanded => (127 - x, 63 - y),
            Turn::Portrait => (63 - y, x),
        })
        .collect()
    }

    fn drawn(draw: impl FnOnce(&mut Canvas<'_>)) -> Dots {
        let mut frame = Frame::new();
        draw(&mut Canvas::new(&mut frame, Turn::Landscape, Moment::default()));
        seen(&frame, Turn::Landscape)
    }

    /// One dot after the other, as the usual algorithm goes.
    fn walk(from: (i32, i32), to: (i32, i32)) -> Dots {
        let ((mut x, mut y), (wide, high)) = (from, ((to.0 - from.0).abs(), (to.1 - from.1).abs()));
        let mut error = wide - high;
        let mut dots = Dots::from([from]);
        while (x, y) != to {
            let twice = 2 * error;
            if twice > -high {
                error -= high;
                x += (to.0 - from.0).signum();
            }
            if twice < wide {
                error += wide;
                y += (to.1 - from.1).signum();
            }
            dots.insert((x, y));
        }
        dots
    }

    fn walk_around(x: i32, y: i32, radius: i32) -> Dots {
        let (mut across, mut down, mut error) = (radius, 0, 1 - radius);
        let mut dots = Dots::new();
        while across >= down {
            for (dx, dy) in [(across, down), (down, across)] {
                dots.extend([(x + dx, y + dy), (x - dx, y + dy), (x + dx, y - dy), (x - dx, y - dy)]);
            }
            down += 1;
            if error < 0 {
                error += 2 * down + 1;
            } else {
                across -= 1;
                error += 2 * (down - across) + 1;
            }
        }
        dots
    }

    #[test]
    fn a_line_and_a_circle_have_the_dots_of_a_walk_along_them() {
        for to in (-11..=11).flat_map(|x| (-11..=11).map(move |y| (40 + x, 30 + y))) {
            assert_eq!(drawn(|canvas| canvas.line((40, 30), to, Ink::Flip)), walk((40, 30), to), "{to:?}");
        }
        for radius in 0..300 {
            let mut dots = walk_around(50, 31, radius);
            dots.retain(|(x, y)| (0..128).contains(x) && (0..64).contains(y));
            assert_eq!(drawn(|canvas| canvas.circle(50, 31, radius, Ink::Flip)), dots, "{radius}");
        }
    }

    type Shape = fn(&mut Canvas<'_>, [i32; 4]);

    const SHAPES: [Shape; 10] = [
        |canvas, [a, b, c, d]| canvas.line((a, b), (c, d), Ink::Flip),
        |canvas, [a, b, c, d]| canvas.triangle([(a, b), (c, d), (b, c)], Ink::Flip),
        |canvas, [a, b, c, d]| canvas.filled_triangle([(a, b), (c, d), (b, c)], Ink::Flip),
        |canvas, [a, b, c, _]| canvas.circle(a, b, c, Ink::Flip),
        |canvas, [a, b, c, _]| canvas.disc(a, b, c, Ink::Flip),
        |canvas, [a, b, c, d]| canvas.frame(Area::new(a, b, c, d), Ink::Flip),
        |canvas, [a, b, c, d]| canvas.round_frame(Area::new(a, b, c, d), d, Ink::Flip),
        |canvas, [a, b, c, d]| canvas.round_box(Area::new(a, b, c, d), a, Ink::Flip),
        |canvas, [a, b, c, d]| Toward::ALL.into_iter().for_each(|side| canvas.bubble(Area::new(a, b, c, d), side, d)),
        |canvas, [a, b, ..]| canvas.draw_turned(Icon::Gate.drawing(), a, b, Toward::Left),
    ];

    /// What is in sight of a shape is the same as with more room around it, whatever its numbers are.
    #[test]
    fn the_edge_cuts_a_shape_and_does_not_move_it() {
        const PLACES: [i32; 6] = [i32::MIN, -70_000, -3, 9, 40, i32::MAX];
        let part = Area::new(50, 20, 23, 17);
        for numbers in (0..6_usize.pow(4)).map(|at| [1, 6, 36, 216].map(|by| PLACES[at / by % 6])) {
            for (at, shape) in SHAPES.into_iter().enumerate() {
                let cut = drawn(|canvas| shape(&mut canvas.part(part), numbers));
                let mut whole =
                    drawn(|canvas| shape(&mut canvas.part(Area { width: 78, height: 44, ..part }), numbers));
                whole.retain(|(x, y)| *x < part.right() && *y < part.bottom());
                assert_eq!(cut, whole, "{at} {numbers:?}");
            }
        }
    }

    #[test]
    fn what_is_turned_is_the_same_picture_from_another_side() {
        let place = Area::new(0, 0, 40, 25);
        let picture = |canvas: &mut Canvas<'_>| {
            canvas.write("Ação g", 1, 2, Align::Left, Weight::Bold);
            canvas.draw(Icon::Gate.drawing(), 30, 1);
            canvas.line((0, 24), (35, 12), Ink::Dark);
            canvas.filled_triangle([(3, 13), (3, 18), (9, 14)], Ink::Dark);
            let font = Font::new(const { &[('+', drawing!(".#." "###" ".#."))] });
            canvas.write_with(&font, "+?", 20, 21, Align::Left);
            canvas.fill(Area::new(24, 12, 20, 7), Ink::Dark);
            canvas.with_ink(Ink::Clear).write("e", 28, 11, Align::Left, Weight::Regular);
        };
        let mut upright = Frame::new();
        picture(&mut Canvas::new(&mut upright, Turn::Landscape, Moment::default()).part(place));
        let dots = seen(&upright, Turn::Landscape);
        for (turn, toward) in Turn::ALL.into_iter().flat_map(|turn| Toward::ALL.map(|toward| (turn, toward))) {
            let (width, height) = match toward {
                Toward::Up | Toward::Down => (place.width, place.height),
                Toward::Right | Toward::Left => (place.height, place.width),
            };
            let expected = dots.iter().map(|(x, y)| match toward {
                Toward::Up => (*x, *y),
                Toward::Right => (width - 1 - y, *x),
                Toward::Down => (width - 1 - x, height - 1 - y),
                Toward::Left => (*y, height - 1 - x),
            });
            let expected = expected.map(|(x, y)| (x + 9, y + 9)).collect::<Dots>();
            let mut frame = Frame::new();
            let mut canvas = Canvas::new(&mut frame, turn, Moment::default());
            picture(&mut canvas.part(Area::new(4, 6, 60, 50)).turned(Area::new(5, 3, width, height), toward));
            assert_eq!(seen(&frame, turn), expected, "{turn:?} {toward:?}");
            assert!(frame.fit() == upright.fit(), "{turn:?} {toward:?}");
        }
    }
}
