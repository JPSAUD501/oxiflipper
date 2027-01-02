// SPDX-License-Identifier: GPL-3.0-only

//! What happens to files.

use crate::{
    Drawing, Icon,
    curve::{WHOLE, bow, fall, mix, part, settle, sway},
    drawing,
    frame::Ink,
    message::Scale,
};

use super::{
    Time,
    stage::{Piece, Stage},
};

const PAGE: Drawing<'static> = drawing!(
    "#######..."
    "#.....##.."
    "#.....###."
    "#.....####"
    "#........#"
    "#.#####..#"
    "#........#"
    "#.######.#"
    "#........#"
    "#.####...#"
    "#........#"
    "##########"
);

/// With its middle there, over what is behind it.
fn page(stage: &mut Stage<'_>, x: i32, y: i32) {
    let (x, y) = (x - PAGE.width() / 2, y - PAGE.height() / 2);
    stage.fill(x, y + 1, PAGE.width() - 1, PAGE.height() - 1, Ink::Clear);
    stage.draw(&PAGE, x, y);
}

/// How long one page takes, and how long there is nothing on its way after it.
const GOES: u32 = 560;
const EACH: u32 = 800;

/// One page after the other goes over to the new place, and the old one keeps its own.
pub(super) fn copies(stage: &mut Stage<'_>, time: Time) {
    let x = stage.reach - 6;
    let y = 4;
    page(stage, -x + 1, y);
    if time.rests() {
        return page(stage, x, y);
    }
    page(stage, x, y);
    if time.age < GOES {
        // The first one is not there yet.
        stage.thin(x - 5, y - 6, 10, 12);
    }
    let at = sway(part(time.age % EACH, 0, GOES));
    if at < WHOLE {
        page(stage, mix(-x + 1, x, at), y - mix(0, 8, bow(at)));
    }
}

/// How long a page falls.
const FALLS: u32 = 300;

/// A page falls into the folder, and that gives way for a moment.
pub(super) fn saves(stage: &mut Stage<'_>, time: Time) {
    let at = time.beckons().unwrap_or(super::GESTURE);
    let given = mix(0, 2, bow(part(at, FALLS, 160)));
    folder(stage, 1 + given, at, 0);
}

/// A folder with this in front of its page.
fn folder(stage: &mut Stage<'_>, y: i32, at: u32, x: i32) {
    if at < FALLS {
        page(stage, x, mix(-13, 3, fall(part(at, 0, FALLS))));
    }
    // Its front hides what is in it, the tab as well.
    stage.fill(x - 8, y - 6, 8, 4, Ink::Clear);
    stage.fill(x - 8, y - 4, 16, 10, Ink::Clear);
    stage.own_icon(Icon::Folder, Scale::Large, x, y);
}

/// The lid goes up, a page falls in, and the lid falls shut.
pub(super) fn deletes(stage: &mut Stage<'_>, time: Time) {
    /// The rows of the icon that are its lid, at twice their size.
    const LID: i32 = 5;
    const SHUTS: u32 = 130;
    const Y: i32 = 3;
    let at = time.beckons().unwrap_or(super::GESTURE);
    let open = settle(part(at, 0, 90)) - fall(part(at, FALLS, SHUTS));
    let top = Y - Icon::SIZE + LID;
    // The lid makes way to the side before the page is there.
    let up = mix(0, 4, open);
    stage.over(top - up).own_icon(Icon::Trash, Scale::Large, mix(0, 13, open), Y - up);
    if at < FALLS {
        page(stage, 0, mix(-13, 8, fall(part(at, 60, FALLS - 60))));
        stage.fill(-6, top + 1, 12, 14, Ink::Clear);
    }
    stage.under(top).own_icon(Icon::Trash, Scale::Large, 0, Y);
}

/// Things fly out of an open box, one after the other, each to its own side.
pub(super) fn unpacks(stage: &mut Stage<'_>, time: Time) {
    const FLIES: u32 = 700;
    const APART: u32 = 260;
    const TOP: i32 = 2;
    /// Its flaps are open.
    const BOX: [Piece; 4] = [
        Piece::frame(-9, 0, 18, 9),
        Piece::line((-9, 0), (-12, 3), 2),
        Piece::line((8, 0), (11, 3), 2),
        Piece::dark(-2, 0, 4, 4),
    ];
    let wide = stage.reach - 3;
    for (number, to) in [(0, -wide), (1, wide), (2, -wide / 2), (3, wide / 2)] {
        // At rest all of them are in the air.
        let at = if time.rests() {
            mix(400, 700, WHOLE * number as i32 / 3)
        } else {
            part((time.age + 4 * APART - APART * number) % (4 * APART), 0, FLIES)
        };
        if (1..WHOLE).contains(&at) {
            let (x, y) = (mix(0, to, at), TOP + mix(4, 12, at) - mix(0, 22, bow(at)));
            stage.over(TOP + 9).dark(x - 2, y - 2, 4, 5);
        }
    }
    stage.build(0, TOP, &BOX);
}
