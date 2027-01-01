// SPDX-License-Identifier: GPL-3.0-only

//! The small scenes in which the dolphin comes in: beside the words of a [`Message`](crate::Message), in the photo of its
//! passport, and over the whole display as it goes up a level. Each goes by its age, ends at rest, and stays there: a
//! picture that nobody touched does not move for ever.

use crate::{
    Icon,
    canvas::{Area, Canvas, Motion},
    dolphin::{
        Dolphin, Eye,
        leap::Leap,
        sine,
        water::{Sea, Splash, nearest},
    },
    frame::Ink,
    letters::{Align, LINE, Weight, count_lines},
    motion::FRAME,
    numerals::{Numerals, Size},
};

/// What the dolphin does beside the words.
#[derive(Clone, Copy)]
pub enum Act {
    /// Something long is done: a leap for joy.
    Cheers,
    /// There is no card: it looks up at the place of one.
    Misses,
    /// The first thing of its kind that was ever saved, on its nose.
    Balances(Icon),
    /// It is its birthday.
    Celebrates,
    /// It comes by, and stays at the surface.
    Floats,
}

/// How long until each of them is at rest.
const LOOKED: u32 = 2_300;
const CHEERED: u32 = 1_300;
const MISSED: u32 = 1_200;
const BALANCED: u32 = 1_700;
const CELEBRATED: u32 = 2_400;
const FLOATED: u32 = 1_800;

/// Where the time of a scene is that is this old. It is at its end from the start for whoever wants less motion.
#[inline(never)]
pub(crate) fn time_of(canvas: &mut Canvas<'_>, age: u32, ends: u32) -> u32 {
    if canvas.frame.moment.motion == Motion::Less || age >= ends {
        return ends;
    }
    canvas.moves(FRAME);
    age
}

/// How far something is on its way at this time, from 0 to 1.
pub(crate) fn passed(time: u32, from: u32, to: u32) -> f32 {
    (time.clamp(from, to) - from) as f32 / (to - from).max(1) as f32
}

/// The same for what begins and ends softly.
pub(crate) fn eased(time: u32, from: u32, to: u32) -> f32 {
    let far = passed(time, from, to);
    far * far * (3.0 - 2.0 * far)
}

/// Up and down again between two times, from 0 to 1.
fn bump(time: u32, from: u32, to: u32) -> f32 {
    let far = passed(time, from, to);
    4.0 * far * (1.0 - far)
}

/// To and fro, once in so many milliseconds, from -1 to 1.
pub(crate) fn sways(time: u32, each: u32) -> f32 {
    sine((time % each) as f32 / each as f32)
}

/// Its head out of the water, up to its chest. `up` is how much of the way it is up, from 0 to 1.
fn peeks(x: f32, sea: &Sea<'_>, size: f32, up: f32) -> Dolphin {
    let down = size * (0.7 - 0.69 * up) + sea.sinks(x);
    let from = Dolphin { heading: 62.0, bend: -10.0, nod: -20.0, ..Dolphin::new(x, sea.row as f32 + down, size) };
    from.toward(&Dolphin { heading: 82.0, bend: -14.0, nod: -56.0, ..from }, up)
}

/// The height of the water in a picture beside words, and how large the dolphin is in it.
fn sizes(canvas: &Canvas<'_>) -> (i32, f32) {
    (canvas.height() - 6, (canvas.height() as f32 * 1.55).min(62.0))
}

/// A little water moves where it comes up.
fn comes_up(x: f32) -> [Splash; 1] {
    [Splash { at: 0, x: nearest(x) as i16, over: 0, strength: 1 }]
}

/// There is nothing here: it comes up out of empty water, looks to one side and to the other, and then to the words.
pub(crate) fn look_around(canvas: &mut Canvas<'_>) {
    let time = time_of(canvas, canvas.frame.moment.age, LOOKED);
    let (row, size) = sizes(canvas);
    let x = (canvas.width() / 2 - 3) as f32;
    let splashes = comes_up(x + 2.0);
    let sea = Sea::new(row, time, &splashes);
    // It turns around where it is, so for a moment one sees it from the front.
    let turned = eased(time, 800, 980) - eased(time, 1_600, 1_780);
    let eye = match time {
        560..700 | 1_250..1_380 => Eye::SHUT,
        1_900.. if canvas.is_portrait() => Eye::DOWN,
        _ => Eye::OPEN,
    };
    let dolphin = Dolphin { width: 1.0 - 2.0 * turned, eye, ..peeks(x, &sea, size, eased(time + 160, 0, 460)) };
    dolphin.draw(canvas);
    sea.draw_around(canvas, Some(&dolphin), 0..canvas.width());
}

impl Act {
    pub(crate) fn draw(self, canvas: &mut Canvas<'_>) {
        let age = canvas.frame.moment.age;
        let (row, size) = sizes(canvas);
        let (width, middle) = (canvas.width(), canvas.width() / 2);
        let (across, center) = (width as f32, middle as f32);
        match self {
            Self::Cheers => {
                let time = time_of(canvas, age, CHEERED);
                let leap = Leap {
                    from: 2.0,
                    to: across - 2.0,
                    row,
                    height: row as f32 - size * 0.18,
                    size: size * 0.53,
                    at: 0,
                    takes: 760,
                    hits: [1, 2],
                };
                // It is out of the water already as the words come.
                let began = time + 130;
                let splashes = leap.splashes();
                let sea = Sea::new(row, began, &splashes);
                let leaps = leap.dolphin(began);
                let comes = (time > 700).then(|| {
                    let eye = if time > 860 { Eye::GLAD } else { Eye::OPEN };
                    Dolphin { eye, ..peeks(center - 3.0, &sea, size, eased(time, 700, 1_000)) }
                });
                let dolphin = leaps.or(comes);
                if let Some(dolphin) = &dolphin {
                    dolphin.draw(canvas);
                }
                sea.draw_around(canvas, dolphin.as_ref(), 0..width);
            }
            Self::Misses => {
                let time = time_of(canvas, age, MISSED);
                let splashes = comes_up(center - 6.0);
                let sea = Sea::new(row, time, &splashes);
                let peeks = peeks(center - 8.0, &sea, size * 0.8, eased(time + 160, 0, 460));
                let dolphin = Dolphin { eye: Eye::UP, nod: -38.0, ..peeks };
                dolphin.draw(canvas);
                sea.draw_around(canvas, Some(&dolphin), 0..width);
                // The place of a card, which sways a bit until it hangs still.
                let aside = 3.0 * sways(time, 600) * (MISSED - time) as f32 / MISSED as f32;
                draw_place(canvas, Area::new(middle + 5 + nearest(aside), 1, 12, 15));
            }
            Self::Balances(icon) => {
                let time = time_of(canvas, age, BALANCED);
                let size = size * 0.65;
                let splashes = comes_up(center);
                let sea = Sea::new(row, time, &splashes);
                let up = eased(time + 120, 0, 480);
                // It gives with the weight, before it throws the thing and as it comes back.
                let dips = 3.0 * (bump(time, 430, 620) + bump(time, 1_220, 1_460));
                let from = row as f32 + size * 0.7;
                // The thing has to fit over it.
                let there = (row as f32 - size / 5.0).max((2 * Icon::SIZE + 2) as f32 + size * 0.4);
                let eye = if time > 1_300 { Eye::GLAD } else { Eye::UP };
                let y = from - (from - there) * up + dips;
                let dolphin = Dolphin { heading: 84.0, bend: 8.0, fin: 60.0, eye, ..Dolphin::new(center, y, size) };
                dolphin.draw(canvas);
                sea.draw_around(canvas, Some(&dolphin), 0..width);
                let (nose, top) = dolphin.place(0.0, 0.0);
                let flown = passed(time, 620, 1_220);
                let height = nearest(22.0 * bump(time, 620, 1_220));
                // Once around while it is in the air.
                let seen = if flown > 0.0 && flown < 1.0 { sine(flown + 0.25) } else { 1.0 };
                draw_turned(canvas, icon, nearest(nose), nearest(top) - 2 * Icon::SIZE - height, seen);
            }
            Self::Celebrates => {
                let time = time_of(canvas, age, CELEBRATED);
                let splashes = comes_up(center);
                let sea = Sea::new(row, time, &splashes);
                let mut dolphin = peeks(center - 4.0, &sea, size * 0.9, eased(time + 160, 0, 460));
                if (480..1_920).contains(&time) {
                    // It nods along.
                    dolphin.at.1 += 2.0 * bump(time % 480, 0, 480);
                }
                dolphin.eye = Eye::GLAD;
                dolphin.draw(canvas);
                draw_hat(canvas, dolphin.place(0.19, 0.15));
                sea.draw_around(canvas, Some(&dolphin), 0..width);
                confetti(canvas, row, time);
            }
            Self::Floats => {
                let time = time_of(canvas, age, FLOATED);
                let size = size.min(across * 0.75);
                let far = eased(time + 200, 0, 1_100);
                let x = -size / 2.0 + (center + 3.0 + size / 2.0) * far;
                let sea = Sea::new(row, time, &[]);
                // It goes up and down as it swims, less and less.
                let beat = sways(time, 500) * (FLOATED - time) as f32 / FLOATED as f32;
                let eye = if (1_300..1_420).contains(&time) { Eye::SHUT } else { Eye::OPEN };
                let dolphin = Dolphin {
                    heading: 7.0 + sea.slope(x),
                    bend: 20.0,
                    nod: 6.0,
                    tail: 14.0 * beat,
                    eye,
                    ..Dolphin::new(x, row as f32 - 1.0 + sea.sinks(x) + 1.5 * beat, size)
                };
                dolphin.draw(canvas);
                sea.draw_around(canvas, Some(&dolphin), 0..width);
                if let Some(since) = time.checked_sub(1_150) {
                    blow(canvas, dolphin.place(0.215, 0.2), since);
                }
            }
        }
    }
}

/// Where a card would be: its outline in dashes, with the corner that a card lacks.
fn draw_place(canvas: &mut Canvas<'_>, area: Area) {
    const CORNER: i32 = 3;
    let (right, bottom) = (area.right() - 1, area.bottom() - 1);
    let top = (area.x..right - CORNER).map(|x| (x, area.y));
    let corner = (0..CORNER).map(|step| (right - CORNER + step, area.y + step));
    let side = (area.y + CORNER..bottom).map(|y| (right, y));
    let foot = (area.x..=right).rev().map(|x| (x, bottom));
    let back = (area.y + 1..bottom).rev().map(|y| (area.x, y));
    for ((x, y), at) in top.chain(corner).chain(side).chain(foot).chain(back).zip(0..) {
        if at % 4 < 2 {
            canvas.dot(x, y, Ink::Dark);
        }
    }
}

/// An icon at twice its size, as it is while it turns around its middle. From behind it is the same.
fn draw_turned(canvas: &mut Canvas<'_>, icon: Icon, middle: i32, top: i32, seen: f32) {
    let half = nearest(Icon::SIZE as f32 * seen.abs()).max(1);
    let area = Area::new(middle - half, top, 2 * half, 2 * Icon::SIZE);
    canvas.fill(area.inset(-1, -1), Ink::Clear);
    for row in 0..area.height {
        for column in 0..area.width {
            if icon.drawing().is_dark(column * Icon::SIZE / area.width, row / 2) {
                canvas.dot(area.x + column, top + row, Ink::Dark);
            }
        }
    }
}

/// A pointed one, with a ball on it, on the crown of its head.
fn draw_hat(canvas: &mut Canvas<'_>, (x, y): (f32, f32)) {
    let (x, y) = (nearest(x), nearest(y));
    for row in 0..9 {
        let half = row / 2;
        let line = Area::new(x - half, y - 8 + row, 2 * half + 1, 1);
        canvas.fill(line.inset(-1, 0), Ink::Clear);
        // Stripes, so that it is no part of the body.
        canvas.fill(line, if row % 4 == 3 { Ink::Clear } else { Ink::Dark });
        canvas.dot(line.x, line.y, Ink::Dark);
        canvas.dot(line.right() - 1, line.y, Ink::Dark);
    }
    canvas.fill(Area::new(x - 1, y - 11, 3, 3), Ink::Dark);
}

/// It comes down all over the picture, and what is left of it at the end hangs in the air.
fn confetti(canvas: &mut Canvas<'_>, row: i32, time: u32) {
    for piece in 0..14 {
        let x = (piece * 17 + 5) % canvas.width();
        let pace = 14 + piece * 5 % 9;
        let y = (piece * 23) % row - row + pace * time as i32 / 1000;
        let y = if y > 0 { y % row } else { y };
        let aside = nearest(2.0 * sways(time + piece as u32 * 140, 720));
        let (x, is_flat) = (x + aside, (time as i32 / 160 + piece) % 2 == 0);
        let place = if is_flat { Area::new(x, y, 2, 1) } else { Area::new(x, y, 1, 2) };
        if !(place.x - 1..=place.right()).any(|x| (y - 1..=y + 2).any(|y| canvas.is_dark(x, y))) {
            canvas.fill(place, Ink::Dark);
        }
    }
}

/// The breath of a dolphin: a few drops that go up out of its head and fall to both sides.
fn blow(canvas: &mut Canvas<'_>, (x, y): (f32, f32), since: u32) {
    for (aside, late) in [(-9.0, 0), (9.0, 0), (-5.0, 70), (6.0, 70), (-13.0, 130), (12.0, 130)] {
        let time = since.saturating_sub(late) as f32 / 1000.0;
        let up = 48.0 * time - 130.0 * time * time;
        if up > 0.0 {
            canvas.dot(nearest(x + aside * 2.5 * time), nearest(y - up) - 2, Ink::Dark);
        }
    }
}

/// The dolphin of the person on the photo of its passport. Each level has its own: it is a little larger, and there is one
/// more mark beside it, until ten of them are full. An old one has scars.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Portrait {
    /// From 1 to 30.
    pub level: u8,
    pub face: Face,
}

/// How it feels, as its eye says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Happy,
    Calm,
    Angry,
}

impl Portrait {
    /// The photo, and the marks to its left.
    pub const SIZE: (i32, i32) = (35, 30);
    const MARKS: i32 = 4;
    /// How many levels it is a calf, and how many it is not old.
    const STAGE: u8 = 10;
    /// It moves while OK is held on it, and once as it comes.
    const BREATH: u32 = 1_900;
    const COMES: u32 = 320;

    pub(crate) fn draw(self, canvas: &mut Canvas<'_>) {
        let level = self.level.clamp(1, 3 * Self::STAGE);
        let marks = i32::from((level - 1) % Self::STAGE) + 1;
        for mark in 0..i32::from(Self::STAGE) {
            // From the foot up, as a scale is.
            let y = canvas.height() - 3 - 3 * mark;
            let is_done = mark < marks;
            canvas.fill(
                Area::new(
                    if is_done { 0 } else { 1 },
                    y + i32::from(!is_done),
                    if is_done { 3 } else { 1 },
                    if is_done { 2 } else { 1 },
                ),
                Ink::Dark,
            );
        }
        let photo = Area { x: Self::MARKS, width: canvas.width() - Self::MARKS, ..canvas.area() };
        let moment = canvas.moment();
        let part = &mut canvas.part(photo.inset(1, 1));
        let row = part.height() - 4;
        let size = 44.0 + f32::from(level) * 0.6;
        let held = moment.ok_held_for.map_or(0, |time| time % Self::BREATH);
        if moment.ok_held_for.is_some() {
            part.moves(FRAME);
        }
        let comes = eased(time_of(part, moment.age, Self::COMES) + 200, 0, 520);
        let sea = Sea::new(row, held, &[]);
        let mut dolphin = peeks((part.width() / 2 - 2) as f32, &sea, size, comes);
        dolphin.at.1 += 3.0 * bump(held, 0, Self::BREATH);
        dolphin.is_old = level > 2 * Self::STAGE;
        dolphin.eye = match self.face {
            _ if (900..1_050).contains(&held) => Eye::SHUT,
            Face::Happy => Eye::GLAD,
            Face::Calm => Eye::OPEN,
            Face::Angry => Eye::CROSS,
        };
        dolphin.draw(part);
        sea.draw_around(part, Some(&dolphin), 0..photo.width);
        canvas.outline(photo);
    }
}

/// It goes up a level, over the whole display: it leaps over the old number, and what the water does to it makes it the new
/// one. All is at rest after [`Self::TAKES`].
pub struct LevelUp<'a> {
    pub level: u8,
    /// "Level 7", and a line under it at the levels where it grows up.
    pub words: &'a str,
    pub more: &'a str,
}

impl LevelUp<'_> {
    pub const TAKES: u32 = 2_000;
    /// When the number is the new one.
    const TURNS: u32 = 1_120;

    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let time = time_of(canvas, canvas.frame.moment.age, Self::TAKES);
        let portrait = canvas.is_portrait();
        let (width, height) = (canvas.width(), canvas.height());
        let mut words = canvas.area();
        words.take_top(1);
        let lines = |words, weight| count_lines(words, width, weight) * LINE;
        let heading = lines(self.words, Weight::Bold);
        let row = height - if portrait { 22 } else { 7 };
        let size = if portrait { 38.0 } else { 40.0 } + f32::from(self.level) / 3.0;

        let number =
            crate::Line::from_format(format_args!("{}", if time < Self::TURNS { self.level - 1 } else { self.level }));
        let number = Numerals::of(number.as_str());
        let (wide, tall) = Size::Double.of(&number);
        let place = if portrait { width / 2 } else { width - 32 };
        // It jumps up with the swell, and floats again.
        let hop = 12.0 * bump(time, Self::TURNS - 190, Self::TURNS + 210);
        let settles = 1.5 * bump(time, Self::TURNS + 210, Self::TURNS + 420);
        let top = if portrait { row - tall - 34 } else { row - tall - 2 } - nearest(hop - settles);
        let half = wide / 2 + 2;
        canvas.write_number(&number, Size::Double, 2 * place, top);
        if (Self::TURNS..Self::TURNS + 240).contains(&time) {
            let out = (time - Self::TURNS) as i32 / 50;
            for side in [-1, 1] {
                for (up, slant) in [(4, -1), (tall / 2, 0), (tall - 5, 1)] {
                    for far in out..out + 4 {
                        canvas.dot(place + side * (half + far), top + up + slant * far / 2, Ink::Dark);
                    }
                }
            }
        }
        // Over the number, and under the words.
        let leap = Leap {
            from: -4.0,
            to: (width + 4) as f32,
            row,
            height: row as f32 - size / 4.0 - if portrait { 26.0 } else { 0.0 },
            size,
            at: 0,
            takes: 1_000,
            hits: [2, 3],
        };
        let began = time + 120;
        let splashes = leap.splashes();
        let sea = Sea::new(row, began, &splashes);
        let comes = (time > 1_100).then(|| {
            let x = if portrait { width / 2 - 4 } else { 30 };
            let eye = if time > 1_500 { Eye::GLAD } else { Eye::OPEN };
            Dolphin { eye, ..peeks(x as f32, &sea, size * 1.25, eased(time, 1_100, 1_560)) }
        });
        let dolphin = leap
            .dolphin(began)
            .or(comes)
            .map(|dolphin| Dolphin { is_old: self.level > 2 * Portrait::STAGE, ..dolphin });
        if let Some(dolphin) = &dolphin {
            dolphin.draw_over(canvas);
        }
        sea.draw_around(canvas, dolphin.as_ref(), 0..width);
        if time > 1_300 {
            let place = Area { height: heading, ..words };
            canvas.write_lines(self.words, place, Align::Center, Weight::Bold);
            words.take_top(heading);
            canvas.write_lines(self.more, words, Align::Center, Weight::Regular);
        }
    }
}
