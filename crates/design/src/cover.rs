// SPDX-License-Identifier: GPL-3.0-only

//! What covers the display while the device is locked: the dolphin asleep on calm water, under the moon. Its edge comes
//! down over the picture that was there, and goes up again when the device opens. Nothing on it goes along with the edge,
//! so each dot changes once, and the time can be read before the cover is down.

use crate::{
    Drawing,
    act::sways,
    canvas::{Area, Canvas, Motion},
    dolphin::{
        Dolphin, Eye, sine,
        water::{Sea, nearest},
    },
    drawing,
    frame::{Frame, Ink},
    motion::{STEP, ripple},
};

/// Two breaths, the later one farther up. They are no words, and are the same in every language.
#[rustfmt::skip]
const BREATHS: [Drawing; 2] = [
    drawing!(
        "####"
        "..#."
        ".#.."
        "####"
    ),
    drawing!(
        "#####"
        "...#."
        "..#.."
        ".#..."
        "#####"
    ),
];

/// The moon as it is tonight. Where the clock was never set nobody knows, and it is a few days old.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moon {
    /// Since it was new, from 0 to 29.
    pub days: u8,
    /// From the south one sees it the other way round.
    pub is_south: bool,
}

impl Default for Moon {
    fn default() -> Self {
        Self { days: 5, is_south: false }
    }
}

impl Moon {
    /// In days.
    const MONTH: f32 = 29.5;
    /// How far its edge is from its middle in each row.
    const HALVES: [i32; 11] = [1, 3, 4, 4, 5, 5, 5, 4, 4, 3, 1];

    fn draw(self, canvas: &mut Canvas<'_>, x: i32, y: i32) {
        let round = f32::from(self.days) / Self::MONTH;
        // From 0 to 2: how much of it one sees, twice.
        let turned = 1.0 - sine(round + 0.25);
        // The light comes in from one side until it is full, and leaves from there.
        let is_left = (round > 0.5) != self.is_south;
        // Then only its edge can be told.
        let is_new = turned < 0.12;
        for (row, half) in (0..).zip(Self::HALVES) {
            let lit = nearest((2 * half + 1) as f32 * turned / 2.0);
            for column in 0..=2 * half {
                let is_lit = if is_left { column < lit } else { column > 2 * half - lit };
                if is_lit || is_new && (column == 0 || column == 2 * half) {
                    canvas.dot(x + 5 - half + column, y + row, Ink::Dark);
                }
            }
        }
    }
}

/// How long a breath takes, and how many it is seen to take. Then the picture is still, and the display rests as well.
const BREATH: u32 = 4_000;
const SEEN: u32 = 3 * BREATH;

/// In all of this part, but for the rows at its top that something else has. Where there is no room over the dolphin it
/// has no moon, and no breath touches the words beside it.
pub(crate) fn draw(canvas: &mut Canvas<'_>, taken: i32, moon: Moon) {
    const TALL: i32 = 22;
    let (width, height) = (canvas.width(), canvas.height());
    let sky = (height - taken - TALL) * 2 / 3;
    let row = taken + sky + TALL * 2 / 3;
    let moment = canvas.moment();
    let time = if moment.motion == Motion::Less { SEEN } else { moment.age.min(SEEN) };
    let breath = sways(time, BREATH);
    let size = (width * 4 / 5).min(48) as f32;
    // The water goes slower than by day.
    let sea = Sea::new(row, time / 3, &[]);
    let x = (width / 2 + 5) as f32;
    // Asleep it hangs in the water with its head at the surface, as a log does.
    let dolphin = Dolphin {
        heading: 7.0 + sea.slope(x),
        bend: 20.0,
        nod: 4.0,
        eye: Eye::SHUT,
        ..Dolphin::new(x, row as f32 - 1.0 + sea.sinks(x) - 1.3 * breath, size)
    };
    dolphin.draw(canvas);
    sea.draw_around(canvas, Some(&dolphin), 0..width);
    if sky <= 11 {
        return;
    }
    let crown = nearest(dolphin.place(0.2, 0.16).1);
    moon.draw(canvas, (width / 2 - 22).max(1), row - 34);
    let x = nearest(dolphin.place(0.0, 0.0).0);
    let [near, far] = &BREATHS;
    // One breath after the other, and at rest both.
    let phase = time % BREATH;
    let is_still = time == SEEN;
    if x + 1 + far.width() < width {
        if is_still || (600..3_200).contains(&phase) {
            canvas.draw(near, x - 4, crown - 6);
        }
        if is_still || (1_300..3_600).contains(&phase) {
            canvas.draw(far, x, crown - 14);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// The cover comes down.
    Down,
    /// It goes away.
    Up,
}

/// How much of the display it covers at each step, in eighths. It is slow at the top, whichever way it goes.
const COVERS: [i32; 4] = [1, 2, 4, 6];
/// How long it takes, in milliseconds.
pub const SLIDING: u32 = COVERS.len() as u32 * STEP;

/// Puts what is left of the picture `before` this one in its place: under the edge on the way down, and over it on the
/// way up. The picture itself is drawn already, whole, and what its keys do stays.
pub fn slide(canvas: &mut Canvas<'_>, before: &Frame, way: Way, age: u32) {
    let step = (age / STEP) as usize;
    let covers = match way {
        Way::Down => COVERS.get(step),
        Way::Up => COVERS.iter().rev().nth(step),
    };
    let Some(covers) = covers else { return };
    let mut under = canvas.area();
    let over = under.take_top(under.height * covers / 8);
    canvas.keep(before, if way == Way::Down { under } else { over });
    // The edge is the lower one of the cover, and has the waves of the water in it.
    for column in 0..over.width {
        let row = over.bottom() - 3 + ripple(column);
        canvas.fill(Area::new(column, over.bottom() - 4, 1, 6), Ink::Clear);
        canvas.fill(Area::new(column, row, 1, 2), Ink::Dark);
    }
}
