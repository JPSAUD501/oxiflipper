// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin of the person, from the side, with its head out of the water. It grows up in three pictures, and its face
//! says how it feels. All of it is ours: a dark dolphin in the dots of the [mark](crate::brand), and no other one.

use crate::{
    Canvas, Drawing,
    canvas::Area,
    drawing,
    frame::Ink,
    motion::{STEP, ripple},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grown {
    Calf,
    Adult,
    Old,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Happy,
    Calm,
    Angry,
}

/// It rests on the water, which goes on while OK is held: then the dolphin goes down and up with the waves, and blinks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Portrait {
    pub grown: Grown,
    pub face: Face,
}

/// Up to level 10: small, and low in the water.
#[rustfmt::skip]
const CALF: Drawing = drawing!(
    "............................"
    "............................"
    "............................"
    "............................"
    "............................"
    "............................"
    "............................"
    "............#######........."
    "..........###########......."
    ".........#############......"
    "..##....##############......"
    "..####.################....."
    "...####################....."
    "...######################..."
    "....#######################."
    "....#######################."
    "...##############..........."
    "...#############..#########."
    "..#############..........##."
    "..############.......#####.."
    ".############.......##......"
    ".###########...##..##......."
    "############..####.#........"
    "###########..#####.#........"
    "###########..####..#........"
    "##########..####..#........."
    "##########..##....#........."
    "##########........#........."
);
/// Up to level 20.
#[rustfmt::skip]
const ADULT: Drawing = drawing!(
    "............................"
    "............................"
    "...............######......."
    "............###########....."
    ".##........#############...."
    ".####.....##############...."
    "..#####..################..."
    "..########################.."
    "...#######################.."
    "...#########################"
    "...#########################"
    "...###############.........."
    "...##############..#########"
    "..##############..........##"
    "..#############.......#####."
    ".#############.......##....."
    ".############....##.##......"
    ".###########....###.#......."
    "###########....####.#......."
    "###########...#####.#......."
    "##########...#####..#......."
    "##########..#####...#......."
    "##########..####...#........"
    "#########..####....#........"
    "#########..###.....#........"
    "#########..........#........"
    "#########..........#........"
    "#########..........#........"
);
/// To the last level. Its fin has a bite out of it, and its side the marks of old teeth.
#[rustfmt::skip]
const OLD: Drawing = drawing!(
    ".............#######........"
    "...........###########......"
    "###.......#############....."
    ".####....##############....."
    "..###...################...."
    "...###.#################...."
    "..########################.."
    "..########################.."
    "...#########################"
    "...#########################"
    "...####.#########..........."
    "..####.#########..##########"
    "..###.###.#####..........###"
    "..######.#####........#####."
    ".######.#####........##....."
    ".###########....##..##......"
    ".##########....####.#......."
    "###########...#####.#......."
    "##########...######.#......."
    "##########...######..#......"
    "##########..######...#......"
    "#########...######...#......"
    "#########..######....#......"
    "#########..#####.....#......"
    "#########..####......#......"
    "#########..##........#......"
    "#########............#......"
    "#########............#......"
);

/// How far it is under its place at each step, and the steps at which its eyes are shut.
const SINKS: [i32; 24] = [0, 0, 1, 1, 2, 3, 3, 3, 2, 1, 1, 0, 0, 0, 1, 1, 2, 3, 3, 3, 2, 1, 1, 0];
const BLINKS: core::ops::Range<usize> = 12..14;

/// The dots of an eye that are light, from its corner.
const SHUT: &[(i32, i32)] = &[(0, 1), (1, 1), (2, 1), (3, 1)];

impl Face {
    const fn eye(self) -> &'static [(i32, i32)] {
        match self {
            Self::Happy => &[(0, 1), (1, 0), (2, 0), (3, 1)],
            Self::Calm => &[(1, 0), (2, 0), (1, 1), (2, 1)],
            // Its upper edge goes down towards the beak.
            Self::Angry => &[(0, 0), (0, 1), (1, 1), (0, 2), (1, 2), (2, 2)],
        }
    }

    /// How the mouth goes on after the end of the beak.
    const fn mouth(self) -> &'static [(i32, i32)] {
        match self {
            Self::Happy => &[(-1, -1), (-2, -2)],
            Self::Calm => &[(-1, 0)],
            Self::Angry => &[],
        }
    }
}

impl Grown {
    /// The picture, the corner of its eye and the end of its mouth.
    const fn drawn(self) -> (&'static Drawing<'static>, (i32, i32), (i32, i32)) {
        match self {
            Self::Calf => (&CALF, (16, 11), (17, 16)),
            Self::Adult => (&ADULT, (17, 6), (18, 11)),
            Self::Old => (&OLD, (17, 4), (17, 10)),
        }
    }
}

impl Portrait {
    pub const SIZE: i32 = 28;
    /// From the surface to the lower edge.
    const DEPTH: i32 = 3;

    pub(crate) fn draw(self, canvas: &mut Canvas<'_>, x: i32, y: i32) {
        let step = canvas.moment().ok_held_for.map_or(0, |time| (time / STEP) as usize);
        if let Some(time) = canvas.moment().ok_held_for {
            canvas.moves(STEP - time % STEP);
        }
        let at = step % SINKS.len();
        let (drawing, eye, mouth) = self.grown.drawn();
        let blinks = step > 0 && BLINKS.contains(&at);
        let canvas = &mut canvas.part(Area::new(x, y, Self::SIZE, Self::SIZE));
        let down = SINKS[at];
        canvas.draw(drawing, 0, down);
        for ((x, y), dots) in [(eye, if blinks { SHUT } else { self.face.eye() }), (mouth, self.face.mouth())] {
            dots.iter().for_each(|(dx, dy)| canvas.dot(x + dx, y + dy + down, Ink::Clear));
        }
        for column in 0..Self::SIZE {
            let surface = Self::SIZE - Self::DEPTH + ripple(column + step as i32);
            canvas.fill(Area::new(column, surface, 1, Self::DEPTH), Ink::Clear);
            canvas.dot(column, surface, Ink::Dark);
        }
    }
}
