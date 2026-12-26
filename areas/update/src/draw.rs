// SPDX-License-Identifier: GPL-3.0-only

//! The pictures that only an update has: from which version to which, the feast when it is there, and each thing that is
//! new.

use core::cmp::Ordering;

use oxiflipper_design::{
    Align, Area, Canvas, Content, Drawing, Icon, Ink, LINE, Message, Motion, NUMERAL_HEIGHT, Name, Page, Picture, Text,
    View, Weight, numerals_width,
};

use crate::packages::{Version, short, version};

/// How long one step of what moves here takes, in milliseconds. Assumed to be slow enough for the display.
const STEP: u32 = 33;

/// The step of a movement that begins with the screen and has so many. With less motion it is over from the start.
fn step(canvas: &Canvas<'_>, steps: i32) -> i32 {
    let moment = canvas.moment();
    if moment.motion == Motion::Less { steps } else { ((moment.age / STEP) as i32).min(steps) }
}

/// The number of a version of ours, when there is nothing else in its name.
fn numerals(name: &str) -> Option<Text<24>> {
    let [major, minor, patch] = version(short(name))?;
    let number = Text::from_format(format_args!("{major}.{minor}.{patch}"));
    (number.as_str() == short(name)).then_some(number)
}

/// The name of a version as large as it goes, in the middle of this area, and how many rows it took.
fn write_version(canvas: &mut Canvas<'_>, name: &str, area: Area) -> i32 {
    match numerals(name).filter(|number| numerals_width(number.as_str()) <= area.width) {
        Some(number) => {
            let x = area.x + (area.width - numerals_width(number.as_str())) / 2;
            canvas.write_numerals(number.as_str(), x, area.y);
            NUMERAL_HEIGHT
        }
        None => canvas.write_lines(Name(short(name)), area, Align::Center, Weight::Bold) * LINE,
    }
}

/// What the page of a package shows: "1.3.0 → 1.4.0", and under it what there is to read.
pub fn offer(canvas: &mut Canvas<'_>, here: &str, name: &str, page: Page<'_>) {
    const ARRIVES: i32 = 10;
    let mut area = canvas.area();
    let is_other = version(short(name)) != version(here) && short(name) != name;
    let late = ARRIVES - step(canvas, ARRIVES);
    // The new one comes from the edge to its place, slower and slower. No part of it is ever outside.
    let slides = |x: i32, wide: i32| x + (area.width - wide - x) * late * late / (ARRIVES * ARRIVES);
    let number = numerals(name).filter(|_| is_other);
    let head = match (number, canvas.is_portrait()) {
        (Some(number), true) => {
            canvas.write(here, area.width / 2, 3, Align::Center, Weight::Regular);
            arrow_down(canvas, area.width / 2, 13, 7 - late.min(4));
            let wide = numerals_width(number.as_str());
            canvas.write_numerals(number.as_str(), slides((area.width - wide) / 2, wide), 23);
            40
        }
        (Some(number), false) => {
            const ARROW: i32 = 15;
            const AIR: i32 = 6;
            let (old, new) = (Weight::Regular.width(here), numerals_width(number.as_str()));
            let left = (area.width - old - new - ARROW - 2 * AIR) / 2;
            canvas.write(here, left, 6, Align::Left, Weight::Regular);
            arrow_right(canvas, left + old + AIR, 9, ARROW - late);
            canvas.write_numerals(number.as_str(), slides(left + old + ARROW + 2 * AIR, new), 2);
            19
        }
        (None, portrait) => {
            let top = if portrait { 6 } else { 2 };
            let room = Area { y: top, height: 3 * LINE, ..area.inset(2, 0) };
            top + write_version(canvas, name, room) + 3
        }
    };
    area.take_top(head);
    canvas.rule(area.y - 1);
    View::new("", Content::Page(page)).draw(&mut canvas.part(area));
}

fn arrow_right(canvas: &mut Canvas<'_>, x: i32, y: i32, length: i32) {
    canvas.fill(Area::new(x, y - 1, length - 3, 2), Ink::Dark);
    for back in 0..5 {
        canvas.fill(Area::new(x + length - 1 - back, y - 1 - back, 1, 2 + 2 * back), Ink::Dark);
    }
}

fn arrow_down(canvas: &mut Canvas<'_>, x: i32, y: i32, length: i32) {
    canvas.fill(Area::new(x - 1, y, 2, length - 3), Ink::Dark);
    for back in 0..4 {
        canvas.fill(Area::new(x - 1 - back, y + length - 1 - back, 2 + 2 * back, 1), Ink::Dark);
    }
}

/// How each piece of the confetti flies off, in eighths of a dot for each step.
const CONFETTI: [(i32, i32); 14] = [
    (-10, 19),
    (-8, 12),
    (-7, 24),
    (-5, 16),
    (-4, 27),
    (-2, 21),
    (-1, 30),
    (1, 25),
    (2, 17),
    (4, 28),
    (5, 20),
    (6, 13),
    (8, 23),
    (10, 16),
];

/// It bursts once the dolphin is whole, stays around it, and is over before anybody has read the words.
fn draw_confetti(canvas: &mut Canvas<'_>) {
    const WAITS: i32 = 6;
    const STEPS: i32 = 20;
    let at = step(canvas, WAITS + STEPS) - WAITS;
    if !(1..STEPS).contains(&at) {
        return;
    }
    let (x, y) = (canvas.width() / 2, canvas.height() / 2 - 4);
    for (piece, (aside, up)) in (0..).zip(CONFETTI) {
        let (x, y) = (x + aside * at / 8, y - up * at / 8 + at * at / 5);
        // Each turns as it falls, so it is wide, small and tall by turns.
        let (width, height) = [(3, 1), (2, 2), (1, 3), (2, 2)][((at / 2 + piece) % 4) as usize];
        canvas.fill(Area::new(x, y, width, height), Ink::Dark);
    }
}

/// The new version is there.
pub fn feast(canvas: &mut Canvas<'_>, name: &str, words: &str) {
    /// The dolphin and some air.
    const PLACE: i32 = 40;
    let mut area = canvas.area();
    let portrait = canvas.is_portrait();
    let place = if portrait { area.take_top(PLACE + 4) } else { area.take_left(PLACE + 4) };
    let dolphin = Message { picture: Picture::Dolphin, heading: "", body: "", progress: None };
    // A message puts its picture beside its words when it lies down, and there are none.
    let room = if portrait { place } else { Area { width: place.width + 8, ..place } };
    View::new("", Content::Message(dolphin)).draw(&mut canvas.part(room));
    if portrait {
        let mut area = area.inset(2, 0);
        let taken = write_version(canvas, name, area);
        area.take_top(taken + 5);
        canvas.write_lines(words, area, Align::Center, Weight::Regular);
    } else {
        let mut area = Area { width: area.width - 2, ..area };
        let lines = oxiflipper_design::wrap(words, area.width, Weight::Regular).count() as i32;
        let high = if numerals(name).is_some() { NUMERAL_HEIGHT } else { LINE };
        area.take_top(((area.height - high - 3 - lines * LINE) / 2).max(1));
        let taken = match numerals(name).filter(|number| numerals_width(number.as_str()) <= area.width) {
            Some(number) => {
                canvas.write_numerals(number.as_str(), area.x, area.y);
                NUMERAL_HEIGHT
            }
            None => canvas.write_lines(Name(short(name)), area, Align::Left, Weight::Bold) * LINE,
        };
        area.take_top(taken + 3);
        canvas.write_lines(words, area, Align::Left, Weight::Regular);
    }
    draw_confetti(&mut canvas.part(place));
}

/// Which of the things that are new this is: a part of a line for each, and those that were seen are full.
fn draw_place(canvas: &mut Canvas<'_>, at: u8, count: u8) {
    const FILLS: i32 = 10;
    let (at, count, width) = (i32::from(at), i32::from(count), canvas.width() - 3);
    // With more than that nobody could tell the parts apart.
    if !(2..=16).contains(&count) {
        return;
    }
    for part in 0..count {
        let (from, to) = (part * width / count, (part + 1) * width / count);
        let whole = to - from - 2;
        // The one that has just come fills up.
        let seen = match part.cmp(&at) {
            Ordering::Less => whole,
            Ordering::Equal => whole * step(canvas, FILLS) / FILLS,
            Ordering::Greater => 0,
        };
        canvas.fill(Area::new(2 + from, 1, whole, 1), Ink::Dark);
        canvas.fill(Area::new(2 + from, 2, seen, 1), Ink::Dark);
    }
}

/// One thing that is new: its picture, and what it is in a sentence.
pub fn page(canvas: &mut Canvas<'_>, picture: Option<&Drawing<'_>>, words: &str, (at, count): (u8, u8)) {
    draw_place(canvas, at, count);
    let mut area = canvas.area();
    area.take_top(5);
    let star = Icon::Star.drawing();
    let size = |picture: &Drawing<'_>| {
        let is_large = picture.width() > 64 || picture.height() > 40;
        if is_large {
            ((picture.width() + 1) / 2, (picture.height() + 1) / 2)
        } else {
            (picture.width(), picture.height())
        }
    };
    let (width, height) = picture.map_or((2 * star.width(), 2 * star.height()), size);
    let portrait = canvas.is_portrait();
    let place = if portrait { area.take_top(height + 8) } else { area.take_left(width + 4) };
    let place = place.center(width, height);
    match picture {
        Some(picture) if width < picture.width() => draw_half(canvas, picture, place),
        Some(picture) => canvas.draw(picture, place.x, place.y),
        None => canvas.draw_large(star, place.x, place.y),
    }
    if portrait {
        canvas.write_lines(Name(words), area.inset(2, 0), Align::Center, Weight::Regular);
    } else {
        let mut area = Area { width: area.width - 1, ..area };
        let lines = oxiflipper_design::wrap(words, area.width, Weight::Regular).count() as i32;
        area.take_top(((area.height - lines * LINE) / 2).max(0));
        canvas.write_lines(Name(words), area, Align::Left, Weight::Regular);
    }
}

/// At half of its size: a dot is dark when two of its four are, so that a line of one dot does not go away.
fn draw_half(canvas: &mut Canvas<'_>, picture: &Drawing<'_>, place: Area) {
    // Four rows of four dots would need the picture twice, and this needs a row of counts.
    let mut row = [0_u8; 64];
    let mut now = 0;
    let write = |canvas: &mut Canvas<'_>, row: &mut [u8; 64], y: i32| {
        for (x, count) in (0..).zip(row.iter_mut()) {
            if core::mem::take(count) >= 2 {
                canvas.dot(place.x + x, place.y + y, Ink::Dark);
            }
        }
    };
    for (x, y) in picture.dots() {
        if y / 2 != now {
            write(canvas, &mut row, now);
            now = y / 2;
        }
        if let Some(count) = row.get_mut(x as usize / 2) {
            *count += 1;
        }
    }
    write(canvas, &mut row, now);
}

/// A picture that nobody says anything about has all of the display. It has the shape of the display as that is built,
/// and stays so when the device is held upright.
pub fn whole(canvas: &mut Canvas<'_>, picture: &Drawing<'_>) {
    let (long, short) = (canvas.width().max(canvas.height()), canvas.width().min(canvas.height()));
    let (left, top) = ((long - picture.width()) / 2, (short - picture.height()) / 2);
    for (x, y) in picture.dots() {
        let (x, y) = (left + x, top + y);
        let (x, y) = if canvas.is_portrait() { (short - 1 - y, x) } else { (x, y) };
        canvas.dot(x, y, Ink::Dark);
    }
}

/// Whether this is a version that is older than the one in use, the same, or newer. None for another firmware.
pub fn against(here: &str, there: Option<Version>) -> Option<Ordering> {
    Some(there?.cmp(&version(here)?))
}
