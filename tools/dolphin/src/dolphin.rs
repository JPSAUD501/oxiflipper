// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin, as a puppet. It is one body for every picture: a line from the beak to the tail, how thick it is on each
//! side of that line, and fins that are fixed to it. A pose bends the line, and all else follows. Its curves are those of the
//! one in the firmware. What only the stories need is here: a beak that opens, more eyes, and a light line around it.

use oxiflipper_design::dolphin::{
    Dolphin as Puppet,
    curves::{BACK, BACK_FIN, BELLY, CHEST, CHEST_FIN, Curve, EYE, LIGHT, SIDE, TAIL_FIN, along, part},
    water::Wading,
};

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

    fn polygon(&self, points: &Curve) -> Vec<Point> {
        points.iter().map(|(at, up)| self.place(part(*at), part(*up))).collect()
    }

    /// A shape that turns by itself at its root, by so many degrees, and does not bend with the body.
    fn turned(&self, points: &Curve, root: (i16, i16), degrees: f32) -> Vec<Point> {
        let (x, y) = self.place(part(root.0), part(root.1));
        let (sin, cos) = (self.ways[root.0 as usize * PIECES / 1000] + degrees.to_radians()).sin_cos();
        let place = |(back, up): &(i16, i16)| {
            let (back, up) = (part(*back) * self.size, part(*up) * self.size);
            (x - back * cos - up * sin, y + back * sin - up * cos)
        };
        points.iter().map(place).collect()
    }
}

impl Dolphin {
    /// How it goes through the water when the surface is at this row.
    pub fn wades(&self, surface: f32) -> Option<Wading> {
        let Self { at: (x, y), size, heading, bend, tail, nod, fin, width, .. } = *self;
        let width = if self.faces_left { -width } else { width };
        Puppet { heading, bend, tail, nod, fin, width, ..Puppet::new(x, y, size) }.wades(surface)
    }
}

/// The lower half of its beak while that is open, from the place where it turns.
const JAW: [(i16, i16); 5] = [(0, 0), (-125, 12), (-150, -12), (-110, -40), (30, -75)];
const HINGE: (i16, i16) = (150, 4);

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
            if is_open && at < part(HINGE.0) - 0.01 && up < -0.004 {
                return false;
            }
            (-0.01..=1.01).contains(&at) && (-along(&BELLY, at)..=along(&BACK, at)).contains(&up)
        };
        let jaw = line.turned(&JAW, HINGE, -self.mouth);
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
            let is_there =
                (part(LIGHT.0)..part(LIGHT.1)).contains(&at) && up < along(&SIDE, at) && up > edge - along(&BELLY, at);
            is_there && is_body(place)
        });
    }

    pub fn draw_fin(&self, on: &mut Picture, sea: f32) {
        let fin = Line::new(self).turned(&CHEST_FIN, CHEST, self.fin);
        on.shape(Ink::Dark, |place| place.1 < sea && is_inside(&fin, self.long(place)));
    }

    /// The place on its whole length of one that is seen while it turns.
    fn long(&self, (x, y): Point) -> Point {
        (self.at.0 + (x - self.at.0) / self.width, y)
    }

    /// The middle of its eye.
    fn eye_at(&self) -> Point {
        let (x, y) = self.place(part(EYE.0), part(EYE.1));
        (self.at.0 + (x - self.at.0) * self.width, y)
    }

    /// Where a place on its body is, by how far from the beak and how far to the back, in parts of its size.
    pub fn place(&self, at: f32, up: f32) -> Point {
        Line::new(self).place(at, up)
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
