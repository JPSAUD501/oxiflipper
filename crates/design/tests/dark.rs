// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Area, Canvas, Frame, HEIGHT, Ink, Moment, Toward, Turn, WIDTH};

fn drawn(turn: Turn, draw: impl Fn(&mut Canvas<'_>)) -> Frame {
    let mut frame = Frame::new();
    draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
    frame
}

/// Only what was said to stay is as it was drawn, however the device is held and whichever side is up there. An app draws
/// in a picture of its own, and what it said comes along.
#[test]
fn a_dark_display_turns_over_all_but_what_stays() {
    let place = Area::new(10, 7, 20, 13);
    let picture = |canvas: &mut Canvas<'_>| {
        canvas.fill(Area::new(3, 5, 17, 9), Ink::Dark);
        canvas.fill(Area::new(25, 18, 9, 9), Ink::Dark);
    };
    for turn in Turn::ALL {
        for toward in Toward::ALL {
            let before = drawn(turn, picture);
            let stays = drawn(turn, |canvas| {
                let area = canvas.area();
                canvas.turned(area, toward).fill(place, Ink::Dark);
            });
            let mut kept = drawn(turn, |canvas| {
                picture(canvas);
                let area = canvas.area();
                canvas.turned(area, toward).part(place).keep();
            });
            let strips: Vec<u8> = kept.strips().flatten().copied().collect();
            let strips = strips.try_into().expect("it is a whole picture");
            let mut copied = drawn(turn, |canvas| canvas.copy(&strips, kept.kept()));
            kept.turn_over();
            copied.turn_over();
            for (x, y) in (0..WIDTH).flat_map(|x| (0..HEIGHT).map(move |y| (x, y))) {
                let dark = before.is_dark(x, y) == stays.is_dark(x, y);
                assert_eq!((kept.is_dark(x, y), copied.is_dark(x, y)), (dark, dark), "{x} {y} {turn:?} {toward:?}");
            }
        }
    }
}
