// SPDX-License-Identifier: GPL-3.0-only

//! What a person sees first of all: the dark display, a line of water, a leap that leaves the name behind it, and, the
//! first time, the dolphin that says hello. All of it is one scene that goes by one time, so no part of it begins with a
//! jump. Between the steps of the first start the dolphin leaps over the display, and the next step is behind it.

use crate::{
    act::{eased, sways, time_of},
    brand::WORDMARK,
    canvas::{Area, Canvas, Motion},
    dolphin::{
        Dolphin, Mood,
        leap::Leap,
        water::{Sea, Splash, nearest},
    },
    frame::Ink,
    letters::{Align, LINE, Weight},
    motion::FRAME,
};

/// How long the start takes, in milliseconds. The name rests on the water for the last part of it.
pub const START: u32 = 1_520;
/// How long the dolphin says hello after it, and when it goes under again.
pub const HELLO: u32 = 2_900;
const SINKS: u32 = HELLO - 450;
/// How long the dolphin takes to leap over the display from one step to the next.
pub const CROSSING: u32 = 620;

/// Each letter of the name, by its first column and the one after its last.
const LETTERS: [(i32, i32); 10] =
    [(0, 8), (10, 17), (19, 21), (23, 28), (30, 32), (34, 36), (38, 45), (47, 54), (56, 63), (65, 70)];
/// Upright it takes two lines: "Oxi" and "flipper".
const FIRST_LINE: usize = 3;

/// How fast the letters fall, in dots in a second, each second.
const FALLS: f32 = 900.0;

/// Where the sea is, and where the dolphin leaps over it.
struct Place {
    row: i32,
    leap: Leap,
}

impl Place {
    fn of(canvas: &Canvas<'_>) -> Self {
        let (width, height) = (canvas.width(), canvas.height());
        let portrait = canvas.is_portrait();
        let row = height - if portrait { 26 } else { 10 };
        let (from, to, height, size) =
            if portrait { (-14, width + 14, 58.0, 40.0) } else { (4, width - 4, 36.0, 46.0) };
        let (from, to) = (from as f32, to as f32);
        Self { row, leap: Leap { from, to, row, height, size, at: 140, takes: 880, hits: [2, 3] } }
    }
}

/// The device starts: the dolphin leaps over the sea, and leaves the name behind it.
pub(crate) fn draw_start(canvas: &mut Canvas<'_>, age: u32) {
    let age = time_of(canvas, age, START);
    draw(canvas, age);
}

/// The first time that it does, for [`HELLO`]: it begins with the last picture of the start.
pub fn say_hello(canvas: &mut Canvas<'_>, age: u32, words: [&str; 2]) {
    // At rest it is there, and says it.
    let age = if canvas.frame.moment.motion == Motion::Less { SINKS } else { time_of(canvas, age, HELLO) };
    canvas.come_in();
    let time = START + age;
    let place = Place::of(canvas);
    let portrait = canvas.is_portrait();
    let rises = (eased(age, 0, 520), eased(age, SINKS + 120, HELLO));
    let up = if portrait { place.row - 46 } else { place.row - 20 } as f32;
    draw_name(canvas, &place, time, -nearest(up * rises.0 + 40.0 * rises.1));

    const SIZE: f32 = 78.0;
    let x = if portrait { 18.0 } else { 38.0 };
    let row = place.row as f32;
    let hidden = Dolphin { heading: 62.0, bend: -10.0, nod: -20.0, ..Dolphin::new(x - 6.0, row + 44.0, SIZE) };
    let there = Dolphin { at: (x, row + 1.0), heading: 82.0, bend: -14.0, nod: -56.0, ..hidden };
    let mut dolphin = if age < SINKS {
        // It comes up a bit too far, and sinks back.
        let over = Dolphin { at: (x, row - 5.0), nod: -42.0, ..there };
        match age {
            ..640 => hidden.toward(&over, eased(age, 180, 640)),
            _ => over.toward(&there, eased(age, 640, 900)),
        }
    } else {
        let dives = Dolphin { at: (x + 8.0, row + 44.0), heading: 100.0, bend: -30.0, nod: -60.0, ..there };
        there.toward(&dives, eased(age, SINKS, HELLO - 60))
    };
    if (850..SINKS).contains(&age) {
        dolphin.eye.mood = Mood::Glad;
    }
    if (1_000..1_960).contains(&age) {
        // It nods twice as it speaks.
        dolphin.nod += 7.0 * sways(age - 1_000, 480);
    }
    let splashes = [(x + 4.0, START + 330, 2), (x + 8.0, START + SINKS + 190, 2)].map(|(x, at, strength)| Splash {
        at,
        x: nearest(x) as i16,
        over: 0,
        strength,
    });
    let sea = Sea::new(place.row, time, &splashes);
    dolphin.at.1 += sea.sinks(x);
    dolphin.draw_over(canvas);
    sea.draw_around(canvas, Some(&dolphin), 0..canvas.width());

    if (980..SINKS + 60).contains(&age) {
        let wide = words.map(|words| Weight::Bold.width(words)).into_iter().max().unwrap_or(0) + 9;
        let tall = 2 * LINE + 5;
        let balloon = if portrait {
            Area::new(canvas.width() - wide - 2, place.row - 58, wide, tall)
        } else {
            Area::new(68, place.row - 31, wide, tall)
        };
        // It opens from its lower corner.
        let open = eased(age, 980, 1_100);
        let height = nearest(balloon.height as f32 * open);
        let seen = Area {
            y: balloon.bottom() - height,
            width: nearest(balloon.width as f32 * (1.0 + open) / 2.0),
            height,
            ..balloon
        };
        let tip = if portrait { (seen.x + 8, seen.bottom() + 4) } else { (seen.x - 4, seen.y + seen.height / 3) };
        draw_balloon(canvas, seen, tip);
        if open >= 1.0 {
            for (words, line) in words.into_iter().zip(0..) {
                canvas.write(words, balloon.x + 5, balloon.y + 3 + line * LINE, Align::Left, Weight::Bold);
            }
        }
    }
}

fn draw(canvas: &mut Canvas<'_>, time: u32) {
    let place = Place::of(canvas);
    draw_name(canvas, &place, time, 0);
    let dolphin = place.leap.dolphin(time);
    if let Some(dolphin) = &dolphin {
        dolphin.draw_over(canvas);
    }
    // The first thing on the dark display is a drop of light: a line that goes out from the middle.
    let middle = canvas.width() / 2;
    let spread = nearest(middle as f32 * eased(time, 0, 300)) + 1;
    let splashes = place.leap.splashes();
    Sea::new(place.row, time, &splashes).draw_around(canvas, dolphin.as_ref(), middle - spread..middle + spread);
}

/// Each letter falls out of the dolphin as it goes by, and floats. `up` is how far down all of it is from there.
fn draw_name(canvas: &mut Canvas<'_>, place: &Place, time: u32, down: i32) {
    let portrait = canvas.is_portrait();
    let splashes = place.leap.splashes();
    let sea = Sea::new(place.row, time, &splashes);
    for (at, (first, end)) in LETTERS.into_iter().enumerate() {
        let (left, top) = match (portrait, at) {
            (false, _) => ((canvas.width() - WORDMARK.width()) / 2, place.row - 17),
            (true, ..FIRST_LINE) => (20, place.row - 42),
            (true, _) => (8 - LETTERS[FIRST_LINE].0, place.row - 24),
        };
        let middle = (left + (first + end) / 2) as f32;
        // The lower line falls first, so that none goes through another.
        let behind = if portrait && at >= FIRST_LINE { 0.0 } else { place.leap.size / 5.0 };
        let (over, when) = place.leap.over(middle + behind);
        let Some(since) = time.checked_sub(when) else { continue };
        let since = since.min(1_000) as f32 / 1000.0;
        let fallen = nearest(over + FALLS / 2.0 * since * since) - WORDMARK.height() / 2;
        // It floats, and goes by what the water does until all of it rests.
        let floats = 1.0 - eased(time, START - 200, START + 200);
        let row = fallen.min(top + nearest(sea.sinks(middle) * floats));
        draw_letter(canvas, (first, end), left, row + down);
    }
}

fn draw_letter(canvas: &mut Canvas<'_>, (first, end): (i32, i32), left: i32, top: i32) {
    for row in 0..WORDMARK.height() {
        for column in (first..end).filter(|column| WORDMARK.is_dark(*column, row)) {
            canvas.dot(left + column, top + row, Ink::Dark);
        }
    }
}

/// How long the picture takes to close when the device goes off, in milliseconds.
pub const CLOSING: u32 = 960;

/// Closes the picture that is there: to a line, which is the surface of the sea. The tail goes under it with a wave of its
/// fin, and the line to a dot and to nothing.
pub(crate) fn close(canvas: &mut Canvas<'_>, age: u32) {
    let (width, height) = (canvas.width(), canvas.height());
    if age >= CLOSING || canvas.frame.moment.motion == Motion::Less {
        return canvas.fill(canvas.area(), Ink::Clear);
    }
    canvas.moves(FRAME);
    let row = height / 2 + 8;
    let shut = eased(age, 0, 240);
    let part = |rows: i32| nearest(rows as f32 * shut);
    let (over, under) = (part(row), part(height - row));
    canvas.fill(Area::new(0, 0, width, over), Ink::Clear);
    canvas.fill(Area::new(0, height - under, width, under), Ink::Clear);
    if shut < 1.0 {
        canvas.fill(Area::new(0, over - 1, width, 1), Ink::Dark);
        return canvas.fill(Area::new(0, height - under, width, 1), Ink::Dark);
    }
    // Head down, so that only the last of it is over the water.
    let middle = width / 2;
    let under = 1.0 - eased(age, 230, 360) + eased(age, 600, 780);
    let dolphin = Dolphin {
        heading: -84.0,
        bend: 12.0,
        tail: 34.0 * sways(age - 240, 260),
        ..Dolphin::new(middle as f32, row as f32 + 20.0 + 28.0 * under, 52.0)
    };
    dolphin.draw(canvas);
    // The sea is no deeper than the line that is left of the picture.
    canvas.fill(Area::new(0, row + 5, width, height - row - 5), Ink::Clear);
    let spread = nearest(middle as f32 * (1.0 - eased(age, 720, CLOSING - 60))) + 1;
    let splashes = [Splash { at: 700, x: middle as i16, over: 0, strength: 1 }];
    let mut shallow = canvas.part(Area { height: row + 5, ..canvas.area() });
    Sea::new(row, age, &splashes).draw_around(&mut shallow, Some(&dolphin), middle - spread..middle + spread);
}

/// With its tip at this place, which is under it, or to its left.
fn draw_balloon(canvas: &mut Canvas<'_>, area: Area, tip: (i32, i32)) {
    canvas.fill(area.inset(-1, -1), Ink::Clear);
    canvas.fill(Area { x: area.x + 1, width: area.width - 2, height: 1, ..area }, Ink::Dark);
    canvas.fill(Area { x: area.x + 1, width: area.width - 2, y: area.bottom() - 1, height: 1 }, Ink::Dark);
    canvas.fill(Area { y: area.y + 1, height: area.height - 2, width: 1, ..area }, Ink::Dark);
    canvas.fill(Area { x: area.right() - 1, y: area.y + 1, height: area.height - 2, width: 1 }, Ink::Dark);
    // Five dots wide where it leaves the balloon, and one at its tip.
    let is_under = tip.1 >= area.bottom();
    let far = if is_under { tip.1 - area.bottom() + 1 } else { area.x - tip.0 };
    for step in 0..=far {
        let half = 2 * (far - step) / far.max(1);
        let place = if is_under {
            Area::new(tip.0 - half, area.bottom() - 1 + step, 2 * half + 1, 1)
        } else {
            Area::new(area.x - step, tip.1 - half, 1, 2 * half + 1)
        };
        canvas.fill(place, Ink::Clear);
        canvas.dot(place.x, place.y, Ink::Dark);
        canvas.dot(place.right() - 1, place.bottom() - 1, Ink::Dark);
    }
}

/// The picture that is drawn already is the next step, or with `is_back` the one before it. The dolphin leaps over the
/// display for [`CROSSING`], and what is ahead of it is still water. What the keys do is there from the start.
pub fn cross(canvas: &mut Canvas<'_>, age: u32, is_back: bool) {
    if age >= CROSSING || canvas.frame.moment.motion == Motion::Less {
        return;
    }
    canvas.moves(FRAME);
    canvas.come_in();
    let (width, height) = (canvas.width(), canvas.height());
    let portrait = canvas.is_portrait();
    let row = height - if portrait { 26 } else { 10 };
    let size = if portrait { 40.0 } else { 46.0 };
    let (from, to) = (size / 4.0, width as f32 + size * 0.75);
    let (from, to) = if is_back { (width as f32 - from, width as f32 - to) } else { (from, to) };
    let height_of_leap = if portrait { 56.0 } else { 30.0 };
    let leap = Leap { from, to, row, height: height_of_leap, size, at: 0, takes: CROSSING, hits: [2, 2] };
    // It is half out of the water already in the first picture.
    let time = CROSSING / 6 + age * 5 / 6;
    let dolphin = leap.dolphin(time);
    let edge = dolphin.map_or(if is_back { 0 } else { width }, |dolphin| nearest(dolphin.at.0)).clamp(0, width);
    let ahead = if is_back { Area::new(0, 0, edge, height) } else { Area::new(edge, 0, width - edge, height) };
    canvas.fill(ahead, Ink::Clear);
    if let Some(dolphin) = &dolphin {
        dolphin.draw_over(canvas);
    }
    let [_, lands] = leap.splashes();
    Sea::new(row, time, &[lands]).draw_around(canvas, dolphin.as_ref(), ahead.x..ahead.right());
}
