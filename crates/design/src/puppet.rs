// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin as a puppet: a line from the beak to the tail, the curves around it, and fins that go with it. A pose bends
//! the line and all else follows, so each picture of a movement is drawn as it is needed, and none is kept. It is the same
//! body as in the theme of ours, because the curves come from there: see `tools/dolphin`.

mod curves;

use crate::{
    canvas::{Area, Canvas},
    frame::Ink,
};

/// Parts of a dot and of a degree. Everything in between is counted in them, because the chip has better use for its time
/// than numbers with a point.
pub(crate) const FINE: i32 = 64;

/// Into how many pieces the line of the body is cut, and the one that stays where it is whatever the pose.
const PIECES: usize = 20;
const MIDDLE: usize = 8;
/// The size of the body in the curves.
const WHOLE: i32 = 1024;

/// Where its eye is, and the root of the fin at its chest, on the curves.
const EYE: (i16, i16) = (230, 84);
const CHEST: (i16, i16) = (353, -77);
/// How far behind the beak its scars begin, high on the back.
const SCARS: [i16; 2] = [320, 405];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Eye {
    #[default]
    Open,
    /// It looks at something over it, or under it.
    Up,
    Down,
    Shut,
    Glad,
    Cross,
}

/// How it is at one moment. The angles are in degrees, and the places in dots.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Pose {
    /// The middle of its body.
    pub x: i16,
    pub y: i16,
    /// Where it swims to: 0 is ahead, and 90 up.
    pub heading: i16,
    /// How much all of it is bent. With more than 0 its back is the outer side, as in a leap.
    pub bend: i16,
    /// The last third of it, up or down.
    pub tail: i16,
    /// The head, up or down.
    pub nod: i16,
    /// The fin at its chest: 0 lies back along the body, 90 points down.
    pub fin: i16,
    pub eye: Eye,
}

impl Pose {
    pub const fn at(x: i16, y: i16, heading: i16) -> Self {
        Self { x, y, heading, bend: 14, tail: 0, nod: 0, fin: 40, eye: Eye::Open }
    }

    pub const fn bent(self, bend: i16) -> Self {
        Self { bend, ..self }
    }

    pub const fn nod(self, nod: i16) -> Self {
        Self { nod, ..self }
    }

    pub const fn fin(self, fin: i16) -> Self {
        Self { fin, ..self }
    }

    pub const fn eye(self, eye: Eye) -> Self {
        Self { eye, ..self }
    }
}

/// The body in a pose, or on its way from one to the next, in [`FINE`] parts.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Puppet {
    pub x: i32,
    pub y: i32,
    pub heading: i32,
    pub bend: i32,
    pub tail: i32,
    pub nod: i32,
    pub fin: i32,
    pub eye: Eye,
    /// From the beak to where the tail fin begins, in dots. All of it is drawn a fifth longer.
    pub size: i32,
    /// How much of its length one sees. Less than [`FINE`] while it turns around, and under 0 when it faces left.
    pub across: i32,
    /// An old one has a bite out of the fin on its back, and two scars behind its eye.
    pub is_old: bool,
}

/// A place on the display, in [`FINE`] parts of a dot.
type Point = (i16, i16);

impl Puppet {
    pub const fn new(pose: Pose, size: i32) -> Self {
        Self {
            x: pose.x as i32 * FINE,
            y: pose.y as i32 * FINE,
            heading: pose.heading as i32 * FINE,
            bend: pose.bend as i32 * FINE,
            tail: pose.tail as i32 * FINE,
            nod: pose.nod as i32 * FINE,
            fin: pose.fin as i32 * FINE,
            eye: pose.eye,
            size,
            across: FINE,
            is_old: false,
        }
    }

    /// `far` of the way from one pose to the next, from 0 to [`WAY`]. The eye is the one of where it comes from.
    pub const fn between(from: Pose, to: Pose, far: i32, size: i32) -> Self {
        const fn mix(from: i16, to: i16, far: i32) -> i32 {
            from as i32 * FINE + (to as i32 - from as i32) * FINE * far / WAY
        }
        Self {
            x: mix(from.x, to.x, far),
            y: mix(from.y, to.y, far),
            heading: mix(from.heading, to.heading, far),
            bend: mix(from.bend, to.bend, far),
            tail: mix(from.tail, to.tail, far),
            nod: mix(from.nod, to.nod, far),
            fin: mix(from.fin, to.fin, far),
            ..Self::new(from, size)
        }
    }

    /// Dark, with its belly light, and with a light line around it that keeps it apart from what is behind.
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let line = Bones::of(self);
        let body = curves::BODY.map(|point| line.place(point));
        let mut back_fin = curves::BACK_FIN.map(|point| line.place(point));
        if self.is_old {
            back_fin[6] = line.place((560, 215));
            back_fin[5] = line.place((520, 235));
        }
        let tail_fin = curves::TAIL_FIN.map(|point| line.place(point));
        let shapes: [&[Point]; 3] = [&body, &back_fin, &tail_fin];
        for shape in shapes {
            spans(shape, |row, from, width| {
                canvas.fill(Area::new(from - 1, row, width + 2, 1), Ink::Clear);
                canvas.fill(Area::new(from, row - 1, width, 3), Ink::Clear);
            });
        }
        let mut dark = |shape: &[Point]| {
            spans(shape, |row, from, width| canvas.fill(Area::new(from, row, width, 1), Ink::Dark));
        };
        shapes.into_iter().for_each(&mut dark);

        // The line under the belly is a dot wide, whatever the size.
        let edge = (WHOLE * 9 / 8 / self.size.max(1)) as i16;
        let mut light = [(0, 0); 2 * curves::SIDE.len()];
        let (over, under) = light.split_at_mut(curves::SIDE.len());
        for (place, point) in over.iter_mut().zip(curves::SIDE) {
            *place = line.place(point);
        }
        for (place, (at, up)) in under.iter_mut().rev().zip(curves::UNDER) {
            let up = up
                .saturating_add(edge)
                .min(curves::SIDE.iter().find(|(side, _)| *side == at).map_or(up, |side| side.1));
            *place = line.place((at, up));
        }
        spans(&light, |row, from, width| canvas.fill(Area::new(from, row, width, 1), Ink::Clear));

        let fin = self.chest_fin(&line);
        spans(&fin, |row, from, width| canvas.fill(Area::new(from, row, width, 1), Ink::Dark));
        if self.is_old {
            for (at, up) in SCARS.into_iter().flat_map(|at| (0..=4).map(move |step| (at + 9 * step, 120 - 20 * step))) {
                let (x, y) = line.place((at, up));
                canvas.dot(i32::from(x).div_euclid(FINE), i32::from(y).div_euclid(FINE), Ink::Clear);
            }
        }
        self.draw_eye(canvas, line.place(EYE));
    }

    /// Where a place on its body is on the display, in dots, by the curves of the body.
    pub fn place(&self, at: i16, up: i16) -> (i32, i32) {
        let (x, y) = Bones::of(self).place((at, up));
        (i32::from(x) / FINE, i32::from(y) / FINE)
    }

    /// It turns at its root, and does not bend with the body.
    fn chest_fin(&self, line: &Bones) -> [Point; curves::CHEST_FIN.len()] {
        let way = line.way(usize::from(CHEST.0.unsigned_abs()) * PIECES / WHOLE as usize) + self.fin;
        let (sin, cos) = (sin(way), cos(way));
        let root = line.straight(CHEST);
        curves::CHEST_FIN.map(|(back, up)| {
            let (back, up) = (i32::from(back) * self.size, i32::from(up) * self.size);
            // Parts of the curves, times the size, times those of the angle: 1024 * 1024 / 64.
            let (x, y) = ((back * cos + up * sin) >> 14, (back * sin - up * cos) >> 14);
            line.turned((root.0 - x, root.1 + y))
        })
    }

    fn draw_eye(&self, canvas: &mut Canvas<'_>, (x, y): Point) {
        let rows: &[u8] = match (self.eye, self.size) {
            // Each row is 5 dots, the first one in the highest of five bits.
            (Eye::Open, 44..) => &[0b01110, 0b11001, 0b11001, 0b11111, 0b01110],
            (Eye::Up, 44..) => &[0b01001, 0b11001, 0b11111, 0b11111, 0b01110],
            (Eye::Down, 44..) => &[0b01110, 0b11111, 0b11111, 0b11001, 0b01001],
            (Eye::Cross, 44..) => &[0b10000, 0b11100, 0b11001, 0b11001, 0b01110],
            (Eye::Shut, 44..) => &[0b10001, 0b01110],
            (Eye::Glad, 44..) => &[0b01110, 0b11011],
            (Eye::Open | Eye::Up, 32..) => &[0b01100, 0b11010, 0b11110, 0b01100],
            (Eye::Down, 32..) => &[0b01100, 0b11110, 0b11010, 0b01100],
            (Eye::Cross, 32..) => &[0b10000, 0b11100, 0b11010, 0b01100],
            (Eye::Shut, 32..) => &[0b10010, 0b01100],
            (Eye::Glad, 32..) => &[0b01100, 0b10010],
            (Eye::Shut | Eye::Glad, _) => &[0b11000],
            _ => &[0b11000, 0b11000],
        };
        let wide = match self.size {
            44.. => 5,
            32.. => 4,
            _ => 2,
        };
        let large = if self.size >= 80 { 2 } else { 1 };
        let corner = |place: i16, long: i32| (2 * i32::from(place) / FINE - long * large + 1).div_euclid(2);
        let (left, top) = (corner(x, wide), corner(y, rows.len() as i32));
        for (row, dots) in (0..).zip(rows) {
            for column in (0..wide).filter(|column| dots >> (4 - column) & 1 == 1) {
                // The light in it is on the same side whichever way it faces, as the light of a day is.
                canvas.fill(Area::new(left + large * column, top + large * row, large, large), Ink::Clear);
            }
        }
    }
}

/// All of the way from one pose to the next.
pub(crate) const WAY: i32 = 1024;

/// The line of the body in a pose, from the beak to the tail.
struct Bones {
    points: [(i32, i32); PIECES + 1],
    /// Which way the beak is from each of them.
    ways: [i32; PIECES + 1],
    size: i32,
    x: i32,
    across: i32,
}

impl Bones {
    fn of(puppet: &Puppet) -> Self {
        let way = |piece: usize| {
            let piece = piece as i32;
            // The head is the first third of it, and the tail the last half: both begin softly.
            let head = ((68 - 10 * piece) * FINE / 44).clamp(0, FINE);
            let tail = ((10 * piece - 112) * FINE / 88).clamp(0, FINE);
            let bent = puppet.bend * (piece - MIDDLE as i32) / PIECES as i32;
            puppet.heading + bent + (puppet.nod * head - puppet.tail * tail) / FINE
        };
        let ways = core::array::from_fn(way);
        let mut points = [(puppet.x, puppet.y); PIECES + 1];
        let step = puppet.size * FINE / PIECES as i32;
        for piece in (0..MIDDLE).rev() {
            let (x, y) = points[piece + 1];
            points[piece] = (x + step * cos(ways[piece]) / WHOLE, y - step * sin(ways[piece]) / WHOLE);
        }
        for piece in MIDDLE + 1..=PIECES {
            let (x, y) = points[piece - 1];
            points[piece] = (x - step * cos(ways[piece]) / WHOLE, y + step * sin(ways[piece]) / WHOLE);
        }
        Self { points, ways, size: puppet.size, x: puppet.x, across: puppet.across }
    }

    fn way(&self, piece: usize) -> i32 {
        self.ways[piece.min(PIECES)]
    }

    /// From a place on the body, by how far from the beak and how far to the back. It may be behind the tail.
    fn straight(&self, (at, up): (i16, i16)) -> (i32, i32) {
        let along = i32::from(at) * PIECES as i32;
        let piece = (along / WHOLE).clamp(0, PIECES as i32 - 1) as usize;
        let rest = along - piece as i32 * WHOLE;
        let mix = |from: i32, to: i32| from + (to - from) * rest / WHOLE;
        let (from, to) = (self.points[piece], self.points[piece + 1]);
        let way = mix(self.ways[piece], self.ways[piece + 1]);
        let up = i32::from(up) * self.size;
        (mix(from.0, to.0) - ((up * sin(way)) >> 14), mix(from.1, to.1) - ((up * cos(way)) >> 14))
    }

    fn place(&self, point: (i16, i16)) -> Point {
        self.turned(self.straight(point))
    }

    /// As one sees it while it turns around.
    fn turned(&self, (x, y): (i32, i32)) -> Point {
        let near = |place: i32| place.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        (near(self.x + (x - self.x) * self.across / FINE), near(y))
    }
}

/// How many times a row may go in and out of a shape.
const CROSSES: usize = 8;

/// Gives each row of what is inside the lines from point to point: its number, where it begins and how wide it is. A dot is
/// inside when its middle is. What is thinner than a dot has one, or the tips of the fins would come and go.
fn spans(points: &[Point], mut give: impl FnMut(i32, i32, i32)) {
    let rows = |place: i16| i32::from(place).div_euclid(FINE);
    let top = points.iter().map(|point| rows(point.1)).min().unwrap_or(0);
    let bottom = points.iter().map(|point| rows(point.1)).max().unwrap_or(-1);
    // Nothing is drawn that far out, whatever the numbers say.
    for row in top.max(-1)..=bottom.min(128) {
        let middle = row * FINE + FINE / 2;
        let mut crosses = [0; CROSSES];
        let mut count = 0;
        let mut before = points[points.len() - 1];
        for &point in points {
            let (from, to) = ((i32::from(before.0), i32::from(before.1)), (i32::from(point.0), i32::from(point.1)));
            before = point;
            if (from.1 > middle) == (to.1 > middle) || count == CROSSES {
                continue;
            }
            let x = from.0 + (to.0 - from.0) * (middle - from.1) / (to.1 - from.1);
            // In their order, from left to right.
            let place = crosses[..count].iter().position(|other| *other > x).unwrap_or(count);
            crosses.copy_within(place..count.min(CROSSES - 1), place + 1);
            crosses[place] = x;
            count += 1;
        }
        for ends in crosses[..count].as_chunks::<2>().0 {
            let from = (ends[0] + FINE / 2 - 1).div_euclid(FINE);
            let to = (ends[1] - FINE / 2 - 1).div_euclid(FINE);
            if to >= from {
                give(row, from, to - from + 1);
            } else if 2 * (ends[1] - ends[0]) >= FINE {
                give(row, (ends[0] + ends[1]).div_euclid(2 * FINE), 1);
            }
        }
    }
}

/// In 1/1024, of an angle in [`FINE`] parts of a degree. It is the parabola of Bhaskara, never more than 2/1024 from the true
/// one, which needs no table.
pub(crate) const fn sin(angle: i32) -> i32 {
    const HALF: i32 = 180 * FINE;
    let angle = angle.rem_euclid(2 * HALF);
    let (angle, sign) = if angle >= HALF { (angle - HALF, -1) } else { (angle, 1) };
    let product = (angle * (HALF - angle)) >> 8;
    // 40500 square degrees, in the same parts.
    sign * 4 * 1024 * product / (40_500 * ((FINE * FINE) >> 8) - product)
}

/// The angle of a slope that goes up this much for that much along, which is not less than 0. The curve is never more than
/// a third of a degree from the true one.
pub(crate) const fn degrees(up: i32, along: i32) -> i32 {
    let steep = up.abs();
    let angle = if steep > along { 90 * FINE - part(along, steep) } else { part(steep, along) };
    return if up < 0 { -angle } else { angle };

    /// Up to 45 degrees.
    const fn part(less: i32, more: i32) -> i32 {
        let slope = less * 1024 / if more == 0 { 1 } else { more };
        (45 * 1024 + 16 * (1024 - slope)) * slope / 1024 / (1024 / FINE)
    }
}

pub(crate) const fn cos(angle: i32) -> i32 {
    sin(angle + 90 * FINE)
}
