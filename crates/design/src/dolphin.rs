// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin as a puppet that can take any pose: a line from its beak to its tail, how thick it is on each side of that
//! line, and fins that are fixed to it. A pose bends the line and all else follows, so between two poses there is always
//! another one. Its [`curves`] are the whole of it, and take less room than a few pictures of it would.

pub mod curves;
pub(crate) mod leap;
pub mod water;

use oxiflipper_stays::Stays;

use crate::{Canvas, Ink, shape};
use curves::{BACK, BACK_FIN, BELLY, CHEST, CHEST_FIN, Curve, EYE, LIGHT, SIDE, TAIL_FIN, along, part};

/// A pose. Places are in dots from the corner of the canvas, and angles in degrees.
#[derive(Clone, Copy, PartialEq, Debug, Stays)]
pub struct Dolphin {
    /// The middle of its body.
    pub at: (f32, f32),
    /// From the beak to where the tail fin begins. All of it is drawn a fifth longer.
    pub size: f32,
    /// Where it swims to. 0 is ahead, and 90 up.
    pub heading: f32,
    /// How much the whole body is bent. With more than 0 its back is the outer side, as in a leap.
    pub bend: f32,
    /// The last third of it, up or down.
    pub tail: f32,
    /// The head, up or down.
    pub nod: f32,
    /// The fin at its chest: 0 lies back along the body, 90 points down.
    pub fin: f32,
    /// 1 when it faces right, -1 when it faces left, and between them while it turns around.
    pub width: f32,
    pub eye: Eye,
    /// An old one has a bite out of the fin on its back, and two scars behind its eye.
    pub is_old: bool,
}

#[derive(Clone, Copy, PartialEq, Debug, Stays)]
pub struct Eye {
    /// Where it looks, in dots of the pupil: ahead or behind, and up or down. At 0 it looks at the person.
    pub ahead: f32,
    pub up: f32,
    /// From 0, which is open, to 1.
    pub lid: f32,
    pub mood: Mood,
}

/// Each has a shape of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Mood {
    #[default]
    Calm,
    Glad,
    Cross,
}

impl Eye {
    pub const OPEN: Self = Self { ahead: 0.0, up: 0.0, lid: 0.0, mood: Mood::Calm };
    pub const SHUT: Self = Self { lid: 1.0, ..Self::OPEN };
    pub const GLAD: Self = Self { mood: Mood::Glad, ..Self::OPEN };
    pub const CROSS: Self = Self { mood: Mood::Cross, ..Self::OPEN };
    pub const UP: Self = Self { up: 1.0, ..Self::OPEN };
    pub const DOWN: Self = Self { up: -2.0, ..Self::OPEN };
}

/// The corners of the fin on its back that a bite moves, from this one on.
const BITTEN: usize = 5;
const BITE: [(i16, i16); 2] = [(508, 229), (547, 210)];
/// How far behind the beak its scars begin, high on the back. Each is a line of as many dots as this.
const SCARS: [f32; 2] = [0.313, 0.396];
const SCAR: u8 = 5;

/// Into how many pieces the line of the body is cut, and the one that stays where it is whatever the pose.
const PIECES: usize = 40;
const MIDDLE: usize = PIECES * 2 / 5;
/// The first and the last one with a light belly.
const BELLY_FROM: usize = (LIGHT.0 as usize * PIECES).div_ceil(1000);
const BELLY_TO: usize = LIGHT.1 as usize * PIECES / 1000;

/// A curve at each of the pieces, worked out by the compiler, in parts of the size that are this small.
type Cut = [i8; PIECES + 1];
const FINE: f32 = 512.0;

const fn cut(curve: &Curve) -> Cut {
    let mut cut = [0; PIECES + 1];
    let mut piece = 0;
    while piece <= PIECES {
        let up = along(curve, piece as f32 / PIECES as f32) * FINE;
        cut[piece] = if up < 0.0 { up - 0.5 } else { up + 0.5 } as i8;
        piece += 1;
    }
    cut
}

static BACK_CUT: Cut = cut(&BACK);
static BELLY_CUT: Cut = cut(&BELLY);
static SIDE_CUT: Cut = cut(&SIDE);

/// How far such a curve is from the line at this piece, in parts of the size.
fn far(cut: &Cut, piece: usize) -> f32 {
    f32::from(cut[piece]) / FINE
}

/// From -1 to 1, once around for each whole turn. It is wrong by a thousandth at most.
pub fn sine(turns: f32) -> f32 {
    let part = turns - (turns as i32) as f32;
    let part = if part > 0.5 {
        part - 1.0
    } else if part < -0.5 {
        part + 1.0
    } else {
        part
    };
    let near = 8.0 * part * (1.0 - 2.0 * part.abs());
    near + 0.225 * (near * near.abs() - near)
}

/// The way that a part of the body has, as its cosine and its sine.
type Way = (f32, f32);

fn way(degrees: f32) -> Way {
    let turns = degrees / 360.0;
    (sine(turns + 0.25), sine(turns))
}

/// The line of the body in a pose, from the beak to the tail.
struct Spine {
    points: [(f32, f32); PIECES + 1],
    ways: [Way; PIECES + 1],
    size: f32,
    middle: f32,
    width: f32,
}

impl Spine {
    /// Only the room for it, and [`bend`](Self::bend) fills it there. All of it is 0, or it would be copied from the flash.
    const ROOM: Self = Self { points: [(0.0, 0.0); _], ways: [(0.0, 0.0); _], size: 0.0, middle: 0.0, width: 0.0 };

    /// As the body is now. It is filled where it stays, because this is drawn at the end of a deep way.
    fn bend(&mut self, dolphin: &Dolphin) {
        let Self { points, ways, .. } = self;
        for (piece, to) in ways.iter_mut().enumerate() {
            *to = way(dolphin.degrees(piece));
        }
        points[MIDDLE] = dolphin.at;
        let step = dolphin.size / PIECES as f32;
        for piece in (0..MIDDLE).rev() {
            let ((x, y), (cos, sin)) = (points[piece + 1], ways[piece]);
            points[piece] = (x + step * cos, y - step * sin);
        }
        for piece in MIDDLE + 1..=PIECES {
            let ((x, y), (cos, sin)) = (points[piece - 1], ways[piece]);
            points[piece] = (x - step * cos, y + step * sin);
        }
        // Seen from ahead it is round, and not as thin as a line.
        let width = dolphin.width.abs().max(0.3);
        self.width = if dolphin.width < 0.0 { -width } else { width };
        (self.size, self.middle) = (dolphin.size, dolphin.at.0);
    }

    /// Anywhere on the body, by how far from the beak and how far to the back, in parts of its size. It may be behind the
    /// tail.
    fn place(&self, at: f32, up: f32) -> (f32, f32) {
        self.moved((at, up), None)
    }

    /// The same for a part that turns by itself, at its root.
    fn moved(&self, (at, up): (f32, f32), turns: Option<((f32, f32), Way)>) -> (f32, f32) {
        let piece = ((at * PIECES as f32 + 0.5) as usize).min(PIECES);
        let ((x, y), (cos, sin)) = (self.points[piece], self.ways[piece]);
        let (behind, up) = ((at - piece as f32 / PIECES as f32) * self.size, up * self.size);
        let (mut x, mut y) = (x - behind * cos - up * sin, y + behind * sin - up * cos);
        if let Some(((behind, up), (cos, sin))) = turns {
            let (behind, up) = (behind * self.size, up * self.size);
            (x, y) = (x - behind * cos - up * sin, y + behind * sin - up * cos);
        }
        // As it is seen while it turns around.
        (self.middle + (x - self.middle) * self.width, y)
    }
}

/// The corners of a shape, as [`shape::fill`] takes them.
struct Corners {
    corners: [shape::Corner; 2 * (PIECES + 1)],
    count: usize,
}

impl Corners {
    const NONE: Self = Self { corners: [(0, 0); _], count: 0 };

    fn add(&mut self, place: (f32, f32)) {
        if let Some(corner) = self.corners.get_mut(self.count) {
            *corner = shape::corner(place);
            self.count += 1;
        }
    }

    fn clear_around(&mut self, canvas: &mut Canvas<'_>) {
        shape::clear_around(canvas, &self.corners[..self.count]);
        self.count = 0;
    }

    /// Fills it, and begins the next one.
    fn fill(&mut self, canvas: &mut Canvas<'_>, ink: Ink) {
        shape::fill(canvas, &self.corners[..self.count], ink);
        self.count = 0;
    }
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
            width: 1.0,
            eye: Eye::OPEN,
            is_old: false,
        }
    }

    /// Which way the beak is from this piece of it.
    fn degrees(&self, piece: usize) -> f32 {
        let at = piece as f32 / PIECES as f32;
        let head = ((0.34 - at) / 0.22).clamp(0.0, 1.0);
        let tail = ((at - 0.56) / 0.44).clamp(0.0, 1.0);
        self.heading + self.bend * (at - MIDDLE as f32 / PIECES as f32) + self.nod * head - self.tail * tail
    }

    /// Where a part of it is on the canvas, by how far from the beak and how far to the back, in parts of its size.
    pub fn place(&self, at: f32, up: f32) -> (f32, f32) {
        let mut spine = Spine::ROOM;
        spine.bend(self);
        spine.place(at, up)
    }

    /// The body, the fin on its back and the one at its tail.
    fn outline(&self, spine: &Spine, corners: &mut Corners, mut give: impl FnMut(&mut Corners)) {
        let at = |piece: usize| piece as f32 / PIECES as f32;
        (0..=PIECES).for_each(|piece| corners.add(spine.place(at(piece), far(&BACK_CUT, piece))));
        (0..=PIECES).rev().for_each(|piece| corners.add(spine.place(at(piece), -far(&BELLY_CUT, piece))));
        give(corners);
        for (index, (at, up)) in BACK_FIN.into_iter().enumerate() {
            let bite = if self.is_old { BITE.get(index.wrapping_sub(BITTEN)) } else { None };
            let (at, up) = bite.copied().unwrap_or((at, up));
            corners.add(spine.place(part(at), part(up)));
        }
        give(corners);
        TAIL_FIN.iter().for_each(|(at, up)| corners.add(spine.place(part(*at), part(*up))));
        give(corners);
    }

    /// The same over something else, with a light line around it.
    pub fn draw_over(&self, canvas: &mut Canvas<'_>) {
        let (mut spine, mut corners) = (Spine::ROOM, Corners::NONE);
        spine.bend(self);
        self.outline(&spine, &mut corners, |corners| corners.clear_around(canvas));
        self.fill(canvas, &spine, &mut corners);
    }

    /// Dark, with a light belly and a light eye. Whoever draws the water after it covers what is under that.
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let (mut spine, mut corners) = (Spine::ROOM, Corners::NONE);
        spine.bend(self);
        self.fill(canvas, &spine, &mut corners);
    }

    fn fill(&self, canvas: &mut Canvas<'_>, spine: &Spine, corners: &mut Corners) {
        let at = |piece: usize| piece as f32 / PIECES as f32;
        self.outline(spine, corners, |corners| corners.fill(canvas, Ink::Dark));

        // The edge around the belly stays, and is about as thin as a dot.
        let edge = 1.05 / self.size;
        for piece in BELLY_FROM..=BELLY_TO {
            corners.add(spine.place(at(piece), far(&SIDE_CUT, piece)));
        }
        for piece in (BELLY_FROM..=BELLY_TO).rev() {
            let low = (edge - far(&BELLY_CUT, piece)).min(far(&SIDE_CUT, piece));
            corners.add(spine.place(at(piece), low));
        }
        corners.fill(canvas, Ink::Clear);

        // It does not bend with the body.
        let root = (part(CHEST.0), part(CHEST.1));
        let turn = way(self.degrees(CHEST.0 as usize * PIECES / 1000) + self.fin);
        for (behind, up) in CHEST_FIN {
            corners.add(spine.moved(root, Some(((part(behind), part(up)), turn))));
        }
        corners.fill(canvas, Ink::Dark);
        if self.is_old {
            for (from, step) in SCARS.into_iter().flat_map(|from| (0..SCAR).map(move |step| (from, f32::from(step)))) {
                let (x, y) = spine.place(from + 0.009 * step, 0.117 - 0.02 * step);
                canvas.dot(water::nearest(x), water::nearest(y), Ink::Clear);
            }
        }
        self.eye.draw(canvas, spine.place(part(EYE.0), part(EYE.1)), self.size, self.width);
    }

    /// The pose that is this part of the way to another one, from 0 to 1.
    pub fn toward(&self, to: &Self, part: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * part;
        Self {
            at: (mix(self.at.0, to.at.0), mix(self.at.1, to.at.1)),
            size: mix(self.size, to.size),
            heading: mix(self.heading, to.heading),
            bend: mix(self.bend, to.bend),
            tail: mix(self.tail, to.tail),
            nod: mix(self.nod, to.nod),
            fin: mix(self.fin, to.fin),
            width: mix(self.width, to.width),
            eye: Eye {
                ahead: mix(self.eye.ahead, to.eye.ahead),
                up: mix(self.eye.up, to.eye.up),
                lid: mix(self.eye.lid, to.eye.lid),
                mood: to.eye.mood,
            },
            is_old: self.is_old,
        }
    }
}

impl Eye {
    /// It always falls on whole dots, or it would tremble as the head moves.
    fn draw(&self, canvas: &mut Canvas<'_>, (x, y): (f32, f32), size: f32, width: f32) {
        // Seen from ahead there is no eye.
        if width.abs() < 0.35 {
            return;
        }
        let across = if size > 46.0 {
            5
        } else if size > 34.0 {
            4
        } else {
            2
        };
        let corner = |middle: f32| shape::round(middle - across as f32 / 2.0);
        let (left, top, last) = (corner(x), corner(y), across - 1);
        let is_edge = |at: i32| across > 2 && (at == 0 || at == last);
        let is_glad = self.mood == Mood::Glad;
        if is_glad || self.lid > 0.8 {
            // A bow, which is open below when it is glad.
            for column in 0..across {
                let rows = if is_edge(column) { 1..(across - 1).min(3) } else { 0..1 };
                for from_bow in rows {
                    let row = if is_glad { from_bow } else { across / 2 + 1 - from_bow };
                    canvas.dot(left + column, top + row, Ink::Clear);
                }
            }
            return;
        }
        let covered = shape::round(self.lid * across as f32);
        // It rests a little ahead and up.
        let pupil = |look: f32, rest: i32| (rest + shape::round(look)).clamp(0, across - 2);
        let (ahead, up) = (pupil(self.ahead, across / 2), pupil(-self.up, 1).max(covered));
        let ahead = if width > 0.0 { ahead } else { last - 1 - ahead };
        for row in covered..across {
            for column in 0..across {
                let is_pupil =
                    across > 2 && (ahead..ahead + across / 2).contains(&column) && (up..up + 2).contains(&row);
                // The brow of a cross one goes down to its beak.
                let behind = if width > 0.0 { column } else { last - column };
                let is_brow = self.mood == Mood::Cross && behind > 2 * row;
                let is_corner = is_edge(row) && is_edge(column) && !(self.mood == Mood::Cross && row == 0);
                if !(is_corner || is_pupil || is_brow) {
                    canvas.dot(left + column, top + row, Ink::Clear);
                }
            }
        }
    }
}
