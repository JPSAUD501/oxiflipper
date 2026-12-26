// SPDX-License-Identifier: GPL-3.0-only

//! The animations of the theme. Each is a small story that nobody has to read: what is said in words would need two
//! languages, and an animation has one.
//!
//! A step is a quarter of a second. Every story rests on one picture for a while, because a picture that changes costs
//! battery, and it ends as it began, because it goes round. The upper right corner stays empty for the clock.

use std::{f32::consts::PI, panic::resume_unwind};

use crate::{
    dolphin::{Dolphin, Eye},
    picture::{Ink, Picture},
    props::{
        ARMS, BALL, BOAT_MIDDLE, BOTTLES, CHEST, CLOUD, CRAB, FISH, FOLDED_LETTER, LETTER, NOTE, NOTES, OCTOPUS,
        OPEN_CHEST, PUFFED, STAR, boat as paper_boat, bubble, ground, moon, pop, put, sea, splash, wave, zs,
    },
    theme::{Animation, HEIGHT, WIDTH, film},
};

const ALL: [fn() -> Animation; 14] =
    [bubbles, ball, fish, nap, leap, boat, letter, music, chest, lighthouse, moonlight, stars, rain, sulk];

/// Each picture is thought about dot by dot, so all of them are drawn at the same time.
pub fn all() -> Vec<Animation> {
    std::thread::scope(|scope| {
        let drawn = ALL.map(|story| scope.spawn(story));
        drawn.into_iter().map(|story| story.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
    })
}

/// One value for each step, and the last one from there on.
fn at<T: Copy>(values: &[T], step: i32) -> T {
    values[(step.max(0) as usize).min(values.len() - 1)]
}

/// It keeps its place in the water: the tail goes slowly up and down, and all of it a little.
fn hovers(dolphin: Dolphin, step: i32) -> Dolphin {
    const TAIL: [f32; 8] = [0.0, 9.0, 14.0, 9.0, 0.0, -9.0, -14.0, -9.0];
    const UP: [f32; 8] = [0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0];
    let step = step.rem_euclid(8);
    let (x, y) = dolphin.at;
    Dolphin { at: (x, y - at(&UP, step)), tail: dolphin.tail + at(&TAIL, step), ..dolphin }
}

/// A part of a leap, from 0 to 1, over a sea at this row. It goes in and comes out by its beak first.
fn leaps(size: f32, from: f32, to: f32, sea: f32, height: f32, part: f32) -> Dolphin {
    let deep = size * 0.42;
    let rise = height + deep;
    let up = 4.0 * part * (1.0 - part);
    let slope = 4.0 * rise * (1.0 - 2.0 * part);
    let heading = slope.atan2(to - from).to_degrees();
    let place = (from + (to - from) * part, sea + deep - rise * up);
    Dolphin { heading, bend: 48.0, at: place, fin: 25.0, ..Dolphin::new(0.0, 0.0, size) }
}

/// It blows a bubble, looks after it, and is glad when it bursts.
fn bubbles() -> Animation {
    const SAND: i32 = 57;
    let base = Dolphin::new(44.0, 32.0, 52.0);
    let ground = |on: &mut Picture, lean| ground(on, SAND, lean, &[(12, 14), (113, 18)]);
    let passive = film(36, |step, on| {
        ground(on, 0);
        let mut dolphin = base;
        match step {
            0..6 => {}
            6 => dolphin.eye = Eye::Shut,
            7..15 => dolphin = hovers(base, step - 7),
            15..19 => {}
            19..28 => (dolphin.eye, dolphin.nod) = (Eye::Up, at(&[4.0, 8.0], step - 19)),
            28 => (dolphin.eye, dolphin.nod) = (Eye::Shut, 8.0),
            29..33 => (dolphin.eye, dolphin.nod) = (Eye::Glad, 6.0),
            _ => {}
        }
        dolphin.draw(on);
        match step {
            15..19 => {
                let radius = at(&[1.5, 2.5, 4.0, 5.5], step - 15);
                bubble(on, (67.0 + radius, 33.0), radius);
            }
            19..28 => {
                let up = step - 19;
                let aside = at(&[1.0, 3.0, 4.0, 3.0, 1.0, 0.0, 1.0, 3.0, 4.0], up);
                bubble(on, (74.0 + aside, 31.0 - 2.6 * up as f32), 6.0);
            }
            28 => pop(on, (78.0, 8.0), 5.0),
            _ => {}
        }
    });
    let active = film(16, |step, on| {
        ground(on, 0);
        let glad = Dolphin { eye: Eye::Glad, nod: 5.0, ..base };
        let dolphin = if step < 14 { hovers(glad, step) } else { base };
        dolphin.draw(on);
        for (one, radius) in [2.0, 3.0, 1.5, 3.5, 2.5, 2.0].into_iter().enumerate() {
            let age = step - one as i32 * 2;
            if (0..9).contains(&age) {
                let aside = (age as f32 * 0.9 + one as f32).sin() * 3.0;
                let spread = [2.0, 6.0, 0.0, 9.0, 4.0, 11.0][one] * (age as f32 / 6.0).min(1.0);
                bubble(on, (71.0 + aside + spread, 30.0 - 3.6 * age as f32), radius);
            }
        }
    });
    Animation { name: "Bubble", anger: [0, 9], level: [1, 30], weight: 4, per_second: 4, passive, active }
}

/// A ball that dances on its beak.
fn ball() -> Animation {
    const SEA: i32 = 57;
    let stands =
        |dip: f32| Dolphin { heading: 50.0, nod: 6.0, bend: 10.0, fin: 50.0, ..Dolphin::new(44.0, 45.0 + dip, 60.0) };
    let draw = |on: &mut Picture, dolphin: Dolphin, waves: i32, ball: Option<(i32, i32)>| {
        sea(on, SEA, waves, Ink::Dark);
        dolphin.draw_over(on, SEA as f32 + 1.0);
        if let Some((up, turn)) = ball {
            // In the air it knows nothing of how the dolphin moves.
            let (x, y) = if up == 0 { dolphin } else { stands(1.0) }.place(0.0, 0.0);
            put(on, BALL[(turn % 4) as usize], x as i32 - 5, y as i32 - 11 - up);
        }
    };
    const UP: [i32; 8] = [0, 5, 8, 10, 10, 8, 5, 0];
    const DIP: [f32; 8] = [2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let passive = film(32, |step, on| match step {
        0..16 => {
            let dolphin = Dolphin { tail: 0.0, ..stands(at(&DIP, step % 8)) };
            draw(on, dolphin, step / 2, Some((at(&UP, step % 8), step / 2)));
        }
        // It stands still, with the ball on it.
        16..20 => draw(on, Dolphin { eye: Eye::Glad, ..stands(1.0) }, 8, Some((0, 0))),
        20 => draw(on, Dolphin { nod: 10.0, ..stands(1.0) }, 9, Some((0, 0))),
        21 => draw(on, Dolphin { nod: 2.0, ..stands(1.0) }, 9, Some((0, 0))),
        _ => draw(on, stands(1.0), 10 + (step - 22) / 5, Some((0, 0))),
    });
    let active = film(20, |step, on| {
        let dolphin = stands(at(&[4.0, 5.0, -3.0, -4.0, -2.0, 0.0], step));
        let ball = match step {
            0 | 1 => Some((0, 0)),
            2..5 => Some((at(&[6, 16, 26], step - 2), step)),
            // Nobody sees it for a while.
            5..11 => None,
            11..13 => Some((at(&[24, 10], step - 11), step)),
            _ => Some((at(&[0, 4, 0], step - 13), 0)),
        };
        let eye = match step {
            2..13 => Eye::Up,
            13.. => Eye::Glad,
            _ => Eye::Open,
        };
        let dip = if step == 13 { 3.0 } else { 0.0 };
        let dolphin = Dolphin { eye, at: (dolphin.at.0, dolphin.at.1 + dip), ..dolphin };
        draw(on, dolphin, 12 + step / 2, ball);
    });
    Animation { name: "Ball", anger: [0, 4], level: [1, 30], weight: 4, per_second: 4, passive, active }
}

/// A small fish comes by, they look at each other, and it swims around the dolphin.
fn fish() -> Animation {
    const SAND: i32 = 57;
    let base = Dolphin { fin: 45.0, ..Dolphin::new(50.0, 32.0, 52.0) };
    let ground = |on: &mut Picture| ground(on, SAND, 0, &[(118, 15)]);
    // Where the fish is, and whether the dolphin is before it.
    let way: [(i32, i32); 22] = [
        (128, 24),
        (119, 25),
        (110, 27),
        (102, 28),
        (94, 29),
        (87, 29),
        (81, 30),
        (81, 30),
        (81, 30),
        (81, 30),
        (81, 30),
        (79, 24),
        (74, 16),
        (66, 9),
        (56, 4),
        (45, 2),
        (34, 2),
        (23, 3),
        (13, 6),
        (4, 10),
        (-5, 15),
        (-14, 20),
    ];
    let passive = film(40, |step, on| {
        ground(on);
        let looks = match step {
            2..12 => Dolphin { eye: if step == 9 { Eye::Shut } else { Eye::Open }, ..base },
            12..14 => Dolphin { eye: Eye::Up, nod: 6.0, ..base },
            14..17 => Dolphin { eye: Eye::Up, nod: 10.0, ..base },
            17..21 => Dolphin { eye: Eye::Up, nod: 6.0, ..base },
            24..29 => Dolphin { eye: Eye::Glad, ..base },
            _ => base,
        };
        let dolphin = if (29..37).contains(&step) { hovers(looks, step - 29) } else { looks };
        dolphin.draw(on);
        if let Some((x, y)) = way.get(step as usize) {
            let tail = if (6..11).contains(&step) { step / 2 } else { step };
            put(on, FISH[(tail % 2) as usize], *x, y - 1);
        }
    });
    // A key frightens it.
    let active = film(20, |step, on| {
        ground(on);
        let dolphin = match step {
            0..4 => base,
            4..10 => Dolphin { eye: Eye::Open, at: (47.0, 32.0), nod: 4.0, ..base },
            10..12 => Dolphin { at: (48.0, 32.0), eye: Eye::Shut, ..base },
            _ => Dolphin { eye: Eye::Glad, ..base },
        };
        dolphin.draw(on);
        match step {
            0..4 => put(on, FISH[(step % 2) as usize], at(&[116, 104, 92, 82], step), 30),
            4..12 => put(on, PUFFED, 80 + step % 2 * i32::from(step < 7), 24 - at(&[2, 1, 0, 0], step - 4)),
            12..18 => put(
                on,
                FISH[(step % 2) as usize],
                at(&[82, 78, 70, 60, 48, 34], step - 12),
                at(&[30, 22, 12, 5, 2, 1], step - 12),
            ),
            _ => {}
        }
    });
    Animation { name: "Fish", anger: [0, 9], level: [1, 30], weight: 4, per_second: 4, passive, active }
}

/// The night: everything the other way round.
fn night(on: &mut Picture, sea_row: i32, waves: i32, lights: &[(i32, i32)]) {
    on.fill(0, 0, WIDTH, HEIGHT, Ink::Dark);
    for (x, y) in lights {
        on.dot(*x, *y, Ink::Light);
    }
    sea(on, sea_row, waves, Ink::Light);
}

const LIGHTS: [(i32, i32); 9] = [(5, 6), (33, 24), (30, 3), (38, 13), (47, 5), (59, 19), (70, 8), (104, 20), (121, 24)];

/// It sleeps on the water, under the moon.
fn nap() -> Animation {
    const SEA: i32 = 49;
    let sleeps = Dolphin { eye: Eye::Shut, bend: 20.0, fin: 30.0, ..Dolphin::new(50.0, 44.0, 52.0) };
    let draw = |on: &mut Picture, dolphin: Dolphin, waves: i32| {
        night(on, SEA, waves, &LIGHTS);
        moon(on, (18.0, 13.0), 9.0, 0.0, Ink::Light);
        dolphin.draw_over(on, (SEA + 1) as f32);
    };
    let passive = film(48, |step, on| {
        let breath = step / 4 % 4;
        let down = at(&[0.0, 1.0, 1.0, 0.0], breath);
        draw(on, Dolphin { at: (50.0, 44.0 + down), ..sleeps }, step / 4);
        zs(on, (76, 30), step / 4 % 6, Ink::Light);
    });
    let active = film(16, |step, on| {
        let eye = match step {
            0..2 => Eye::Shut,
            2..5 | 7..10 => Eye::Open,
            _ => Eye::Shut,
        };
        draw(on, Dolphin { eye, ..sleeps }, 0);
        // A star falls while it looks.
        if let 5..9 = step {
            let far = (step - 5) as f32;
            let head = (90.0 + 9.0 * far, 8.0 + 6.0 * far);
            on.line((head.0 - 12.0, head.1 - 8.0), head, 1.0, Ink::Light);
        }
    });
    Animation { name: "Nap", anger: [0, 14], level: [1, 30], weight: 3, per_second: 4, passive, active }
}

/// Sunshine, a calm sea, and then a leap.
fn leap() -> Animation {
    const SEA: i32 = 50;
    let sky = |on: &mut Picture, turn: i32, waves: i32| {
        on.ring((20.0, 14.0), 7.5);
        for ray in 0..8 {
            let way = (ray as f32 + turn as f32 / 2.0) * PI / 4.0;
            let far = |far: f32| (20.0 + way.cos() * far, 14.0 + way.sin() * far);
            on.line(far(10.0), far(12.5), 1.0, Ink::Dark);
        }
        sea(on, SEA, waves, Ink::Dark);
    };
    const STEPS: i32 = 10;
    let goes = |on: &mut Picture, step: i32, turns: bool| {
        let part = step as f32 / (STEPS - 1) as f32;
        let mut dolphin = leaps(46.0, 26.0, 112.0, SEA as f32, 22.0, part);
        if turns {
            // Once around itself, backwards, at the top.
            dolphin.heading += 360.0 * ((part - 0.2) / 0.6).clamp(0.0, 1.0);
            dolphin.at.1 -= 4.0 * (PI * part).sin();
        }
        dolphin.eye = if (0.3..0.8).contains(&part) { Eye::Glad } else { Eye::Open };
        splash(on, 40, SEA, step - 1, Ink::Dark);
        splash(on, 98, SEA, step - 7, Ink::Dark);
        dolphin.draw_over(on, (SEA + 1) as f32);
    };
    let passive = film(44, |step, on| match step {
        0..14 => {
            sky(on, step / 7, step / 3);
            // A fin says that somebody is there.
            let under = at(&[12.0, 9.0, 7.0, 6.0, 5.0, 5.0, 5.0, 6.0, 7.0, 9.0, 12.0, 15.0, 20.0, 20.0], step);
            Dolphin::new(6.0 + 4.0 * step as f32, SEA as f32 + under, 46.0).draw_over(on, (SEA + 1) as f32);
        }
        14..18 => sky(on, 2, 5),
        18..31 => {
            sky(on, 2 + (step - 18) / 5, 5 + (step - 18) / 2);
            goes(on, step - 18, false);
        }
        _ => sky(on, 4 + (step - 31) / 4 % 2, 12),
    });
    let active = film(14, |step, on| {
        sky(on, 0, step / 2);
        goes(on, step, true);
    });
    Animation { name: "Leap", anger: [0, 6], level: [2, 30], weight: 4, per_second: 4, passive, active }
}

/// A boat of paper stands still, until somebody pushes it.
fn boat() -> Animation {
    const SEA: i32 = 52;
    let boat = |on: &mut Picture, x: i32, waves: i32| {
        paper_boat(on, x, SEA - 13 + wave(x + BOAT_MIDDLE, waves) / 2);
    };
    // Its beak is at the back of the boat when that is at 62.
    let pushes = |x: f32, under: f32| Dolphin { heading: 6.0, ..Dolphin::new(40.0 + x, 44.0 + under, 52.0) };
    const GOES: [i32; 12] = [2, 5, 9, 13, 18, 24, 31, 39, 47, 55, 63, 70];
    let passive = film(48, |step, on| {
        let waves = step / 3;
        sea(on, SEA, waves, Ink::Dark);
        let x = match step {
            0..14 => at(&[-28, -20, -12, -4, 4, 12, 20, 28, 36, 43, 50, 55, 59, 61], step),
            14..28 => 62,
            _ => 62 + at(&GOES, step - 28),
        };
        splash(on, 40, SEA, step - 17, Ink::Dark);
        splash(on, 46, SEA, step - 44, Ink::Dark);
        let dolphin = match step {
            16..20 => pushes(0.0, at(&[22.0, 13.0, 5.0, 0.0], step - 16)),
            20..28 => Dolphin { eye: if step == 23 { Eye::Shut } else { Eye::Open }, ..pushes(0.0, 0.0) },
            28..32 => pushes(at(&GOES, step - 28) as f32, 0.0),
            32..41 => Dolphin { eye: Eye::Glad, ..pushes(13.0, 0.0) },
            _ => pushes(13.0, at(&[6.0, 14.0, 23.0, 40.0], step - 41)),
        };
        if step >= 16 {
            dolphin.draw_over(on, (SEA + 1) as f32);
        }
        boat(on, x, waves);
    });
    let active = film(16, |step, on| {
        let gone = at(&[0, 2, 5, 9, 13, 18, 24, 31, 39, 47, 55, 63, 70], step);
        sea(on, SEA, step / 3, Ink::Dark);
        let dolphin = Dolphin { eye: Eye::Glad, ..pushes(gone.min(13) as f32, 0.0) };
        dolphin.draw_over(on, (SEA + 1) as f32);
        boat(on, 62 + gone, step / 3);
    });
    Animation { name: "Boat", anger: [0, 9], level: [4, 30], weight: 3, per_second: 4, passive, active }
}

/// A bottle with a letter in it, and what the letter says.
fn letter() -> Animation {
    const SEA: i32 = 52;
    let dolphin = Dolphin { heading: 6.0, ..Dolphin::new(44.0, 44.0, 52.0) };
    let passive = film(52, |step, on| {
        let waves = step / 3;
        sea(on, SEA, waves, Ink::Dark);
        let eye = match step {
            9 => Eye::Shut,
            19..22 => Eye::Up,
            22..40 => Eye::Glad,
            _ => Eye::Open,
        };
        let nod = if (14..16).contains(&step) { -8.0 } else { 0.0 };
        Dolphin { eye, nod, ..dolphin }.draw_over(on, (SEA + 1) as f32);
        let x = match step {
            0..12 => 128 - 5 * step,
            12..44 => 68,
            _ => 68 + 8 * (step - 43),
        };
        let y = SEA - 6 + wave(x + 9, waves) / 2;
        let is_open = (16..43).contains(&step);
        put(on, BOTTLES[usize::from(is_open)], x, y);
        match step {
            // The cork flies, and the letter comes up.
            16..19 => on.fill(70 + 3 * (step - 16), at(&[40, 35, 37], step - 16), 3, 3, Ink::Dark),
            19..21 => put(on, FOLDED_LETTER, 78, at(&[36, 28], step - 19)),
            21..40 => put(on, LETTER, 74, 20),
            40..42 => put(on, FOLDED_LETTER, 78, at(&[28, 38], step - 40)),
            _ => {}
        }
    });
    let active = film(16, |step, on| {
        sea(on, SEA, step / 3, Ink::Dark);
        Dolphin { eye: Eye::Glad, ..dolphin }.draw_over(on, (SEA + 1) as f32);
        for (one, x) in [70, 84, 77].into_iter().enumerate() {
            let age = step - 3 * one as i32;
            if (0..9).contains(&age) {
                heart(on, x + (age % 4 - 1).abs(), 38 - 4 * age);
            }
        }
    });
    Animation { name: "Letter", anger: [0, 9], level: [7, 30], weight: 3, per_second: 4, passive, active }
}

fn heart(on: &mut Picture, x: i32, y: i32) {
    put(on, &[".##.##.", "#######", "#######", ".#####.", "..###..", "...#..."], x, y);
}

/// It sings to itself.
fn music() -> Animation {
    let base = Dolphin { eye: Eye::Shut, heading: 6.0, ..Dolphin::new(50.0, 38.0, 56.0) };
    let notes = |on: &mut Picture, step: i32, count: i32| {
        for one in 0..count {
            let age = step - one * 24 / count;
            if (0..12).contains(&age) {
                let x = 78 + (one * 13) % 30 + age / 2 % 2 + age;
                put(on, if one % 2 == 0 { NOTES } else { NOTE }, x, 32 - 3 * age);
            }
        }
    };
    let passive = film(64, |step, on| {
        // Four times to the beat, and then it only listens.
        let beat = if step < 32 { at(&[0.0, 5.0, 8.0, 4.0], step / 2 % 4) } else { 0.0 };
        let eye = if (36..52).contains(&step) { Eye::Open } else { Eye::Shut };
        Dolphin { nod: beat, tail: -beat, eye, ..base }.draw(on);
        notes(on, step / 2, 3);
    });
    let active = film(20, |step, on| {
        let beat = if step < 18 { at(&[0.0, -8.0, 0.0, 8.0], step % 4) } else { 0.0 };
        let up = if step < 18 { at(&[0.0, 2.0, 3.0, 2.0], step % 4) } else { 0.0 };
        let glad = Dolphin { nod: beat, tail: beat * 2.0, fin: 40.0 + 4.0 * beat, eye: Eye::Glad, ..base };
        Dolphin { at: (50.0, 38.0 - up), ..glad }.draw(on);
        notes(on, 2 * step, 6);
    });
    Animation { name: "Music", anger: [0, 9], level: [10, 30], weight: 3, per_second: 4, passive, active }
}

/// A chest at the bottom of the sea, and somebody lives in it.
fn chest() -> Animation {
    const SAND: i32 = 58;
    let base = Dolphin { heading: -8.0, ..Dolphin::new(45.0, 32.0, 52.0) };
    // At the chest, with its beak on the lid.
    let near = |part: f32| (45.0 + 14.0 * part, 32.0 + 5.0 * part);
    let scene = |on: &mut Picture, dolphin: Dolphin, chest: Chest| {
        ground(on, SAND, 0, &[(122, 12)]);
        chest.draw(on, 84, SAND);
        dolphin.draw(on);
    };
    let passive = film(48, |step, on| {
        let mut dolphin = base;
        let chest = match step {
            0..16 => Chest::Closed(0),
            16..18 => Chest::Closed(1 - step % 2),
            18..20 => Chest::Open(2),
            20..30 => Chest::Open(at(&[4, 7, 9], step - 20)),
            30..32 => Chest::Open(at(&[5, 2], step - 30)),
            _ => Chest::Closed(0),
        };
        match step {
            4 => dolphin.eye = Eye::Shut,
            8..12 => dolphin.at = near(at(&[0.2, 0.5, 0.8, 1.0], step - 8)),
            // It knocks.
            12..16 => (dolphin.at, dolphin.nod) = (near(1.0), at(&[-10.0, 2.0, -10.0, 0.0], step - 12)),
            16..20 => dolphin.at = near(at(&[0.8, 0.5, 0.2, 0.0], step - 16)),
            22..34 => dolphin.eye = Eye::Glad,
            36..44 => dolphin = hovers(base, step - 36),
            _ => {}
        }
        scene(on, dolphin, chest);
    });
    let active = film(20, |step, on| {
        let up = at(&[0, 3, 6, 9], step).min(at(&[9, 9, 5, 0], step - 14));
        let chest = if up == 0 { Chest::Closed(0) } else { Chest::Waves(up, step) };
        let eye = if step > 4 { Eye::Glad } else { Eye::Open };
        let fin = if step > 5 { at(&[60.0, 95.0], step % 2) } else { base.fin };
        scene(on, Dolphin { eye, fin, ..base }, chest);
    });
    Animation { name: "Chest", anger: [0, 9], level: [13, 30], weight: 3, per_second: 4, passive, active }
}

enum Chest {
    /// So many dots over the ground.
    Closed(i32),
    /// The one who lives there is out by so many dots.
    Open(i32),
    /// And greets.
    Waves(i32, i32),
}

impl Chest {
    fn draw(&self, on: &mut Picture, x: i32, ground: i32) {
        let (up, arm) = match self {
            Self::Closed(up) => return put(on, CHEST, x, ground - 12 - up),
            Self::Open(up) => (*up, None),
            Self::Waves(up, step) => (*up, Some(ARMS[(step % 2) as usize])),
        };
        // The lid is behind it, and the chest before it.
        put(on, &OPEN_CHEST[..5], x, ground - 21);
        on.fill(x, ground - 16, 24, 11, Ink::Dark);
        put(on, OCTOPUS, x + 5, ground - 6 - up);
        put(on, &OPEN_CHEST[5..], x, ground - 6);
        if let Some(arm) = arm {
            put(on, arm, x + 19, ground - 15);
        }
    }
}

/// A light that shows the way, and who knows it already.
fn lighthouse() -> Animation {
    const SEA: i32 = 52;
    const LAMP: (f32, f32) = (104.0, 21.0);
    let passive = film(48, |step, on| {
        night(on, SEA, step / 3, &LIGHTS[..7]);
        // The light goes round, and is only seen on its way to this side.
        let turn = (step % 24) as f32 / 24.0 * 2.0 * PI;
        if turn.cos() < 0.75 && turn.sin() >= -0.01 {
            let reach = 150.0 * (1.0 - 0.2 * turn.sin());
            let tilt = turn.cos() * 26.0;
            let points = [LAMP, (LAMP.0 - reach, LAMP.1 + tilt - 9.0), (LAMP.0 - reach, LAMP.1 + tilt + 9.0)];
            on.polygon(&points, Ink::Light);
        }
        tower(on);
        let x = -30.0 + 3.6 * step as f32;
        let up = (step as f32 * 0.55).sin() * 2.0;
        let dolphin = Dolphin {
            heading: (step as f32 * 0.55).cos() * 9.0,
            eye: if step % 24 < 12 { Eye::Glad } else { Eye::Open },
            ..Dolphin::new(x, 46.0 - up, 44.0)
        };
        if x < 98.0 {
            dolphin.draw_over(on, (SEA + 1) as f32);
        }
        rock(on);
    });
    let active = film(12, |step, on| {
        night(on, SEA, step, &LIGHTS[..7]);
        if step % 4 < 2 {
            on.polygon(&[LAMP, (-10.0, 4.0), (-10.0, 48.0)], Ink::Light);
        }
        tower(on);
        rock(on);
    });
    Animation { name: "Lighthouse", anger: [0, 9], level: [16, 30], weight: 3, per_second: 4, passive, active }
}

fn tower(on: &mut Picture) {
    on.polygon(&[(99.0, 28.0), (109.0, 28.0), (112.0, 54.0), (96.0, 54.0)], Ink::Light);
    on.polygon(&[(98.0, 34.0), (110.0, 34.0), (111.0, 40.0), (97.0, 40.0)], Ink::Dark);
    on.polygon(&[(97.0, 46.0), (111.0, 46.0), (112.0, 51.0), (96.0, 51.0)], Ink::Dark);
    on.fill(97, 26, 14, 2, Ink::Light);
    on.fill(100, 18, 8, 8, Ink::Light);
    on.fill(102, 19, 4, 6, Ink::Dark);
    on.fill(103, 20, 2, 3, Ink::Light);
    on.polygon(&[(98.0, 18.0), (104.0, 12.0), (110.0, 18.0)], Ink::Light);
}

fn rock(on: &mut Picture) {
    let points = [(84.0, 64.0), (88.0, 56.0), (94.0, 53.0), (102.0, 51.0), (112.0, 52.0), (119.0, 56.0), (124.0, 64.0)];
    on.polygon(&points, Ink::Light);
    on.lines(&[(93.0, 58.0), (97.0, 56.0), (100.0, 59.0)], 1.0, Ink::Dark);
    on.lines(&[(108.0, 60.0), (112.0, 57.0), (115.0, 59.0)], 1.0, Ink::Dark);
}

/// A leap before a moon that is as large as in a story.
fn moonlight() -> Animation {
    const SEA: i32 = 52;
    const STEPS: i32 = 11;
    let sky = |on: &mut Picture, waves: i32| {
        night(on, SEA, waves, &LIGHTS[..5]);
        on.disc((64.0, 30.0), 23.0, Ink::Light);
        for (x, y, radius) in [(52.0, 22.0, 3.0), (75.0, 38.0, 4.0), (70.0, 16.0, 2.0), (56.0, 41.0, 1.6)] {
            on.ring((x, y), radius);
        }
        on.fill(0, SEA, WIDTH, HEIGHT - SEA, Ink::Dark);
        sea(on, SEA, waves, Ink::Light);
        // What the moon leaves on the water.
        for (row, wide) in [(3, 34), (6, 26), (9, 16), (11, 9)] {
            on.fill(64 - wide / 2 + (waves + row) % 3, SEA + row, wide, 1, Ink::Light);
        }
    };
    let passive = film(44, |step, on| {
        let waves = if step < 20 { step / 3 } else { 6 + (step - 20) / 8 };
        sky(on, waves);
        if (4..4 + STEPS).contains(&step) {
            let part = (step - 4) as f32 / (STEPS - 1) as f32;
            let mut dolphin = leaps(42.0, 22.0, 106.0, SEA as f32, 26.0, part);
            dolphin.eye = Eye::Glad;
            dolphin.draw_over(on, SEA as f32);
        }
        splash(on, 34, SEA, step - 5, Ink::Light);
        splash(on, 95, SEA, step - 12, Ink::Light);
    });
    let active = film(STEPS + 5, |step, on| {
        sky(on, step / 3);
        // Two of them, one after the other.
        for late in [0, 4] {
            let part = (step - late) as f32 / (STEPS - 1) as f32;
            if (0.0..=1.0).contains(&part) {
                let size = if late == 0 { 42.0 } else { 30.0 };
                let mut dolphin = leaps(size, 22.0, 106.0, SEA as f32, 26.0, part);
                dolphin.eye = Eye::Glad;
                dolphin.draw_over(on, SEA as f32);
            }
        }
    });
    Animation { name: "Moonlight", anger: [0, 6], level: [20, 30], weight: 3, per_second: 4, passive, active }
}

/// Stars come out one by one, and there is somebody it knows among them.
fn stars() -> Animation {
    const SEA: i32 = 54;
    // The way around a dolphin that leaps: its beak, its back with the fin, its tail, and its belly.
    const FIGURE: [(i32, i32); 12] = [
        (102, 35),
        (92, 24),
        (80, 18),
        (68, 8),
        (68, 19),
        (54, 25),
        (40, 21),
        (47, 29),
        (45, 39),
        (56, 31),
        (70, 29),
        (86, 33),
    ];
    let base = Dolphin { heading: 38.0, eye: Eye::Up, nod: 12.0, ..Dolphin::new(17.0, 52.0, 48.0) };
    let scene = |on: &mut Picture, eye: Eye, lit: i32, lines: i32, waves: i32| {
        night(on, SEA, waves, &[(7, 12), (18, 5), (26, 17), (112, 24), (114, 42), (122, 33), (76, 45)]);
        for (one, ends) in FIGURE.windows(2).enumerate() {
            if (one as i32) < lines {
                dotted(on, ends[0], ends[1]);
            }
        }
        if lines >= 12 {
            dotted(on, FIGURE[11], FIGURE[0]);
        }
        for (x, y) in &FIGURE[..lit.clamp(0, 12) as usize] {
            for (row, line) in (y - 1..).zip(STAR) {
                for (column, _) in (x - 1..).zip(line.bytes()).filter(|(_, letter)| *letter == b'#') {
                    on.dot(column, row, Ink::Light);
                }
            }
        }
        Dolphin { eye, ..base }.draw_over(on, (SEA + 1) as f32);
    };
    let passive = film(52, |step, on| {
        let (lit, lines) = match step {
            0..6 => (0, 0),
            6..18 => (step - 5, 0),
            18..30 => (12, step - 17),
            30..46 => (12, 12),
            46..49 => (12, 0),
            _ => (at(&[7, 3, 0], step - 49), 0),
        };
        let eye = match step {
            3 => Eye::Shut,
            30..40 => Eye::Glad,
            _ => Eye::Up,
        };
        scene(on, eye, lit, lines, step / 4);
    });
    let active = film(12, |step, on| {
        // It winks.
        let is_there = step % 4 != 1;
        scene(on, Eye::Glad, 12, if is_there { 12 } else { 0 }, step / 4);
    });
    Animation { name: "Stars", anger: [0, 6], level: [25, 30], weight: 4, per_second: 4, passive, active }
}

fn dotted(on: &mut Picture, from: (i32, i32), to: (i32, i32)) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = dx.abs().max(dy.abs());
    // Two dots and a gap: one alone would be lost when the device is upright.
    for step in (3..steps - 2).filter(|step| step % 3 != 2) {
        on.dot(from.0 + dx * step / steps, from.1 + dy * step / steps, Ink::Light);
    }
}

/// It rains only here, and nowhere else.
fn rain() -> Animation {
    const SEA: i32 = 50;
    let base = Dolphin { eye: Eye::Cross, heading: 7.0, nod: -8.0, ..Dolphin::new(44.0, 43.0, 52.0) };
    let drops = |on: &mut Picture, x: i32, step: i32| {
        for (column, row) in (0..8).flat_map(|column| (0..3).map(move |row| (column, row))) {
            let y = 15 + (row * 12 + column * 5 + step * 4).rem_euclid(36);
            if y < SEA - 2 {
                on.line(((x + 2 + column * 4) as f32, y as f32), ((x + 1 + column * 4) as f32, y as f32 + 2.0), 1.0, {
                    Ink::Dark
                });
            }
        }
    };
    let passive = film(40, |step, on| {
        sea(on, SEA, step / 4, Ink::Dark);
        let x = 34 + at(&[0, 1, 2, 1], step / 5 % 4);
        // Every other step, so that it rains and does not flicker.
        drops(on, x, step / 2);
        let eye = if step == 22 { Eye::Shut } else { Eye::Cross };
        Dolphin { eye, ..base }.draw_over(on, (SEA + 1) as f32);
        put(on, CLOUD, x, 4);
    });
    // Somebody is there: for a moment the sun is, too.
    let active = film(20, |step, on| {
        let aside = at(&[0, 4, 10, 18, 28, 38, 46], step).min(at(&[46, 46, 38, 28, 18, 10, 4, 0], step - 12));
        sea(on, SEA, step / 4, Ink::Dark);
        if aside > 20 {
            on.ring((48.0, 10.0), 6.5);
            for ray in 0..5 {
                let way = (0.5 + ray as f32) * PI / 5.0;
                let far = |far: f32| (48.0 + way.cos() * far, 10.0 + way.sin() * far);
                on.line(far(9.0), far(12.0), 1.0, Ink::Dark);
            }
        }
        if aside < 6 {
            drops(on, 34 - aside, step / 2);
        }
        let (eye, nod) = match aside {
            0..20 => (Eye::Cross, -8.0),
            20..40 => (Eye::Up, 4.0),
            _ => (Eye::Glad, 4.0),
        };
        Dolphin { eye, nod, ..base }.draw_over(on, (SEA + 1) as f32);
        put(on, CLOUD, 34 - aside, 4);
    });
    Animation { name: "Rain", anger: [8, 14], level: [1, 30], weight: 4, per_second: 4, passive, active }
}

/// It lies on the ground and wants to be left alone. A crab thinks otherwise.
fn sulk() -> Animation {
    const SAND: i32 = 56;
    let base = Dolphin { eye: Eye::Cross, bend: 4.0, nod: -6.0, fin: 10.0, ..Dolphin::new(45.0, 46.0, 52.0) };
    let scene = |on: &mut Picture, dolphin: Dolphin| {
        ground(on, SAND, 0, &[]);
        dolphin.draw(on);
    };
    let grumbles = |on: &mut Picture, step: i32| {
        // As one draws a bad mood.
        for one in 0..step {
            let way = one as f32 * 0.7;
            let far = |way: f32| (72.0 + way * 1.1 + way.cos() * 4.0, 23.0 + way.sin() * 4.0);
            on.line(far(way), far(way + 0.7), 1.4, Ink::Dark);
        }
    };
    let passive = film(52, |step, on| {
        let mut dolphin = base;
        match step {
            20 | 44 => dolphin.eye = Eye::Shut,
            28..34 => dolphin.eye = Eye::Down,
            _ => {}
        }
        scene(on, dolphin);
        match step {
            6..18 => grumbles(on, at(&[4, 9, 14, 18], step - 6)),
            // It comes, looks, and goes back.
            22..28 => put(on, CRAB[(step % 2) as usize], 128 - 6 * (step - 21), SAND - 9),
            28..34 => put(on, CRAB[0], 92, SAND - 9),
            34..41 => put(on, CRAB[(step % 2) as usize], 92 + 6 * (step - 33), SAND - 9),
            _ => {}
        }
    });
    let active = film(17, |step, on| {
        // It turns away.
        let turned = Dolphin { faces_left: true, ..base };
        let dolphin = match step {
            0 | 15 => Dolphin { width: 0.7, ..base },
            1 | 14 => Dolphin { width: 0.3, ..base },
            2 | 13 => Dolphin { width: 0.3, ..turned },
            3 | 12 => Dolphin { width: 0.7, ..turned },
            4..12 => turned,
            _ => base,
        };
        scene(on, dolphin);
        if (5..12).contains(&step) {
            let age = step - 5;
            bubble(on, (16.0 - (age % 2) as f32, 38.0 - 4.0 * age as f32), 2.5);
        }
    });
    Animation { name: "Sulk", anger: [10, 14], level: [1, 30], weight: 4, per_second: 4, passive, active }
}
