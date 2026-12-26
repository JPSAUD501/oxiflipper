// SPDX-License-Identifier: GPL-3.0-only

//! What a person sees first of all: the dark display, a line of water, a leap that leaves the name behind it, and, the
//! first time, the dolphin that says hello. All of it is one scene that goes by one time, so no part of it begins with a
//! jump. Between the steps of the first start the dolphin leaps over the display, and the next step is behind it.

use crate::{
    brand::WORDMARK,
    canvas::{Area, Canvas, Motion},
    frame::Ink,
    letters::{Align, LINE, Weight},
    puppet::{Eye, FINE, Pose, Puppet, WAY, sin},
    water::{Leap, Water, eased},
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
const FALLS: i32 = 900;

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
        let (from, to, high, size) = if portrait { (-14, width + 14, 58, 40) } else { (4, width - 4, 36, 46) };
        Self { row, leap: Leap { from, to, row, height: high, size, at: 140, takes: 880 } }
    }
}

/// The device starts: the dolphin leaps over the sea, and leaves the name behind it.
pub(crate) fn draw_start(canvas: &mut Canvas<'_>, age: u32) {
    let time = if canvas.moment().motion == Motion::Less { START } else { age };
    draw(canvas, time);
}

/// The first time that it does, for [`HELLO`]: it begins with the last picture of the start.
pub fn say_hello(canvas: &mut Canvas<'_>, age: u32, words: [&str; 2]) {
    // At rest it is there, and says it.
    let age = if canvas.moment().motion == Motion::Less { SINKS } else { age };
    let time = START + age;
    let place = Place::of(canvas);
    let portrait = canvas.is_portrait();
    let rises = (eased(age, 0, 520), eased(age, SINKS + 120, HELLO));
    let up = if portrait { place.row - 46 } else { place.row - 20 };
    draw_name(canvas, &place, time, -(up * rises.0 + 40 * rises.1) / WAY);

    const SIZE: i32 = 62;
    let x = if portrait { 18 } else { 38 };
    let hidden = Pose::at(x - 6, place.row as i16 + 44, 62).bent(-10).nod(-20);
    let there = Pose::at(x, place.row as i16 - 7, 76).bent(-22).nod(-52);
    let dives = Pose::at(x + 8, place.row as i16 + 44, 100).bent(-30).nod(-60);
    let puppet = if age < SINKS {
        // It comes up a bit too far, and sinks back.
        let over = Pose { y: there.y - 5, nod: there.nod + 14, ..there };
        match age {
            ..640 => Puppet::between(hidden, over, eased(age, 180, 640), SIZE),
            _ => Puppet::between(over, there, eased(age, 640, 900), SIZE),
        }
    } else {
        Puppet::between(there, dives, eased(age, SINKS, HELLO - 60), SIZE)
    };
    let eye = match age {
        850..SINKS => Eye::Glad,
        _ => Eye::Open,
    };
    // It nods twice as it speaks.
    let speaks = (1_000..1_960).contains(&age);
    let nod = puppet.nod + if speaks { 7 * FINE * sin((age as i32 - 1_000) * 360 / 480 * FINE) / 1024 } else { 0 };
    Puppet { eye, nod, ..puppet }.draw(canvas);
    let splashes = [Some((i32::from(x) + 4, START + 330)), Some((i32::from(x) + 8, START + SINKS + 190))];
    Water { splashes, ..Water::calm(place.row, time) }.draw(canvas, 0..canvas.width());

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
        let seen = Area {
            y: balloon.y + balloon.height * (WAY - open) / WAY,
            width: balloon.width * (WAY + open) / 2 / WAY,
            height: balloon.height * open / WAY,
            ..balloon
        };
        let tip = if portrait { (seen.x + 8, seen.bottom() + 4) } else { (seen.x - 4, seen.y + seen.height / 3) };
        draw_balloon(canvas, seen, tip);
        if open == WAY {
            for (words, line) in words.into_iter().zip(0..) {
                canvas.write(words, balloon.x + 5, balloon.y + 3 + line * LINE, Align::Left, Weight::Bold);
            }
        }
    }
}

fn draw(canvas: &mut Canvas<'_>, time: u32) {
    let place = Place::of(canvas);
    draw_name(canvas, &place, time, 0);
    if let Some(puppet) = place.leap.puppet(time) {
        puppet.draw(canvas);
    }
    // The first thing on the dark display is a drop of light: a line that goes out from the middle.
    let middle = canvas.width() / 2;
    let spread = middle * eased(time, 0, 300) / WAY + 1;
    Water { splashes: place.leap.splashes(), ..Water::calm(place.row, time) }
        .draw(canvas, middle - spread..middle + spread);
}

/// Each letter falls out of the dolphin as it goes by, and floats. `up` is how far down all of it is from there.
fn draw_name(canvas: &mut Canvas<'_>, place: &Place, time: u32, down: i32) {
    let portrait = canvas.is_portrait();
    let water = Water { splashes: place.leap.splashes(), ..Water::calm(place.row, time) };
    for (at, (first, end)) in LETTERS.into_iter().enumerate() {
        let (left, top) = match (portrait, at) {
            (false, _) => ((canvas.width() - WORDMARK.width()) / 2, place.row - 17),
            (true, ..FIRST_LINE) => (20, place.row - 42),
            (true, _) => (8 - LETTERS[FIRST_LINE].0, place.row - 24),
        };
        let middle = left + (first + end) / 2;
        // The lower line falls first, so that none goes through another.
        let behind = if portrait && at >= FIRST_LINE { 0 } else { place.leap.size / 5 };
        let (over, when) = place.leap.over(middle + behind);
        let Some(since) = time.checked_sub(when) else { continue };
        let fallen = over - WORDMARK.height() / 2 + (since.min(1_000) as i32).pow(2) / 1000 * FALLS / 2000;
        let row = if fallen < top {
            fallen
        } else {
            // It floats, and goes by what the water does.
            top - water.swells(middle) * eased(START + 200 - time.min(START + 200), 0, 400) / WAY
        };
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
    if age >= CLOSING || canvas.moment().motion == Motion::Less {
        return canvas.fill(canvas.area(), Ink::Clear);
    }
    let row = height / 2 + 8;
    let shut = eased(age, 0, 240);
    let (over, under) = ((row * shut + WAY - 1) / WAY, (height - row) * shut / WAY);
    canvas.fill(Area::new(0, 0, width, over), Ink::Clear);
    canvas.fill(Area::new(0, height - under, width, under), Ink::Clear);
    if shut < WAY {
        canvas.fill(Area::new(0, over - 1, width, 1), Ink::Dark);
        return canvas.fill(Area::new(0, height - under, width, 1), Ink::Dark);
    }
    // Head down, so that only the last of it is over the water.
    const SIZE: i32 = 52;
    let under = WAY - eased(age, 230, 360) + eased(age, 600, 780);
    let pose = Pose::at(width as i16 / 2, row as i16 + 20, -84).bent(12);
    let mut puppet = Puppet::new(pose, SIZE);
    puppet.y += 28 * FINE * under / WAY;
    puppet.tail = 34 * FINE * sin((age as i32 - 240) * 360 / 260 * FINE) / 1024;
    puppet.draw(canvas);
    let spread = width / 2 * (WAY - eased(age, 720, CLOSING - 60)) / WAY + 1;
    let middle = width / 2;
    let splashes = [Some((middle, 700)), None];
    canvas.fill(Area::new(0, row, width, height - row), Ink::Clear);
    let mut sea = canvas.part(Area { height: row + 2, ..canvas.area() });
    Water { splashes, ..Water::calm(row, age) }.draw(&mut sea, middle - spread..middle + spread);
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
    if age >= CROSSING || canvas.moment().motion == Motion::Less {
        return;
    }
    let (width, height) = (canvas.width(), canvas.height());
    let portrait = canvas.is_portrait();
    let row = height - if portrait { 26 } else { 10 };
    let size = if portrait { 40 } else { 46 };
    let (from, to) = (size / 4, width + size * 3 / 4);
    let (from, to) = if is_back { (width - from, width - to) } else { (from, to) };
    let leap = Leap { from, to, row, height: if portrait { 56 } else { 30 }, size, at: 0, takes: CROSSING };
    // It is half out of the water already in the first picture.
    let time = CROSSING / 6 + age * 5 / 6;
    let edge = leap.column(time);
    let ahead = if is_back { Area::new(0, 0, edge, height) } else { Area::new(edge, 0, width - edge, height) };
    canvas.fill(ahead, Ink::Clear);
    let sea = Water { splashes: [leap.splashes()[1], None], ..Water::calm(row, time) };
    if let Some(puppet) = leap.puppet(time) {
        puppet.draw(canvas);
    }
    sea.draw(canvas, ahead.x..ahead.right());
}
