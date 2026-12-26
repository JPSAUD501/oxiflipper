// SPDX-License-Identifier: GPL-3.0-only

//! What covers the display while the device is locked: the dolphin asleep on calm water, under the moon. Its edge comes
//! down over the picture that was there, and goes up again when the device opens. Nothing on it goes along with the edge,
//! so each dot changes once, and the time can be read before the cover is down.

use crate::{
    Drawing,
    canvas::{Area, Canvas},
    drawing,
    frame::{Frame, Ink},
    motion::{STEP, ripple},
};

/// Its back, its fin and its beak are out of the water, and its tail hangs.
#[rustfmt::skip]
const ASLEEP: Drawing = drawing!(
    "...................##..........................."
    "....................###........................."
    "....................#####......................."
    "....................######......................"
    "....................############................"
    "..................#################............."
    "...............######################..........."
    ".............#########################.........."
    "...........############################........."
    ".##.......##############################........"
    ".####...#################################......."
    "..#######################################......."
    "...##########################.###.#######......."
    "...###########################...#############.."
    "...######......################################."
    "...####..............######################....."
    "...####...................#####................."
    "...###....................####.................."
    "...##....................####..................."
    ".........................###...................."
    "........................##......................"
);
/// The row of the water, from its top.
const AFLOAT: i32 = 13;

#[rustfmt::skip]
const MOON: Drawing = drawing!(
    "...####...."
    "..###......"
    ".###......."
    ".###......."
    "####......."
    "####......."
    "####......#"
    ".####....##"
    ".#########."
    "..#######.."
    "....###...."
);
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

/// The marks of the water under its surface: how far down, how long, how far apart, and where the first one is.
const DEEP: [(i32, i32, i32, i32); 4] = [(5, 7, 17, 3), (8, 5, 23, 12), (11, 4, 19, 8), (14, 3, 29, 20)];

/// In all of this part, but for the rows at its top that something else has. Where there is no room over the dolphin it
/// has no moon, and where it is too wide the end of its tail is out of sight, and no breath touches the words beside it.
pub(crate) fn draw(canvas: &mut Canvas<'_>, taken: i32) {
    let (width, height) = (canvas.width(), canvas.height());
    let x = ((width - ASLEEP.width()) / 2).min(width - ASLEEP.width());
    let sky = (height - taken - ASLEEP.height()) * 2 / 3;
    let y = taken + sky;
    canvas.draw(&ASLEEP, x, y);
    let has_room =
        |column: i32, row: i32| !(-1..=1).any(|dy| (-1..=1).any(|dx| ASLEEP.is_dark(column - x + dx, row - y + dy)));
    let surface = y + AFLOAT;
    for column in 0..width {
        let row = surface + ripple(column);
        if has_room(column, row) {
            canvas.dot(column, row, Ink::Dark);
        }
        for (under, long, apart, first) in DEEP {
            let row = surface + under;
            if (column + first) % apart < long && row < height - 1 && has_room(column, row) {
                canvas.dot(column, row, Ink::Dark);
            }
        }
    }
    let [near, far] = &BREATHS;
    if sky > MOON.height() {
        canvas.draw(&MOON, (x + 2).max(1), y - MOON.height() - 1);
        let end = x + 43 + far.width();
        if end + 3 <= width {
            canvas.draw(near, x + 40, y);
            canvas.draw(far, x + 43, y - 8);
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
