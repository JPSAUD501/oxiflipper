// SPDX-License-Identifier: GPL-3.0-only

//! The small scenes in which the dolphin comes in: beside the words of a [`Message`](crate::Message), in the photo of its
//! passport, and over the whole display as it goes up a level. Each goes by its age, ends at rest, and stays there: a
//! picture that nobody touched does not move for ever.

use crate::{
    Icon,
    canvas::{Area, Canvas, Motion},
    frame::Ink,
    letters::{Align, LINE, Weight, count_lines},
    numerals::Size,
    puppet::{Eye, FINE, Pose, Puppet, WAY, cos, sin},
    water::{Leap, Water, eased, passed},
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
    /// It comes by, and stays at the surface, all of it to be seen.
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
fn time_of(canvas: &Canvas<'_>, age: u32, ends: u32) -> u32 {
    if canvas.moment().motion == Motion::Less { ends } else { age.min(ends) }
}

/// Its head out of the water, up to its chest. `up` is how much of the way it is up, from 0 to [`WAY`].
fn peeks(x: i32, row: i32, size: i32, up: i32) -> Puppet {
    let down = size * 7 / 10 - (size * 7 / 10 + size / 9) * up / WAY;
    let from = Pose::at(x as i16, (row + down) as i16, 62).bent(-10).nod(-20);
    let to = Pose { heading: 76, ..from }.bent(-22).nod(-52);
    Puppet::between(from, to, up, size)
}

/// The height of the water in a picture beside words, and how large the dolphin is in it.
fn sizes(canvas: &Canvas<'_>) -> (i32, i32) {
    (canvas.height() - 6, (canvas.height() * 5 / 4).min(50))
}

fn water(row: i32, time: u32, splashes: [Option<(i32, u32)>; 2], canvas: &mut Canvas<'_>) {
    Water { splashes, ..Water::calm(row, time) }.draw(canvas, 0..canvas.width());
}

/// There is nothing here: it comes up out of empty water, looks to one side and to the other, and then to the words.
pub(crate) fn look_around(canvas: &mut Canvas<'_>) {
    let time = time_of(canvas, canvas.moment().age, LOOKED);
    let (row, size) = sizes(canvas);
    let x = canvas.width() / 2 - 3;
    let mut puppet = peeks(x, row, size, eased(time + 160, 0, 460));
    // It turns around where it is, so for a moment one sees it from the front.
    let turned = eased(time, 800, 980) - eased(time, 1_600, 1_780);
    puppet.across = FINE - 2 * FINE * turned / WAY;
    puppet.eye = match time {
        560..700 | 1_250..1_380 => Eye::Shut,
        1_900.. if canvas.is_portrait() => Eye::Down,
        _ => Eye::Open,
    };
    if puppet.across.abs() < FINE / 4 {
        puppet.across = FINE / 4;
    }
    puppet.draw(canvas);
    water(row, time, [Some((x + 2, 0)), None], canvas);
}

impl Act {
    pub(crate) fn draw(self, canvas: &mut Canvas<'_>) {
        let age = canvas.moment().age;
        let (row, size) = sizes(canvas);
        let (width, middle) = (canvas.width(), canvas.width() / 2);
        match self {
            Self::Cheers => {
                let time = time_of(canvas, age, CHEERED);
                let size = size * 2 / 3;
                // It is out of the water already as the words come.
                let leap = Leap { from: 2, to: width - 2, row, height: row - size / 3, size, at: 0, takes: 760 };
                let began = time + 130;
                if let Some(puppet) = leap.puppet(began) {
                    puppet.draw(canvas);
                }
                if time > 620 {
                    let up = eased(time, 700, 1_000);
                    let eye = if time > 860 { Eye::Glad } else { Eye::Open };
                    Puppet { eye, ..peeks(middle - 3, row, size * 3 / 2, up) }.draw(canvas);
                }
                water(row, began, leap.splashes(), canvas);
            }
            Self::Misses => {
                let time = time_of(canvas, age, MISSED);
                let size = size * 4 / 5;
                let puppet = peeks(middle - 8, row, size, eased(time + 160, 0, 460));
                Puppet { eye: Eye::Up, nod: -38 * FINE, ..puppet }.draw(canvas);
                water(row, time, [Some((middle - 6, 0)), None], canvas);
                // The place of a card, which sways a bit until it hangs still.
                let sways = 3 * sin(time as i32 * 360 / 600 * FINE) * (MISSED - time) as i32 / MISSED as i32 / 1024;
                draw_place(canvas, Area::new(middle + 5 + sways, 1, 12, 15));
            }
            Self::Balances(icon) => {
                let time = time_of(canvas, age, BALANCED);
                let size = size * 3 / 5;
                let up = eased(time + 120, 0, 480);
                // It gives with the weight, before it throws the thing and as it comes back.
                let dips = 3 * (bump(time, 430, 620) + bump(time, 1_220, 1_460)) / WAY;
                let x = middle;
                let from = row + size * 7 / 10;
                // The thing has to fit over it.
                let there = (row - size / 5).max(2 * Icon::SIZE + size * 2 / 5 + 2);
                let y = from - (from - there) * up / WAY + dips;
                let mut puppet = Puppet::new(Pose::at(x as i16, y as i16, 84).bent(8).fin(60), size);
                puppet.eye = if time > 1_300 { Eye::Glad } else { Eye::Up };
                puppet.draw(canvas);
                water(row, time, [Some((x, 0)), None], canvas);
                let (nose, top) = puppet.place(0, 0);
                let flown = passed(time, 620, 1_220);
                let height = 4 * 22 * flown / WAY * (WAY - flown) / WAY;
                // Once around while it is in the air.
                let across = if (1..WAY).contains(&flown) { cos(flown * 360 / WAY * FINE) } else { 1024 };
                draw_turned(canvas, icon, nose, top - 2 * Icon::SIZE - height, across);
            }
            Self::Celebrates => {
                let time = time_of(canvas, age, CELEBRATED);
                let size = size * 9 / 10;
                let mut puppet = peeks(middle - 4, row, size, eased(time + 160, 0, 460));
                // It nods along.
                puppet.y += FINE * 2 * bump(time % 480, 0, 480) / WAY * i32::from((480..1_920).contains(&time));
                puppet.eye = Eye::Glad;
                puppet.draw(canvas);
                draw_hat(canvas, puppet.place(190, 150));
                water(row, time, [Some((middle, 0)), None], canvas);
                confetti(canvas, row, time);
            }
            Self::Floats => {
                let time = time_of(canvas, age, FLOATED);
                let size = size.min(width * 3 / 4);
                let far = eased(time + 200, 0, 1_100);
                let x = -size / 2 + (middle + 3 + size / 2) * far / WAY;
                // It goes up and down as it swims, less and less.
                let beat = sin(time as i32 * 360 / 500 * FINE) * (FLOATED - time) as i32 / FLOATED as i32;
                let y = row - size / 7 + 2 * beat / 1024 + 4 * (WAY - far) / WAY;
                let pose = Pose::at(x as i16, y as i16, 0).bent(16).fin(50);
                let mut puppet = Puppet { tail: 14 * FINE * beat / 1024, ..Puppet::new(pose, size) };
                puppet.eye = if (1_300..1_420).contains(&time) { Eye::Shut } else { Eye::Open };
                puppet.draw(canvas);
                water(row, time, [None; 2], canvas);
                blow(canvas, puppet.place(215, 200), time as i32 - 1_150);
            }
        }
    }
}

/// Up and down again between two times, from 0 to [`WAY`].
fn bump(time: u32, from: u32, to: u32) -> i32 {
    let far = passed(time, from, to);
    4 * far * (WAY - far) / WAY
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
fn draw_turned(canvas: &mut Canvas<'_>, icon: Icon, middle: i32, top: i32, across: i32) {
    let half = (Icon::SIZE * across.abs() / 1024).max(1);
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
fn draw_hat(canvas: &mut Canvas<'_>, (x, y): (i32, i32)) {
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
        let sways = sin((time as i32 / 2 + piece * 70) * FINE) * 2 / 1024;
        let (x, is_flat) = (x + sways, (time as i32 / 160 + piece) % 2 == 0);
        let place = if is_flat { Area::new(x, y, 2, 1) } else { Area::new(x, y, 1, 2) };
        if !(place.x - 1..=place.right()).any(|x| (y - 1..=y + 2).any(|y| canvas.is_dark(x, y))) {
            canvas.fill(place, Ink::Dark);
        }
    }
}

/// The breath of a dolphin: a few drops that go up out of its head and fall to both sides.
fn blow(canvas: &mut Canvas<'_>, (x, y): (i32, i32), since: i32) {
    if !(0..620).contains(&since) {
        return;
    }
    for (aside, late) in [(-9, 0), (9, 0), (-5, 70), (6, 70), (-13, 130), (12, 130)] {
        let since = since - late;
        if since > 0 {
            let up = 48 * since / 1000 - 130 * since / 1000 * since / 1000;
            canvas.dot(x + aside * since / 400, y - 2 - up.max(0), Ink::Dark);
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
    const BREATH: i32 = 1_900;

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
        let size = 28 + i32::from(level) * 3 / 5;
        let held = moment.ok_held_for.map_or(0, |time| time as i32 % Self::BREATH);
        let comes = if moment.motion == Motion::Less { WAY } else { eased(moment.age + 200, 0, 520) };
        let mut puppet = peeks(part.width() / 2 - 2, row, size, comes);
        puppet.is_old = level > 2 * Self::STAGE;
        puppet.y += FINE * 3 / 2 * (1024 - cos(held * 360 / Self::BREATH * FINE)) / 1024;
        puppet.eye = match self.face {
            _ if (900..1_050).contains(&held) => Eye::Shut,
            Face::Happy => Eye::Glad,
            Face::Calm => Eye::Open,
            Face::Angry => Eye::Cross,
        };
        puppet.draw(part);
        Water::calm(row, held as u32).draw(part, 0..photo.width);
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
        let time = time_of(canvas, canvas.moment().age, Self::TAKES);
        let portrait = canvas.is_portrait();
        let (width, height) = (canvas.width(), canvas.height());
        let mut words = canvas.area();
        words.take_top(1);
        let lines = |words, weight| count_lines(words, width, weight) * LINE;
        let heading = lines(self.words, Weight::Bold);
        let row = height - if portrait { 22 } else { 7 };
        let grown = i32::from(self.level);
        let size = if portrait { 38 } else { 40 } + grown / 3;

        let number =
            crate::Line::from_format(format_args!("{}", if time < Self::TURNS { self.level - 1 } else { self.level }));
        let (wide, tall) = Size::Double.of(number.as_str());
        let place = if portrait { width / 2 } else { width - 32 };
        // It jumps up with the swell, and floats again.
        let hop = 12 * bump(time, Self::TURNS - 190, Self::TURNS + 210) / WAY;
        let settles = 3 * bump(time, Self::TURNS + 210, Self::TURNS + 420) / WAY;
        let top = if portrait { row - tall - 34 } else { row - tall - 2 } - hop + settles / 2;
        let half = wide / 2 + 2;
        canvas.write_number(number.as_str(), Size::Double, 2 * place, top);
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
        let height = row - size / 4 - if portrait { 26 } else { 0 };
        let leap = Leap { from: -4, to: width + 4, row, height, size, at: 0, takes: 1_000 };
        let began = time + 120;
        let is_old = self.level > 2 * Portrait::STAGE;
        if let Some(puppet) = leap.puppet(began) {
            Puppet { is_old, ..puppet }.draw(canvas);
        }
        if time > 1_100 {
            let x = if portrait { width / 2 - 4 } else { 30 };
            let mut puppet = Puppet { is_old, ..peeks(x, row, size * 5 / 4, eased(time, 1_100, 1_560)) };
            puppet.eye = if time > 1_500 { Eye::Glad } else { Eye::Open };
            puppet.draw(canvas);
        }
        water(row, began, leap.splashes(), canvas);
        if time > 1_300 {
            let place = Area { height: heading, ..words };
            canvas.write_lines(self.words, place, Align::Center, Weight::Bold);
            words.take_top(heading);
            canvas.write_lines(self.more, words, Align::Center, Weight::Regular);
        }
    }
}
