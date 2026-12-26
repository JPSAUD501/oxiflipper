// SPDX-License-Identifier: GPL-3.0-only

//! The stories of the theme, each told again for a tall picture. What happens is the same, and where it happens is not: what
//! went from side to side goes up or down.
//!
//! A step is an eighth of a second, or a twelfth where something flies.

use std::{
    f32::consts::{PI, TAU},
    panic::resume_unwind,
};

use super::{Film, HEIGHT, WIDTH, deep, film, key, looks_up, put_mirrored, spray, stands, surface, treads};
use crate::{
    dolphin::{Dolphin, Eye},
    picture::{Ink, Picture, Point},
    props::{
        ARMS, BALL, BOAT_MIDDLE, BOTTLES, CHEST, CLOUD, CRAB, FISH, FOLDED_LETTER, LETTER, NOTE, NOTES, OCTOPUS,
        OPEN_CHEST, PUFFED, STAR, boat as paper_boat, bubble, ground, moon, pop, put, wave,
    },
};

const ALL: [fn() -> Film; 14] =
    [bubbles, ball, fish, nap, leap, boat, letter, music, chest, lighthouse, moonlight, stars, rain, sulk];

/// All at the same time, as the wide ones.
pub fn all() -> Vec<Film> {
    std::thread::scope(|scope| {
        let drawn = ALL.map(|story| scope.spawn(story));
        drawn.into_iter().map(|story| story.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
    })
}

/// How far a step is on its way between two others, from 0 to 1, and nothing outside of them.
fn part(step: i32, from: i32, to: i32) -> Option<f32> {
    (from..=to).contains(&step).then(|| (step - from) as f32 / (to - from) as f32)
}

/// How high something is that is thrown so high, at this part of its way.
fn thrown(high: f32, part: f32) -> f32 {
    4.0 * high * part * (1.0 - part)
}

fn sky_at_night(on: &mut Picture, lights: &[(i32, i32)]) {
    on.fill(0, 0, WIDTH, HEIGHT, Ink::Dark);
    for (x, y) in lights {
        on.dot(*x, *y, Ink::Light);
    }
}

/// The sun with its rays, which turn a little with each step.
fn sun(on: &mut Picture, (x, y): Point, radius: f32, turn: i32) {
    on.ring((x, y), radius);
    for ray in 0..8 {
        let (sin, cos) = ((ray as f32 + turn as f32 / 4.0) * PI / 4.0).sin_cos();
        let far = |far: f32| (x + cos * (radius + far), y + sin * (radius + far));
        on.line(far(2.5), far(5.0), 1.0, Ink::Dark);
    }
}

/// Out of the deep, over the top and into the deep again, in a leap as narrow as the display. `part` goes from 0 to 1.
fn leaps_up(size: f32, (from, to): (f32, f32), bottom: f32, top: f32, part: f32) -> Dolphin {
    let rise = bottom - top;
    let high = thrown(1.0, part);
    let heading = (4.0 * rise * (1.0 - 2.0 * part)).atan2(to - from).to_degrees();
    let place = (from + (to - from) * part, bottom - rise * high);
    Dolphin { heading, bend: 70.0 * high * high, at: place, fin: 25.0, ..Dolphin::new(0.0, 0.0, size) }
}

/// The row of the ground, in the deep.
const LAND: i32 = 121;

/// It blows a bubble, looks after it for a long way up, and is glad when it bursts.
fn bubbles() -> Film {
    let base = stands(27.0, 74.0, 60.0);
    let ground = |on: &mut Picture| ground(on, LAND, 0, &[(57, 20)]);
    let (x, y) = base.place(0.0, 0.0);
    let passive = film(152, |step, on| {
        ground(on);
        let nod = key(&[(58, -52.0), (92, -14.0), (112, -14.0), (124, -52.0)], step);
        let eye = match step {
            12..14 | 108..110 => Eye::Shut,
            60..108 => Eye::Up,
            110..126 => Eye::Glad,
            _ => Eye::Open,
        };
        let dolphin = Dolphin { nod, eye, ..base };
        match step {
            14..38 | 126..150 => treads(dolphin, step - 14, 24).draw(on),
            _ => dolphin.draw(on),
        }
        if (40..58).contains(&step) {
            let radius = key(&[(40, 1.5), (57, 6.0)], step);
            bubble(on, (x + radius, y), radius);
        } else if let Some(part) = part(step, 58, 107) {
            bubble(on, (x + 6.0 + 3.0 * (part * 1.5 * TAU).sin(), y - 32.0 * part), 6.0);
        } else if (108..110).contains(&step) {
            pop(on, (x + 6.0, y - 32.0), 4.0 + (step - 108) as f32);
        }
    });
    let active = film(56, |step, on| {
        ground(on);
        let nod = key(&[(0, -52.0), (10, -24.0), (44, -24.0), (54, -52.0)], step);
        treads(Dolphin { eye: Eye::Glad, nod, ..base }, step, 14).draw(on);
        let many = [(2.0, 2.0), (3.5, -3.0), (1.5, 9.0), (4.5, 4.0), (2.5, 13.0), (5.0, -6.0), (2.0, 11.0), (3.0, 0.0)];
        for (one, (radius, aside)) in (0..).zip(many) {
            let age = (step - 4 * one) as f32;
            if (0.0..32.0).contains(&age) {
                let aside = 3.0 + aside * (age / 14.0).min(1.0) + (age * 0.4 + one as f32).sin() * 2.0;
                bubble(on, (x + aside, y - 2.0 - 1.3 * age), radius);
            }
        }
    });
    Film { name: "Bubble", per_second: 8, passive, active }
}

/// A ball that it throws higher and higher.
fn ball() -> Film {
    const SEA: i32 = 80;
    let stands = |dip: f32| Dolphin { fin: 60.0, ..looks_up(31.0, 82.0 + dip, 57.0) };
    let draw = |on: &mut Picture, dolphin: Dolphin, waves: i32, ball: Option<(f32, i32)>| {
        deep(on, SEA, waves, Ink::Dark);
        dolphin.draw(on);
        surface(on, SEA, waves);
        if let Some((up, turn)) = ball {
            // In the air it knows nothing of how the dolphin moves.
            let (x, y) = if up < 1.0 { dolphin } else { stands(0.0) }.place(0.0, 0.0);
            put(on, BALL[turn.rem_euclid(4) as usize], x.round() as i32 - 5, (y - 11.0 - up).round() as i32);
        }
    };
    /// When it is thrown, how long it flies and how high.
    const THROWS: [(i32, i32, f32); 5] = [(8, 10, 9.0), (22, 10, 9.0), (36, 14, 22.0), (54, 18, 36.0), (76, 10, 9.0)];
    let passive = film(144, |step, on| {
        let flies = THROWS.iter().find_map(|(from, long, high)| {
            part(step, *from, from + long).map(|part| (thrown(*high, part), step - from))
        });
        // It goes down with the ball, and gives it a push.
        let push = |(from, long, high): &(i32, i32, f32)| {
            let deep = 1.0 + high / 14.0;
            match (step - from, step - from - long) {
                (-3..0, _) | (_, 1..3) => deep,
                (0..2, _) => -1.0,
                _ => 0.0,
            }
        };
        let push: f32 = THROWS.iter().map(push).sum();
        let eye = match step {
            38..48 | 56..70 => Eye::Up,
            88..104 => Eye::Glad,
            120..122 => Eye::Shut,
            _ => Eye::Open,
        };
        let tail = if step > 104 { treads(stands(0.0), step - 104, 20).tail } else { stands(0.0).tail };
        draw(on, Dolphin { eye, tail, ..stands(push.round()) }, step / 4, Some(flies.unwrap_or((0.0, 0))));
    });
    // Out of sight, and it takes a while until it is there again.
    let active = film(72, |step, on| {
        let ball = match step {
            6..14 => Some(((step - 5) as f32 * 9.0, step)),
            14..46 => None,
            46..54 => Some(((54 - step) as f32 * 9.0 - 6.0, step)),
            _ => Some(part(step, 58, 66).map_or((0.0, 0), |part| (thrown(6.0, part), step - 58))),
        };
        let dip = key(&[(0, 0.0), (4, 5.0), (7, -4.0), (14, 0.0), (52, 0.0), (55, 4.0), (59, 0.0)], step).round();
        // It looks for it on one side.
        let nod = key(&[(18, 0.0), (22, -40.0), (30, -40.0), (36, 0.0)], step);
        let eye = match step {
            7..18 | 36..54 => Eye::Up,
            26..28 => Eye::Shut,
            56.. => Eye::Glad,
            _ => Eye::Open,
        };
        draw(on, Dolphin { eye, nod, ..stands(dip) }, step / 4, ball);
    });
    Film { name: "Ball", per_second: 12, passive, active }
}

/// A small fish comes down to it, they look at each other, and it swims around the whole dolphin.
fn fish() -> Film {
    let base = stands(25.0, 73.0, 60.0);
    let ground = |on: &mut Picture| ground(on, LAND, 0, &[(8, 12), (57, 16)]);
    let (x, y) = base.place(0.0, 0.0);
    // Where the fish is when they look at each other.
    let (nose, height) = (x + 2.0, y - 5.0);
    let swims = |on: &mut Picture, step: i32, (x, y): Point, goes_right: bool| {
        let (thing, x, y) = (FISH[(step / 2 % 2) as usize], x.round() as i32, y.round() as i32);
        if goes_right { put_mirrored(on, thing, x, y) } else { put(on, thing, x, y) }
    };
    let passive = film(152, |step, on| {
        ground(on);
        // Twice around, and down as it goes. Before the belly it goes to the left, and behind the back to the right.
        let round = part(step, 64, 116).map(|part| {
            let (sin, cos) = (part * 2.0 * TAU).sin_cos();
            ((24.0 + 23.0 * cos, height + 44.0 * part), sin >= 0.0)
        });
        if let Some((place, false)) = round {
            swims(on, step, place, true);
        }
        let eye = match step {
            44..46 | 52..54 => Eye::Shut,
            20..40 => Eye::Up,
            64..104 => Eye::Down,
            104..130 => Eye::Glad,
            _ => Eye::Open,
        };
        let nod = [(16, -52.0), (24, -30.0), (40, -52.0), (70, -52.0), (84, -66.0), (108, -66.0), (120, -52.0)];
        treads(Dolphin { eye, nod: key(&nod, step), ..base }, step, 38).draw(on);
        if let Some((place, true)) = round {
            swims(on, step, place, false);
        }
        match step {
            12..42 => {
                let place = (key(&[(12, 66.0), (42, nose)], step), key(&[(12, 14.0), (42, height)], step));
                swims(on, step, place, false);
            }
            42..64 => swims(on, step / 3, (nose, height), false),
            117..134 => {
                let far = (step - 116) as f32;
                swims(on, step, (47.0 + far * far / 9.0, height + 44.0 - far), true);
            }
            _ => {}
        }
    });
    // A key frightens it.
    let active = film(64, |step, on| {
        ground(on);
        let up = key(&[(15, 0.0), (17, 5.0), (26, 0.0)], step).round();
        let eye = match step {
            0..15 => Eye::Up,
            34..36 => Eye::Shut,
            36.. => Eye::Glad,
            _ => Eye::Open,
        };
        Dolphin { eye, at: (25.0 - (up / 2.0).round(), 73.0 - up), ..base }.draw(on);
        match step {
            0..15 => {
                let place = (key(&[(0, 66.0), (15, nose + 1.0)], step), key(&[(0, 16.0), (15, height)], step));
                swims(on, step, place, false);
            }
            15..40 => {
                let shakes = if step < 24 { step % 2 } else { 0 };
                let up = key(&[(15, 0.0), (19, 6.0), (39, 1.0)], step);
                put(on, PUFFED, nose as i32 + 1 + shakes, (height - 3.0 - up) as i32);
            }
            40..58 => {
                let far = (step - 40) as f32;
                swims(on, step, (nose + far * far / 14.0, height - far * 2.6), true);
            }
            _ => {}
        }
    });
    Film { name: "Fish", per_second: 8, passive, active }
}

const LIGHTS: [(i32, i32); 13] = [
    (5, 16),
    (58, 14),
    (38, 18),
    (29, 25),
    (49, 28),
    (6, 41),
    (60, 40),
    (36, 37),
    (23, 47),
    (53, 52),
    (9, 56),
    (43, 45),
    (30, 14),
];

/// It sleeps as it stands, with its head out of the water, under the moon.
fn nap() -> Film {
    const SEA: i32 = 66;
    let sleeps = Dolphin { eye: Eye::Shut, nod: -62.0, fin: 20.0, tail: 0.0, ..stands(28.0, 75.0, 62.0) };
    let draw = |on: &mut Picture, dolphin: Dolphin, waves: i32| {
        sky_at_night(on, &LIGHTS);
        moon(on, (15.0, 29.0), 9.0, 0.0, Ink::Light);
        deep(on, SEA, waves, Ink::Light);
        dolphin.draw(on);
        surface(on, SEA, waves);
    };
    let passive = film(128, |step, on| {
        let down = key(&[(0, 0.0), (12, 2.0), (18, 2.0), (32, 0.0)], step % 32).round();
        draw(on, Dolphin { at: (28.0, 75.0 + down), ..sleeps }, step / 8);
        // Each letter goes up with a breath, and is larger the higher it is.
        for one in 0..3 {
            if let Some(part) = part(step % 64, 8 * one, 8 * one + 40) {
                let x = 44.0 + 4.0 * (part * TAU).sin() + 3.0 * part;
                z(on, (x as i32, 47 - (32.0 * part) as i32), 3 + (2.0 * part).round() as i32);
            }
        }
    });
    let active = film(56, |step, on| {
        let eye = match step {
            5..18 => Eye::Up,
            22..40 => Eye::Open,
            _ => Eye::Shut,
        };
        let nod = key(&[(4, -62.0), (9, -34.0), (16, -34.0), (24, -62.0)], step);
        draw(on, Dolphin { eye, nod, ..sleeps }, step / 8);
        // A star falls all the way, and the sea takes it.
        if let Some(part) = part(step, 9, 19) {
            let head = (62.0 - 10.0 * part, 12.0 + 53.0 * part * part);
            on.line((head.0 + 3.0, (head.1 - 4.0 - 14.0 * part).max(10.0)), head, 1.0, Ink::Light);
            on.line((head.0 - 1.0, head.1), (head.0 + 1.0, head.1), 1.0, Ink::Light);
        }
        if step > 19 {
            spray(on, 52, SEA, step - 20, Ink::Light);
        }
    });
    Film { name: "Nap", per_second: 8, passive, active }
}

/// A letter of one that sleeps, as wide as it is tall.
fn z(on: &mut Picture, (x, y): (i32, i32), side: i32) {
    for at in 0..side {
        for (x, y) in [(x + at, y), (x + at, y + side - 1), (x + side - 1 - at, y + at)] {
            on.dot(x, y, Ink::Light);
        }
    }
}

/// It comes by in the deep, and then leaps out of it to the sun.
fn leap() -> Film {
    const SEA: i32 = 82;
    const FLIES: i32 = 26;
    let scene = |on: &mut Picture, turn: i32, waves: i32| {
        sun(on, (15.0, 27.0), 6.5, turn);
        deep(on, SEA, waves, Ink::Dark);
    };
    let goes = |on: &mut Picture, step: i32, turns: bool| {
        let Some(part) = part(step, 0, FLIES) else { return };
        let mut dolphin = leaps_up(44.0, (8.0, 58.0), 146.0, 36.0, part);
        if turns {
            // Once around itself, backwards, at the top.
            dolphin.heading += 360.0 * key(&[(8, 0.0), (18, 1.0)], step);
        }
        dolphin.eye = if (0.25..0.8).contains(&part) { Eye::Glad } else { Eye::Open };
        dolphin.draw(on);
    };
    let drops = |on: &mut Picture, step: i32| {
        for (x, from) in [(17, 5), (49, 20)].into_iter().filter(|(_, from)| step >= *from) {
            spray(on, x, SEA, step - from, Ink::Dark);
        }
    };
    let passive = film(140, |step, on| {
        let waves = step / 5;
        scene(on, step / 20, waves);
        // First it goes the other way, far down.
        if step < 48 {
            let swims = step as f32 * TAU / 12.0;
            let place = (98.0 - 2.7 * step as f32, 106.0 + 3.0 * (swims / 2.0).sin());
            let dolphin = Dolphin { faces_left: true, tail: 14.0 * swims.sin(), ..Dolphin::new(0.0, 0.0, 46.0) };
            Dolphin { at: place, heading: 4.0, ..dolphin }.draw(on);
        }
        // The air that it leaves behind goes up.
        for (one, x) in (0..).zip([34.0, 22.0, 40.0]) {
            if let Some(part) = part(step, 40 + 7 * one, 58 + 7 * one) {
                bubble(on, (x + 2.0 * (part * TAU).sin(), 104.0 - 18.0 * part), 2.0);
            }
        }
        goes(on, step - 80, false);
        surface(on, SEA, waves);
        drops(on, step - 80);
    });
    let active = film(36, |step, on| {
        scene(on, 0, step / 4);
        goes(on, step, true);
        surface(on, SEA, step / 4);
        drops(on, step);
    });
    Film { name: "Leap", per_second: 12, passive, active }
}

/// A boat of paper comes by, and somebody under it lifts it up.
fn boat() -> Film {
    const SEA: i32 = 64;
    /// Where the dolphin is when its beak is at the boat.
    const REACHES: f32 = 91.0;
    const AWAY: f32 = 160.0;
    let draw = |on: &mut Picture, eye: Eye, tail: f32, y: f32, boat: (f32, f32), waves: i32| {
        deep(on, SEA, waves, Ink::Dark);
        Dolphin { eye, tail, ..looks_up(32.0, y.round(), 60.0) }.draw(on);
        surface(on, SEA, waves);
        let rides = if boat.1 > 0.5 { 0 } else { wave(boat.0 as i32 + BOAT_MIDDLE, waves) / 2 };
        paper_boat(on, boat.0.round() as i32, SEA - 13 - boat.1.round() as i32 + rides);
    };
    let swims = |step: i32| 14.0 * (step as f32 * TAU / 16.0).sin();
    let passive = film(168, |step, on| {
        let x = key(&[(0, -32.0), (44, 17.0), (130, 17.0), (166, 66.0)], step);
        let up = key(&[(74, 0.0), (86, 20.0), (98, 20.0), (110, 0.0)], step);
        let y = key(&[(46, AWAY), (70, REACHES), (112, REACHES), (122, REACHES + 12.0), (142, AWAY)], step);
        let eye = match step {
            60..86 => Eye::Up,
            92..94 => Eye::Shut,
            86..130 => Eye::Glad,
            _ => Eye::Open,
        };
        draw(on, eye, swims(step), y - up, (x, up), step / 6);
    });
    let active = film(56, |step, on| {
        // It throws the boat a little, and catches it.
        let up = key(&[(12, 0.0), (20, 12.0), (34, 12.0), (44, 0.0)], step);
        let flies = part(step, 20, 34).map_or(0.0, |part| thrown(18.0, part));
        let y = key(&[(0, AWAY), (12, REACHES), (44, REACHES), (55, AWAY)], step);
        draw(on, Eye::Glad, swims(step), y - up, (17.0, up + flies), step / 6);
    });
    Film { name: "Boat", per_second: 8, passive, active }
}

fn heart(on: &mut Picture, x: i32, y: i32) {
    put(on, &[".##.##.", "#######", "#######", ".#####.", "..###..", "...#..."], x, y);
}

/// A bottle with a letter in it, and what the letter says.
fn letter() -> Film {
    const SEA: i32 = 62;
    let base = stands(22.0, 73.0, 56.0);
    let draw = |on: &mut Picture, dolphin: Dolphin, waves: i32| {
        deep(on, SEA, waves, Ink::Dark);
        dolphin.draw(on);
        surface(on, SEA, waves);
    };
    let passive = film(176, |step, on| {
        let waves = step / 6;
        let eye = match step {
            24..26 | 160..162 => Eye::Shut,
            48..72 => Eye::Up,
            72..126 => Eye::Glad,
            _ => Eye::Open,
        };
        let nods = [(34, -52.0), (38, -68.0), (42, -52.0), (50, -52.0), (62, -36.0), (120, -36.0), (134, -52.0)];
        draw(on, Dolphin { eye, nod: key(&nods, step), ..base }, waves);
        let x = key(&[(0, 66.0), (30, 42.0), (140, 42.0), (170, 66.0)], step) as i32;
        let is_open = (42..138).contains(&step);
        put(on, BOTTLES[usize::from(is_open)], x, SEA - 5 + wave(x + 9, waves) / 2);
        // The cork flies, and the letter comes up and opens.
        if let Some(part) = part(step, 42, 54) {
            on.fill(44 - (12.0 * part) as i32, SEA - 4 - thrown(24.0, part) as i32, 3, 3, Ink::Dark);
        }
        let up = key(&[(46, 0.0), (64, 26.0), (122, 26.0), (138, 0.0)], step) as i32;
        match step {
            46..66 | 122..138 => put(on, FOLDED_LETTER, 48, SEA - 4 - up),
            // It beats, as what is on it does.
            66..122 => put(on, LETTER, 43, SEA - 36 - i32::from((step - 66) % 14 < 3)),
            _ => {}
        }
    });
    let active = film(56, |step, on| {
        draw(on, treads(Dolphin { eye: Eye::Glad, ..base }, step, 14), step / 6);
        for (one, x) in (0..).zip([46, 34, 52, 40]) {
            if let Some(part) = part(step, 5 * one, 5 * one + 34) {
                heart(on, x + (3.0 * (part * TAU).sin()) as i32, 46 - (34.0 * part) as i32);
            }
        }
    });
    Film { name: "Letter", per_second: 8, passive, active }
}

/// It sings to itself, and the notes go up.
fn music() -> Film {
    let base = Dolphin { eye: Eye::Shut, ..stands(26.0, 74.0, 60.0) };
    let ground = |on: &mut Picture| ground(on, LAND, 0, &[(56, 16)]);
    let notes = |on: &mut Picture, step: i32, count: i32, apart: i32| {
        for one in 0..count {
            if let Some(part) = part(step, one * apart, one * apart + 34) {
                let (thing, x) = if one % 2 == 0 { (NOTES, 47.0) } else { (NOTE, 5.0) };
                put(on, thing, (x + 4.0 * (part * TAU).sin()) as i32, (42.0 - 30.0 * part) as i32);
            }
        }
    };
    let passive = film(144, |step, on| {
        ground(on);
        // To the beat, and then it only listens.
        let beat = if step < 96 { (step as f32 * TAU / 16.0).sin() } else { 0.0 };
        let eye = if (104..136).contains(&step) { Eye::Open } else { Eye::Shut };
        Dolphin { nod: base.nod + 7.0 * beat, tail: base.tail - 12.0 * beat, eye, ..base }.draw(on);
        notes(on, step, 7, 11);
    });
    let active = film(64, |step, on| {
        ground(on);
        let sways = if step < 60 { (step as f32 * TAU / 12.0).sin() } else { 0.0 };
        let glad = Dolphin { eye: Eye::Glad, bend: base.bend + 16.0 * sways, tail: base.tail - 20.0 * sways, ..base };
        Dolphin { fin: 50.0 + 34.0 * sways, at: (26.0, 74.0 - (3.0 * sways.abs()).round()), ..glad }.draw(on);
        notes(on, step, 5, 7);
    });
    Film { name: "Music", per_second: 12, passive, active }
}

/// It dives to a chest on the ground of the sea, and somebody lives in it.
fn chest() -> Film {
    const SAND: i32 = 118;
    /// The left of the chest.
    const LEFT: i32 = 37;
    let still = Dolphin { heading: -58.0, bend: -14.0, fin: 55.0, ..Dolphin::new(25.0, 60.0, 58.0) };
    // Under 0 it is closed, and lies so many dots over the ground.
    let scene = |on: &mut Picture, dolphin: Dolphin, up: i32, arm: Option<i32>| {
        ground(on, SAND, 0, &[(9, 24)]);
        if up <= 0 {
            put(on, CHEST, LEFT, SAND - 12 + up);
        } else {
            put(on, &OPEN_CHEST[..5], LEFT, SAND - 21);
            on.fill(LEFT, SAND - 16, 24, 11, Ink::Dark);
            put(on, OCTOPUS, LEFT + 5, SAND - 6 - up);
            put(on, &OPEN_CHEST[5..], LEFT, SAND - 6);
            if let Some(arm) = arm {
                put(on, ARMS[(arm % 2) as usize], LEFT + 19, SAND - 18);
            }
        }
        dolphin.draw(on);
    };
    let passive = film(160, |step, on| {
        // From above it comes down to the lid, knocks three times, and goes back to look.
        let near = key(&[(20, 0.0), (34, 1.0), (52, 1.0), (62, 0.0)], step);
        let knocks = [37, 42, 47].iter().any(|from| (*from..from + 2).contains(&step));
        let up = match step {
            66..70 => -(step % 2),
            70..104 => key(&[(70, 2.0), (80, 12.0), (96, 12.0), (103, 2.0)], step) as i32,
            _ => -i32::from([38, 43, 48].contains(&step)),
        };
        let eye = match step {
            12..14 | 120..122 => Eye::Shut,
            74..112 => Eye::Glad,
            _ => Eye::Open,
        };
        let (x, y) = still.at;
        let knock = if knocks { 3.0 } else { 0.0 };
        let place = (x + (9.0 * near).round() + (knock / 2.0_f32).round(), y + (18.0 * near).round() + knock);
        let tail = 14.0 * ((step - 122).clamp(0, 32) as f32 * TAU / 16.0).sin();
        scene(on, Dolphin { eye, at: place, tail, ..still }, up, None);
        // One of its bubbles goes a long way.
        if let Some(part) = part(step, 124, 158) {
            bubble(on, (51.0 + 2.0 * (part * 2.0 * TAU).sin(), 92.0 - 78.0 * part), 2.5);
        }
    });
    let active = film(56, |step, on| {
        let up = key(&[(0, 0.0), (10, 12.0), (44, 12.0), (54, 0.0)], step) as i32;
        let eye = if (8..48).contains(&step) { Eye::Glad } else { Eye::Open };
        let fin = if (12..44).contains(&step) { 55.0 + 30.0 * (step as f32 * TAU / 8.0).sin() } else { 55.0 };
        scene(on, Dolphin { eye, fin, ..still }, up, (up > 10).then_some(step / 3));
    });
    Film { name: "Chest", per_second: 8, passive, active }
}

/// A tower as tall as the display lets it be, and who swims by under its light.
fn lighthouse() -> Film {
    const SEA: i32 = 102;
    const LAMP: Point = (47.0, 30.0);
    let scene = |on: &mut Picture, turn: f32, waves: i32| {
        sky_at_night(on, &LIGHTS);
        // The light goes round, and is only seen on its way to this side.
        if turn.cos() < 0.8 && turn.sin() >= -0.01 {
            let far = LAMP.0 - 90.0 * (1.0 - 0.2 * turn.sin());
            let row = LAMP.1 + 20.0 + turn.cos() * 26.0;
            on.polygon(&[LAMP, (far, row - 10.0), (far, row + 10.0)], Ink::Light);
        }
        deep(on, SEA, waves, Ink::Light);
    };
    let passive = film(144, |step, on| {
        let waves = step / 6;
        scene(on, (step % 48) as f32 / 48.0 * TAU, waves);
        let swims = step as f32 * TAU / 24.0;
        let place = (-30.0 + 0.95 * step as f32, 97.0 - 4.0 * swims.sin());
        let eye = if step % 48 < 24 { Eye::Glad } else { Eye::Open };
        let dolphin = Dolphin { heading: swims.cos() * 10.0, eye, ..Dolphin::new(place.0, place.1, 44.0) };
        Dolphin { tail: 10.0 * (2.0 * swims).sin(), ..dolphin }.draw(on);
        surface(on, SEA, waves);
        tower(on, LAMP);
        rock(on);
    });
    let active = film(32, |step, on| {
        scene(on, if step % 8 < 5 { PI } else { 0.0 }, step / 4);
        surface(on, SEA, step / 4);
        tower(on, LAMP);
        rock(on);
    });
    Film { name: "Lighthouse", per_second: 8, passive, active }
}

fn tower(on: &mut Picture, (x, y): Point) {
    const FOOT: f32 = 106.0;
    // Half as wide as it is there.
    let wide = |row: f32| 4.5 + 4.5 * (row - y) / (FOOT - y);
    let band = |on: &mut Picture, from: f32, to: f32, air: f32, ink: Ink| {
        let (above, below) = (wide(from) - air, wide(to) - air);
        on.polygon(&[(x - above, from), (x + above, from), (x + below, to), (x - below, to)], ink);
    };
    band(on, y + 7.0, FOOT, 0.0, Ink::Light);
    // The edges stay light in the dark of its bands.
    for from in [47.0, 66.0, 85.0] {
        band(on, from, from + 9.0, 1.0, Ink::Dark);
    }
    let (left, top) = (x as i32, y as i32);
    on.fill(left - 7, top + 5, 14, 2, Ink::Light);
    on.fill(left - 4, top - 4, 8, 9, Ink::Light);
    on.fill(left - 2, top - 3, 4, 7, Ink::Dark);
    on.fill(left - 1, top - 1, 2, 3, Ink::Light);
    on.polygon(&[(x - 6.0, y - 4.0), (x, y - 10.0), (x + 6.0, y - 4.0)], Ink::Light);
}

fn rock(on: &mut Picture) {
    let points = [(26, 128), (30, 116), (36, 109), (44, 105), (54, 106), (61, 111), (66, 119), (66, 128)];
    on.polygon(&points.map(|(x, y)| (x as f32, y as f32)), Ink::Light);
    for marks in
        [[(36, 116), (41, 112), (45, 117)], [(51, 113), (55, 110), (59, 115)], [(42, 125), (48, 120), (53, 126)]]
    {
        on.lines(&marks.map(|(x, y)| (x as f32, y as f32)), 1.0, Ink::Dark);
    }
}

/// A leap up before a moon that is as large as in a story.
fn moonlight() -> Film {
    const SEA: i32 = 90;
    const FLIES: i32 = 28;
    const MOON: Point = (32.0, 45.0);
    let sky = |on: &mut Picture, waves: i32| {
        sky_at_night(on, &[(4, 18), (59, 20), (6, 70), (58, 73), (3, 48), (61, 52), (12, 14), (50, 14)]);
        on.disc(MOON, 25.0, Ink::Light);
        let craters = [(20.0, 36.0, 3.5), (44.0, 56.0, 4.5), (38.0, 28.0, 2.4), (25.0, 59.0, 2.4)];
        craters.iter().for_each(|(x, y, radius)| on.ring((*x, *y), *radius));
        // What the moon leaves on the water, narrower the nearer it comes.
        for (row, wide) in [(4, 40), (7, 32), (10, 26), (14, 19), (19, 14), (25, 9), (32, 5)] {
            on.fill(32 - wide / 2 + (waves + row) % 3, SEA + row, wide, 1, Ink::Light);
        }
    };
    let goes = |on: &mut Picture, size: f32, part: f32| {
        Dolphin { eye: Eye::Glad, ..leaps_up(size, (6.0, 58.0), 146.0, 40.0, part) }.draw(on);
    };
    let drops = |on: &mut Picture, step: i32| {
        for (x, from) in [(16, 5), (48, 22)].into_iter().filter(|(_, from)| step >= *from) {
            spray(on, x, SEA, step - from, Ink::Light);
        }
    };
    let passive = film(132, |step, on| {
        let waves = step / 8;
        sky(on, waves);
        if let Some(part) = part(step, 16, 16 + FLIES) {
            goes(on, 42.0, part);
        }
        surface(on, SEA, waves);
        drops(on, step - 16);
    });
    let active = film(FLIES + 20, |step, on| {
        sky(on, step / 6);
        // Two of them, one after the other.
        for (late, size) in [(0, 42.0), (10, 30.0)] {
            if let Some(part) = part(step, late, late + FLIES) {
                goes(on, size, part);
            }
        }
        surface(on, SEA, step / 6);
        drops(on, step);
        drops(on, step - 10);
    });
    Film { name: "Moonlight", per_second: 12, passive, active }
}

/// Stars come out one by one, and there is somebody it knows among them.
fn stars() -> Film {
    const SEA: i32 = 98;
    /// Around its body: the beak, the back with the fin, the tail and the belly, as [`Dolphin::place`] has them.
    const AROUND: [(f32, f32); 12] = [
        (0.0, 0.0),
        (0.19, 0.16),
        (0.40, 0.18),
        (0.62, 0.33),
        (0.63, 0.12),
        (0.95, 0.03),
        (1.22, 0.19),
        (1.12, 0.0),
        (1.19, -0.17),
        (0.93, -0.03),
        (0.56, -0.13),
        (0.26, -0.14),
    ];
    const COUNT: i32 = AROUND.len() as i32;
    let above = Dolphin { heading: 44.0, bend: 44.0, ..Dolphin::new(34.0, 45.0, 52.0) };
    let figure = AROUND.map(|(at, up)| {
        let (x, y) = above.place(at, up);
        (x.round() as i32, y.round() as i32)
    });
    let base = Dolphin { nod: -24.0, ..stands(25.0, 107.0, 58.0) };
    let scene = |on: &mut Picture, eye: Eye, lit: i32, lines: i32, waves: i32| {
        sky_at_night(on, &[(5, 17), (24, 14), (60, 57), (4, 50), (56, 84), (48, 72), (9, 31), (8, 84)]);
        deep(on, SEA, waves, Ink::Light);
        for one in 0..lines.min(COUNT) {
            dotted(on, figure[one as usize], figure[((one + 1) % COUNT) as usize]);
        }
        for (x, y) in &figure[..lit.clamp(0, COUNT) as usize] {
            for (row, line) in (y - 1..).zip(STAR) {
                for (column, _) in (x - 1..).zip(line.bytes()).filter(|(_, letter)| *letter == b'#') {
                    on.dot(column, row, Ink::Light);
                }
            }
        }
        Dolphin { eye, ..base }.draw(on);
        surface(on, SEA, waves);
    };
    let passive = film(160, |step, on| {
        let (lit, lines) = match step {
            0..12 => (0, 0),
            12..46 => ((step - 9) / 3, 0),
            46..80 => (COUNT, (step - 43) / 3),
            80..132 => (COUNT, COUNT),
            132..142 => (COUNT, 0),
            _ => (COUNT - (step - 141), 0),
        };
        let eye = match step {
            6..8 | 110..112 => Eye::Shut,
            82..122 => Eye::Glad,
            _ => Eye::Up,
        };
        scene(on, eye, lit, lines, step / 8);
    });
    let active = film(32, |step, on| {
        // It winks.
        scene(on, Eye::Glad, COUNT, if (4..8).contains(&(step % 14)) { 0 } else { COUNT }, step / 8);
    });
    Film { name: "Stars", per_second: 8, passive, active }
}

fn dotted(on: &mut Picture, from: (i32, i32), to: (i32, i32)) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = dx.abs().max(dy.abs());
    for step in (3..steps - 2).step_by(2) {
        on.dot(from.0 + dx * step / steps, from.1 + dy * step / steps, Ink::Light);
    }
}

/// It rains only here, and nowhere else.
fn rain() -> Film {
    const SEA: i32 = 78;
    /// Where the cloud is, over its head.
    const OVER: i32 = 17;
    let base = Dolphin { eye: Eye::Cross, nod: -64.0, ..stands(27.0, 88.0, 60.0) };
    let drops = |on: &mut Picture, x: i32, step: i32| {
        for (column, row) in (0..8).flat_map(|column| (0..4).map(move |row| (column, row))) {
            let y = 24 + (row * 16 + column * 7 + step * 3).rem_euclid(64);
            if y < SEA - 3 {
                let x = (x + 2 + column * 4) as f32;
                on.line((x, y as f32), (x - 1.0, y as f32 + 3.0), 1.0, Ink::Dark);
            }
        }
    };
    let draw = |on: &mut Picture, dolphin: Dolphin, waves: i32| {
        deep(on, SEA, waves, Ink::Dark);
        dolphin.draw(on);
        surface(on, SEA, waves);
    };
    let passive = film(96, |step, on| {
        let x = OVER + (2.0 * (step as f32 * TAU / 96.0).sin()).round() as i32;
        drops(on, x, step);
        let eye = if (50..52).contains(&step) { Eye::Shut } else { Eye::Cross };
        draw(on, Dolphin { eye, ..base }, step / 8);
        put(on, CLOUD, x, 14);
    });
    // Somebody is there: for a moment the sun is, too.
    let active = film(72, |step, on| {
        let aside = key(&[(0, 0.0), (18, 48.0), (48, 48.0), (68, 0.0)], step) as i32;
        if aside > 24 {
            sun(on, (32.0, 27.0), 7.0, step / 3);
        }
        if aside < 8 {
            drops(on, OVER - aside, step);
        }
        let (eye, nod) = match aside {
            0..14 => (Eye::Cross, -64.0),
            14..40 => (Eye::Up, -44.0),
            _ => (Eye::Glad, -34.0),
        };
        draw(on, Dolphin { eye, nod, ..base }, step / 8);
        put(on, CLOUD, OVER - aside, 14);
    });
    Film { name: "Rain", per_second: 8, passive, active }
}

/// It went as far down as it goes, and wants to be left alone. A crab thinks otherwise.
fn sulk() -> Film {
    const SAND: i32 = 117;
    const SEA: i32 = 24;
    let base = Dolphin { eye: Eye::Cross, bend: 4.0, nod: -6.0, fin: 10.0, ..Dolphin::new(33.0, 108.0, 41.0) };
    let scene = |on: &mut Picture, dolphin: Dolphin, waves: i32| {
        surface(on, SEA, waves);
        deep(on, SEA, waves, Ink::Dark);
        ground(on, SAND, 0, &[]);
        dolphin.draw(on);
    };
    let grumbles = |on: &mut Picture, long: i32| {
        // As one draws a bad mood.
        for one in 0..long {
            let way = one as f32 * 0.5;
            let far = |way: f32| (15.0 + way * 1.7 + way.cos() * 8.0, 70.0 + 3.0 * (way * 0.4).sin() + way.sin() * 9.0);
            on.line(far(way), far(way + 0.5), 1.6, Ink::Dark);
        }
    };
    let passive = film(168, |step, on| {
        let eye = match step {
            52..54 | 140..142 => Eye::Shut,
            84..104 => Eye::Down,
            _ => Eye::Cross,
        };
        scene(on, Dolphin { eye, ..base }, step / 12);
        if (6..52).contains(&step) {
            grumbles(on, (2 * (step - 5)).min(38));
        }
        // It comes, looks, and goes back.
        if (62..126).contains(&step) {
            let x = key(&[(62, 66.0), (84, 51.0), (104, 51.0), (126, 66.0)], step) as i32;
            let walks = !(84..104).contains(&step);
            put(on, CRAB[usize::from(walks && step / 2 % 2 == 1)], x, SAND - 10);
        }
    });
    let active = film(64, |step, on| {
        // It turns away, for as long as three bubbles take.
        let turn = key(&[(0, 1.0), (8, -1.0), (52, -1.0), (60, 1.0)], step);
        let at = (31.5 + 1.5 * turn, base.at.1);
        scene(on, Dolphin { faces_left: turn < 0.0, width: turn.abs().max(0.2), at, ..base }, step / 12);
        for one in 0..3 {
            if let Some(part) = part(step, 12 + 9 * one, 32 + 9 * one) {
                bubble(on, (12.0 + 2.0 * (part * TAU).sin(), 98.0 - 70.0 * part), 1.6 + 0.7 * one as f32);
            }
        }
    });
    Film { name: "Sulk", per_second: 8, passive, active }
}
