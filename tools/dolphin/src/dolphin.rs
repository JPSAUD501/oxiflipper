// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin, as a puppet. It is one body for every picture: a line from the beak to the tail, how thick it is on each
//! side of that line, and fins that are fixed to it. A pose bends the line, and all else follows.

use crate::picture::{Ink, Picture, Point, is_inside};

#[derive(Clone, Copy, Debug)]
pub struct Dolphin {
    /// The middle of its body.
    pub at: Point,
    /// From the beak to where the tail fin begins. All of it is drawn a fifth longer.
    pub size: f32,
    /// Where it swims to, in degrees. 0 is ahead, and 90 up.
    pub heading: f32,
    /// How much the whole body is bent, in degrees. With more than 0 its back is the outer side, as in a leap.
    pub bend: f32,
    /// The last third of it, up or down, in degrees.
    pub tail: f32,
    /// The head, up or down, in degrees.
    pub nod: f32,
    /// The fin at its chest: 0 lies back along the body, 90 points down.
    pub fin: f32,
    /// How far its beak is open, in degrees.
    pub mouth: f32,
    pub eye: Eye,
    pub faces_left: bool,
    /// Less than 1 while it turns around, when one sees less of its length.
    pub width: f32,
    /// At night the line around its back is thicker, so that one sees it at half the size, too.
    pub is_moonlit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Eye {
    Open,
    /// It looks at something over it, under it, or behind it.
    Up,
    Down,
    Back,
    /// It did not expect that.
    Wide,
    Shut,
    Glad,
    Cross,
    /// Its lid is half down.
    Tired,
}

impl Dolphin {
    pub const fn new(x: f32, y: f32, size: f32) -> Self {
        Self {
            at: (x, y),
            size,
            heading: 0.0,
            bend: 14.0,
            tail: 0.0,
            nod: 0.0,
            fin: 40.0,
            mouth: 0.0,
            eye: Eye::Open,
            faces_left: false,
            width: 1.0,
            is_moonlit: false,
        }
    }
}

/// How far the back and the belly are from the line, by the way from the beak to the tail. All of it in parts of the size.
const BACK: [(f32, f32); 12] = [
    (0.0, 0.012),
    (0.02, 0.026),
    (0.08, 0.032),
    (0.12, 0.050),
    (0.15, 0.112),
    (0.20, 0.158),
    (0.30, 0.182),
    (0.44, 0.176),
    (0.60, 0.132),
    (0.76, 0.074),
    (0.90, 0.038),
    (1.0, 0.030),
];
const BELLY: [(f32, f32); 12] = [
    (0.0, 0.012),
    (0.02, 0.030),
    (0.08, 0.044),
    (0.13, 0.066),
    (0.19, 0.108),
    (0.28, 0.142),
    (0.40, 0.158),
    (0.54, 0.134),
    (0.68, 0.088),
    (0.80, 0.052),
    (0.92, 0.032),
    (1.0, 0.028),
];
/// Where the dark of the back ends and the light of the belly begins, as far from the line as here. It is the mouth, too.
const SIDE: [(f32, f32); 9] = [
    (0.0, 0.0),
    (0.10, -0.006),
    (0.15, 0.010),
    (0.185, 0.022),
    (0.225, -0.018),
    (0.30, -0.052),
    (0.46, -0.066),
    (0.70, -0.050),
    (0.82, -0.056),
];

/// Between the points of a table, without corners.
fn along(table: &[(f32, f32)], at: f32) -> f32 {
    let last = table.len() - 1;
    if at <= table[0].0 {
        return table[0].1;
    }
    let Some(next) = table.iter().position(|(place, _)| *place >= at) else { return table[last].1 };
    let (from, to) = (table[next - 1], table[next]);
    let slope = |at: usize| {
        let (before, after) = (table[at.saturating_sub(1)], table[(at + 1).min(last)]);
        (after.1 - before.1) / (after.0 - before.0)
    };
    let width = to.0 - from.0;
    let t = (at - from.0) / width;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * from.1
        + (t3 - 2.0 * t2 + t) * width * slope(next - 1)
        + (3.0 * t2 - 2.0 * t3) * to.1
        + (t3 - t2) * width * slope(next)
}

/// Into how many pieces the line of the body is cut.
const PIECES: usize = 96;
/// How many pieces a first look for the nearest one goes on at a time.
const COARSE: usize = 8;
/// The piece in the middle, which stays where it is whatever the pose.
const MIDDLE: usize = PIECES * 2 / 5;

/// The line of the body in a pose, from the beak to the tail.
struct Line {
    points: [Point; PIECES + 1],
    /// Which way the beak is from each of them, in radians.
    ways: [f32; PIECES + 1],
    size: f32,
}

impl Line {
    fn new(dolphin: &Dolphin) -> Self {
        let way = |piece: usize| {
            let at = piece as f32 / PIECES as f32;
            let middle = MIDDLE as f32 / PIECES as f32;
            let head = ((0.34 - at) / 0.22).clamp(0.0, 1.0);
            let tail = ((at - 0.56) / 0.44).clamp(0.0, 1.0);
            let degrees = dolphin.heading + dolphin.bend * (at - middle) + dolphin.nod * head - dolphin.tail * tail;
            degrees.to_radians()
        };
        let ways = std::array::from_fn(way);
        let mut points = [dolphin.at; PIECES + 1];
        let step = dolphin.size / PIECES as f32;
        for piece in (0..MIDDLE).rev() {
            let (x, y) = points[piece + 1];
            points[piece] = (x + step * ways[piece].cos(), y - step * ways[piece].sin());
        }
        for piece in MIDDLE + 1..=PIECES {
            let (x, y) = points[piece - 1];
            points[piece] = (x - step * ways[piece].cos(), y + step * ways[piece].sin());
        }
        Self { points, ways, size: dolphin.size }
    }

    /// From a place on the body, by how far from the beak and how far to the back, in parts of its size. It may be behind
    /// the tail.
    fn place(&self, at: f32, up: f32) -> Point {
        let piece = (at.clamp(0.0, 1.0) * PIECES as f32).round() as usize;
        let ((x, y), way) = (self.points[piece], self.ways[piece]);
        let behind = (at - piece as f32 / PIECES as f32) * self.size;
        let up = up * self.size;
        (x - behind * way.cos() - up * way.sin(), y + behind * way.sin() - up * way.cos())
    }

    /// The other way round: which place of the body this is.
    fn find(&self, place: Point) -> (f32, f32) {
        let far = |piece: &usize| (place.0 - self.points[*piece].0).powi(2) + (place.1 - self.points[*piece].1).powi(2);
        let nearest = |pieces: &mut dyn Iterator<Item = usize>| {
            pieces.min_by(|one, other| far(one).total_cmp(&far(other))).unwrap_or(0)
        };
        // It is never bent so much that a part of it that is far along the line is nearer.
        let about = nearest(&mut (0..=PIECES).step_by(COARSE));
        let piece = nearest(&mut (about.saturating_sub(COARSE)..=(about + COARSE).min(PIECES)));
        let ((x, y), way) = (self.points[piece], self.ways[piece]);
        let (dx, dy) = (place.0 - x, place.1 - y);
        let ahead = dx * way.cos() - dy * way.sin();
        let up = -dx * way.sin() - dy * way.cos();
        (piece as f32 / PIECES as f32 - ahead / self.size, up / self.size)
    }

    fn polygon(&self, points: &[(f32, f32)]) -> Vec<Point> {
        points.iter().map(|(at, up)| self.place(*at, *up)).collect()
    }
}

/// From the front of its foot, over the tip, and back under it.
const BACK_FIN: [(f32, f32); 9] = [
    (0.36, 0.14),
    (0.42, 0.215),
    (0.48, 0.265),
    (0.55, 0.300),
    (0.62, 0.315),
    (0.59, 0.262),
    (0.58, 0.21),
    (0.60, 0.15),
    (0.60, 0.08),
];
const TAIL_FIN: [(f32, f32); 13] = [
    (0.95, 0.030),
    (1.00, 0.055),
    (1.05, 0.105),
    (1.12, 0.150),
    (1.20, 0.170),
    (1.15, 0.095),
    (1.115, 0.0),
    (1.14, -0.085),
    (1.18, -0.150),
    (1.10, -0.130),
    (1.04, -0.090),
    (1.00, -0.050),
    (0.95, -0.030),
];
/// Lying along the body, from its root back.
const CHEST_FIN: [(f32, f32); 8] = [
    (-0.035, 0.0),
    (0.00, 0.042),
    (0.07, 0.044),
    (0.14, 0.028),
    (0.205, -0.010),
    (0.13, -0.030),
    (0.06, -0.036),
    (0.00, -0.034),
];
const CHEST: (f32, f32) = (0.345, -0.075);
/// The lower half of its beak while that is open, from the place where it turns.
const JAW: [(f32, f32); 5] = [(0.0, 0.0), (-0.125, 0.012), (-0.150, -0.012), (-0.110, -0.040), (0.03, -0.075)];
const HINGE: (f32, f32) = (0.15, 0.004);

impl Dolphin {
    /// Drawn with a light line around it, so that it stands apart from the water and the night.
    pub fn draw(&self, on: &mut Picture) {
        self.draw_over(on, f32::MAX);
    }

    /// Only what is over this row, as when the rest is under water.
    pub fn draw_over(&self, on: &mut Picture, sea: f32) {
        if self.faces_left {
            let mut other = on.mirrored();
            let at = (on.width as f32 - self.at.0, self.at.1);
            Self { faces_left: false, at, ..*self }.draw_over(&mut other, sea);
            *on = other.mirrored();
            return;
        }
        self.draw_body(on, sea);
        self.draw_fin(on, sea);
        if self.eye_at().1 + 2.0 < sea {
            self.draw_eye(on);
        }
    }

    /// Without the fin at its chest and without its eye. It faces right.
    pub fn draw_body(&self, on: &mut Picture, sea: f32) {
        let line = Line::new(self);
        let long = |place| self.long(place);
        let (back_fin, tail_fin) = (line.polygon(&BACK_FIN), line.polygon(&TAIL_FIN));
        let is_open = self.mouth > 1.0;
        let is_body = |place: Point| {
            let (at, up) = line.find(place);
            // With an open beak, only the upper half of it is there.
            if is_open && at < HINGE.0 - 0.01 && up < -0.004 {
                return false;
            }
            (-0.01..=1.01).contains(&at) && (-along(&BELLY, at)..=along(&BACK, at)).contains(&up)
        };
        let jaw = self.jaw(&line);
        let is_jaw = |place: Point| is_open && is_inside(&jaw, place);
        let is_near = |(x, y): Point| (x - self.at.0).abs().max((y - self.at.1).abs()) < self.size;
        let is_dolphin = |place: Point| {
            is_near(place)
                && (is_body(place) || is_inside(&back_fin, place) || is_inside(&tail_fin, place) || is_jaw(place))
        };
        on.shape_in_front(Ink::Dark, self.is_moonlit, |place| place.1 < sea && is_dolphin(long(place)));

        // The belly is light, and the edge around it stays.
        let edge = 1.05 / self.size;
        on.shape(Ink::Light, |place| {
            let is_over = place.1 < sea;
            let place = long(place);
            if !(is_over && is_near(place)) {
                return false;
            }
            let (at, up) = line.find(place);
            let is_there = (0.035..0.84).contains(&at) && up < along(&SIDE, at) && up > edge - along(&BELLY, at);
            is_there && is_body(place)
        });
    }

    pub fn draw_fin(&self, on: &mut Picture, sea: f32) {
        let fin = self.chest_fin(&Line::new(self));
        on.shape(Ink::Dark, |place| place.1 < sea && is_inside(&fin, self.long(place)));
    }

    /// The place on its whole length of one that is seen while it turns.
    fn long(&self, (x, y): Point) -> Point {
        (self.at.0 + (x - self.at.0) / self.width, y)
    }

    /// The middle of its eye.
    fn eye_at(&self) -> Point {
        let (x, y) = self.place(0.225, 0.082);
        (self.at.0 + (x - self.at.0) * self.width, y)
    }

    /// Where a place on its body is, by how far from the beak and how far to the back, in parts of its size.
    pub fn place(&self, at: f32, up: f32) -> Point {
        Line::new(self).place(at, up)
    }

    /// It turns at its root, and does not bend with the body.
    fn chest_fin(&self, line: &Line) -> Vec<Point> {
        let (root, way) = (line.place(CHEST.0, CHEST.1), line.ways[(CHEST.0 * PIECES as f32) as usize]);
        let (sin, cos) = (way + self.fin.to_radians()).sin_cos();
        let turned = |(back, up): &(f32, f32)| {
            let (back, up) = (back * self.size, up * self.size);
            (root.0 - back * cos - up * sin, root.1 + back * sin - up * cos)
        };
        CHEST_FIN.iter().map(turned).collect()
    }

    /// It turns at the corner of the mouth.
    fn jaw(&self, line: &Line) -> Vec<Point> {
        let (root, way) = (line.place(HINGE.0, HINGE.1), line.ways[(HINGE.0 * PIECES as f32) as usize]);
        let (sin, cos) = (way - self.mouth.to_radians()).sin_cos();
        let turned = |(back, up): &(f32, f32)| {
            let (back, up) = (back * self.size, up * self.size);
            (root.0 - back * cos - up * sin, root.1 + back * sin - up * cos)
        };
        JAW.iter().map(turned).collect()
    }

    pub fn draw_eye(&self, on: &mut Picture) {
        let (x, y) = self.eye_at();
        let is_near = self.size > 34.0;
        let is_close = self.size > 46.0;
        let rows: &[&str] = match self.eye {
            Eye::Open if is_close => &[".ooo.", "oo##o", "oo##o", "ooooo", ".ooo."],
            Eye::Up if is_close => &[".o##.", "oo##o", "ooooo", "ooooo", ".ooo."],
            Eye::Down if is_close => &[".ooo.", "ooooo", "ooooo", "oo##o", ".o##."],
            Eye::Back if is_close => &[".ooo.", "##ooo", "##ooo", "ooooo", ".ooo."],
            Eye::Wide if is_close => &[".ooo.", "ooooo", "oo#oo", "ooooo", ".ooo."],
            Eye::Cross if is_close => &["o....", "ooo..", "oo##o", "oo##o", ".ooo."],
            Eye::Tired if is_close => &["ooooo", "oo##o", ".o##."],
            Eye::Shut if is_close => &["o...o", "o...o", ".ooo."],
            Eye::Glad if is_close => &[".ooo.", "o...o", "o...o"],
            Eye::Open if is_near => &[".oo.", "oo#o", "oo#o", ".oo."],
            Eye::Up if is_near => &[".o#.", "oo#o", "oooo", ".oo."],
            Eye::Down if is_near => &[".oo.", "oooo", "oo#o", ".o#."],
            Eye::Back if is_near => &[".oo.", "#ooo", "#ooo", ".oo."],
            Eye::Wide if is_near => &[".oo.", "oooo", "oo#o", ".oo."],
            Eye::Cross if is_near => &["o...", "ooo.", "o##o", ".oo."],
            Eye::Tired if is_near => &["oooo", "oo#o", ".oo."],
            Eye::Shut if is_near => &["o..o", ".oo."],
            Eye::Glad if is_near => &[".oo.", "o..o"],
            Eye::Shut | Eye::Glad => &["oo"],
            Eye::Open | Eye::Up | Eye::Down | Eye::Back | Eye::Wide | Eye::Cross | Eye::Tired => &["oo", "oo"],
        };
        let (width, height) = (rows[0].len() as f32, rows.len() as f32);
        let (left, top) = ((x - width / 2.0).round() as i32, (y - height / 2.0).round() as i32);
        for (row, line) in (0..).zip(rows) {
            for (column, letter) in (0..).zip(line.bytes()) {
                match letter {
                    b'o' => on.dot(left + column, top + row, Ink::Light),
                    b'#' => on.dot(left + column, top + row, Ink::Dark),
                    _ => {}
                }
            }
        }
    }
}
