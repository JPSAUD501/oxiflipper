// SPDX-License-Identifier: GPL-3.0-only

//! What happens when it gets dark. The night comes and goes within each of them, so that they meet the others by day.

use crate::{
    dolphin::{Dolphin, Eye},
    motion::{curve, eased, part, path, poses},
    picture::{Ink, Picture, Point},
    stage::{HOME, Light, SEA, Water, bubble, comes_up, dives, drips, leaps, night, sky, snores},
    things::{burst, crescent, lighthouse},
};

use super::{DARK, HAPPY, Part, Story, at, bump, greeting};

pub const ALL: [Story; 5] = [
    Story {
        name: "Nap",
        anger: [0, 14],
        level: [1, 30],
        weight: 3,
        per_second: 8,
        passive: Part { seconds: 20, draw: sleeps },
        active: Part { seconds: 5, draw: dozes },
    },
    Story {
        name: "Lighthouse",
        anger: HAPPY,
        level: [16, 30],
        weight: 3,
        per_second: 8,
        passive: Part { seconds: 18, draw: passes_tower },
        active: Part { seconds: 5, draw: light_goes_round },
    },
    Story {
        name: "Moonlight",
        anger: [0, 6],
        level: [20, 30],
        weight: 3,
        per_second: 8,
        passive: Part { seconds: 17, draw: moon_rises },
        active: Part { seconds: 6, draw: two_leap },
    },
    Story {
        name: "Stars",
        anger: [0, 6],
        level: [25, 30],
        weight: 4,
        per_second: 8,
        passive: Part { seconds: 18, draw: stars_live },
        active: Part { seconds: 5, draw: stars_fall },
    },
    Story {
        name: "Fireworks",
        anger: [0, 6],
        level: [27, 30],
        weight: 4,
        per_second: 8,
        passive: Part { seconds: 18, draw: fireworks },
        active: Part { seconds: 5, draw: three_more },
    },
];

const LIT: Dolphin = Dolphin { is_moonlit: true, ..HOME };

/// One that falls, from its first place to its last.
pub fn shooting_star(on: &mut Picture, from: Point, to: Point, age: f32) {
    if !(0.0..0.9).contains(&age) {
        return;
    }
    let place = |part: f32| (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
    let (head, tail) = (part(0.0, 0.6, age), part(0.2, 0.9, age));
    on.line(place(tail), place(head), 1.0, Ink::Light);
    if age < 0.6 {
        on.disc(place(head), 1.3, Ink::Light);
    }
}

/// It tries to stay awake.
fn sleeps(on: &mut Picture, time: f32) {
    let water = Water::new(time, 20.0);
    let rests = |eye: Eye| Dolphin { eye, nod: -2.0, bend: 20.0, fin: 26.0, ..at(73.0, 46.0, 5.0) };
    let keys = [
        (0.8, HOME),
        (1.3, Dolphin { eye: Eye::Tired, ..HOME }),
        (2.0, Dolphin { eye: Eye::Shut, nod: -2.0, ..at(73.0, 45.5, 5.0) }),
        (2.3, Dolphin { eye: Eye::Open, nod: 10.0, ..HOME }),
        (3.1, Dolphin { eye: Eye::Tired, nod: 8.0, ..HOME }),
        (4.0, rests(Eye::Shut)),
        (9.6, rests(Eye::Shut)),
        (9.9, rests(Eye::Up)),
        (11.2, rests(Eye::Tired)),
        (11.6, rests(Eye::Shut)),
        (16.4, rests(Eye::Shut)),
        (16.7, rests(Eye::Tired)),
        // It stretches, and yawns.
        (17.0, Dolphin { eye: Eye::Shut, nod: 10.0, bend: 4.0, ..at(73.0, 45.5, 9.0) }),
        (17.5, Dolphin { eye: Eye::Shut, nod: 14.0, bend: -4.0, tail: -14.0, mouth: 26.0, ..at(72.0, 44.0, 13.0) }),
        (17.9, Dolphin { eye: Eye::Shut, nod: 14.0, bend: -4.0, tail: -14.0, mouth: 26.0, ..at(72.0, 44.0, 13.0) }),
        (18.4, HOME),
    ];
    let mut dolphin = Dolphin { is_moonlit: true, ..poses(&keys, time) };
    if (4.0..16.4).contains(&time) {
        // As long as it sleeps, it breathes.
        dolphin.at.1 += ((time - 4.0) * std::f32::consts::TAU / 3.1).sin().max(-0.6) * 1.4;
    }
    night(on, time, [1.4, 4.2, 14.4, 16.6], |on, light| {
        let mut water = water;
        sky(on, light, time);
        if light == Light::Night {
            crescent(on, (22.0, 15.0), 10.0, Ink::Light);
            shooting_star(on, (84.0, 2.0), (34.0, 24.0), time - 9.4);
        }
        water.show(on, dolphin);
        for from in [4.6, 6.0, 7.4, 11.9, 13.3, 14.7] {
            snores(on, (92.0, 28.0), time - from, light.ink());
        }
        water.draw(on, light);
    });
}

/// By day one should not do that.
fn dozes(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let keys = [
        (0.0, HOME),
        (0.3, Dolphin { eye: Eye::Tired, ..HOME }),
        (0.8, Dolphin { eye: Eye::Shut, nod: 0.0, ..at(73.0, 45.5, 3.0) }),
        (1.9, Dolphin { eye: Eye::Shut, nod: -4.0, ..at(74.0, 47.5, -8.0) }),
        (2.5, Dolphin { eye: Eye::Shut, nod: -4.0, ..at(74.0, 47.5, -8.0) }),
        (2.75, Dolphin { eye: Eye::Wide, nod: 16.0, tail: -12.0, ..at(71.0, 41.0, 19.0) }),
        (3.2, Dolphin { eye: Eye::Back, ..HOME }),
        (3.7, Dolphin { eye: Eye::Open, ..HOME }),
        (4.0, Dolphin { eye: Eye::Glad, ..HOME }),
        (4.7, HOME),
    ];
    water.show(on, poses(&keys, time));
    if time < 1.8 {
        snores(on, (92.0, 28.0), time - 0.8, DARK);
    }
    for (one, x) in [100.0, 105.0, 97.0, 103.0].into_iter().enumerate() {
        let age = (time - 1.7 - 0.2 * one as f32) * 2.0;
        if (0.0..1.0).contains(&age) {
            bubble(on, (x, SEA as f32 + 1.0 - 5.0 * age), 1.2 + 1.2 * age);
        }
    }
    water.splash(on, 101.0, time - 2.55, 0.8, DARK);
    water.draw(on, Light::Day);
}

/// How the light of the tower goes round, by the part of its turn. It is seen while it shines to this side.
pub fn turning(turn: f32) -> Option<(f32, f32)> {
    let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
    (sin > 0.0 && (0.0..1.0).contains(&turn)).then_some((8.0 - 60.0 * cos, 5.0 + 11.0 * sin))
}

/// A light that shows the way finds somebody who knows it.
fn passes_tower(on: &mut Picture, time: f32) {
    let water = Water::new(time, 18.0);
    let x = curve(&[(1.2, 154.0), (4.2, 114.0), (13.2, 114.0), (16.6, -30.0)], time);
    let swims = eased(1.2, 1.8, time) * (1.0 - eased(3.8, 4.4, time))
        + eased(12.8, 13.4, time) * (1.0 - eased(16.2, 16.8, time));
    let flight = |part: f32| Dolphin { eye: Eye::Glad, ..leaps(48.0, 22.0, 92.0, 26.0, part) };
    let dolphin = match time {
        ..6.4 => {
            let eye = match time {
                2.4..3.2 => Eye::Wide,
                4.6..5.5 => Eye::Shut,
                5.5..6.1 => Eye::Glad,
                _ => Eye::Open,
            };
            Dolphin { eye, ..LIT }
        }
        6.4..8.0 => dives(time - 6.4),
        8.2..9.6 => flight(part(8.2, 9.6, time)),
        8.0..9.8 => at(0.0, 200.0, 0.0),
        _ => {
            let fin = if (11.4..13.0).contains(&time) { greeting(time) } else { HOME.fin };
            let eye = if time < 16.4 { Eye::Glad } else { Eye::Open };
            let home = comes_up(time - 9.8);
            Dolphin { eye, fin: if time > 11.2 { fin } else { home.fin }, ..home }
        }
    };
    let dolphin = Dolphin { is_moonlit: true, ..dolphin }.swims(time, 1.25, 12.0 * swims);
    // Twice it goes round. The second time it stops, and in the end it winks.
    let beam = match time {
        4.2..5.9 => turning(0.5 * part(4.2, 5.9, time)),
        7.4..8.2 => Some((68.0 - 60.0 * eased(7.4, 8.2, time), 9.0 + 9.0 * part(7.4, 8.2, time))),
        8.2..9.7 => Some((8.0, 18.0)),
        9.7..10.3 => Some((8.0 - 60.0 * eased(9.7, 10.3, time), 18.0 - 13.0 * part(9.7, 10.3, time))),
        11.2..11.45 | 11.8..12.05 | 12.4..12.65 => Some((26.0, 12.0)),
        _ => None,
    };
    night(on, time, [0.8, 2.8, 14.4, 16.8], |on, light| {
        let mut water = water;
        sky(on, light, time);
        if (-28.0..152.0).contains(&x) {
            lighthouse(on, x, light, beam.filter(|_| light == Light::Night));
        }
        water.show(on, dolphin);
        let ink = light.ink();
        drips(on, flight, part(8.2, 9.6, time), 1.4, ink);
        for (x, from, force) in [(103.0, 7.35, 0.8), (34.0, 8.35, 0.9), (86.0, 9.3, 1.0)] {
            water.splash(on, x, time - from, force, ink);
        }
        if time > 9.8 {
            water.rise_splash(on, time - 9.8, light);
        }
        water.draw(on, light);
    });
}

fn light_goes_round(on: &mut Picture, time: f32) {
    let water = Water::new(time, 5.0);
    let eye = match time {
        0.9..1.5 => Eye::Shut,
        1.5..2.5 => Eye::Wide,
        2.5..4.6 => Eye::Glad,
        _ => Eye::Open,
    };
    let beam = match time {
        0.7..2.0 => turning(0.5 * part(0.7, 2.0, time)),
        2.6..2.85 | 3.2..3.45 => Some((26.0, 12.0)),
        _ => None,
    };
    let fin = if (2.8..4.0).contains(&time) { greeting(time) } else { HOME.fin };
    night(on, time, [0.0, 0.8, 4.1, 4.9], |on, light| {
        let mut water = water;
        sky(on, light, time);
        if light == Light::Night {
            lighthouse(on, 114.0, light, beam);
        }
        water.show(on, Dolphin { eye, fin, ..LIT });
        water.draw(on, light);
    });
}

/// A moon as large as in a tale. It swims with its middle at this row.
fn large_moon(on: &mut Picture, row: f32) {
    let middle = (64.0, row.round());
    on.disc(middle, 22.0, Ink::Light);
    for (x, y, radius) in [(-11.0, -8.0, 3.0), (10.0, 8.0, 4.0), (6.0, -13.0, 2.0), (-8.0, 11.0, 1.6)] {
        on.ring((middle.0 + x, middle.1 + y), radius, DARK);
    }
}

/// And what it leaves on the water.
fn moonlight(on: &mut Picture, row: f32, water: &Water) {
    let much = ((70.0 - row) / 40.0).clamp(0.0, 1.0);
    for (line, wide) in [(6, 34.0), (9, 26.0), (12, 16.0), (15, 9.0)] {
        let wide = (wide * much) as i32;
        let shift = (water.surface(line) - SEA) % 3;
        on.fill(64 - wide / 2 + shift, SEA + line, wide, 1, Ink::Light);
    }
}

/// It dives, and comes back when the stage is ready.
fn moon_rises(on: &mut Picture, time: f32) {
    let water = Water::new(time, 17.0);
    let row = curve(&[(3.0, 76.0), (6.0, 28.0), (11.2, 28.0), (13.4, 76.0)], time);
    night(on, time, [0.8, 2.6, 13.4, 15.6], |on, light| {
        let mut water = water;
        sky(on, light, time);
        if light == Light::Night && row < 74.0 {
            large_moon(on, row);
        }
        let (there, back) = (part(6.8, 8.4, time), part(9.2, 10.8, time));
        let goes = |part: f32| Dolphin { eye: Eye::Glad, is_moonlit: true, ..leaps(50.0, 18.0, 110.0, 28.0, part) };
        // And back, once around itself.
        let returns = |part: f32| {
            let leap = goes(part);
            let heading = leap.heading + 360.0 * eased(0.2, 0.82, part);
            Dolphin { at: (128.0 - leap.at.0, leap.at.1), heading, faces_left: true, ..leap }
        };
        let dolphin = match time {
            ..2.0 => Some(LIT),
            2.0..3.6 => Some(Dolphin { is_moonlit: true, ..dives(time - 2.0) }),
            6.8..8.4 => Some(goes(there)),
            9.2..10.8 => Some(returns(back)),
            12.4.. => {
                let eye = if time < 16.0 { Eye::Glad } else { Eye::Open };
                Some(Dolphin { eye, is_moonlit: true, ..comes_up(time - 12.4) })
            }
            _ => None,
        };
        if let Some(dolphin) = dolphin {
            water.show(on, dolphin);
        }
        drips(on, goes, there, 1.6, light.ink());
        drips(on, returns, back, 1.6, light.ink());
        water.rise_splash(on, time - 12.4, light);
        water.dive_splash(on, time - 2.0, light);
        for (x, from) in [(30.0, 7.0), (98.0, 8.05), (98.0, 9.4), (30.0, 10.45)] {
            water.splash(on, x, time - from, 0.9, light.ink());
        }
        water.draw(on, light);
        if light == Light::Night {
            moonlight(on, row, &water);
        }
    });
}

/// It is not alone.
fn two_leap(on: &mut Picture, time: f32) {
    let water = Water::new(time, 6.0);
    night(on, time, [0.0, 0.9, 4.9, 5.8], |on, light| {
        let mut water = water;
        sky(on, light, time);
        if light == Light::Night {
            large_moon(on, 28.0);
        }
        for (size, from, height) in [(34.0, 2.45, 22.0), (48.0, 1.9, 27.0)] {
            let way = part(from, from + 1.45, time);
            let flight =
                |part: f32| Dolphin { eye: Eye::Glad, is_moonlit: true, ..leaps(size, 18.0, 108.0, height, part) };
            if way > 0.0 && way < 1.0 {
                water.show(on, flight(way));
            }
            drips(on, flight, way, 1.45, light.ink());
            water.splash(on, 30.0, time - from - 0.2, size / 54.0, light.ink());
            water.splash(on, 96.0, time - from - 1.2, size / 54.0, light.ink());
        }
        let eye = if time < 5.6 { Eye::Glad } else { Eye::Open };
        let dolphin = match time {
            ..1.8 => Some(dives(time - 0.2)),
            4.1.. => Some(Dolphin { eye, ..comes_up(time - 4.1) }),
            _ => None,
        };
        if let Some(dolphin) = dolphin {
            water.show(on, Dolphin { is_moonlit: true, ..dolphin });
        }
        water.rise_splash(on, time - 4.1, light);
        water.dive_splash(on, time - 0.2, light);
        water.draw(on, light);
        if light == Light::Night {
            moonlight(on, 28.0, &water);
        }
    });
}

/// The places on a dolphin where its stars are, as [`Dolphin::place`] has them.
const FIGURE: [(f32, f32); 12] = [
    (0.0, 0.0),
    (0.18, 0.15),
    (0.36, 0.17),
    (0.62, 0.32),
    (0.62, 0.12),
    (0.94, 0.03),
    (1.20, 0.18),
    (1.11, 0.0),
    (1.18, -0.17),
    (0.92, -0.04),
    (0.58, -0.14),
    (0.30, -0.15),
];

fn dotted(on: &mut Picture, from: Point, to: Point, part: f32) {
    let steps = (to.0 - from.0).abs().max((to.1 - from.1).abs()).round() as i32;
    // Two dots and a gap: one alone would be lost when the device is upright.
    for step in (2..(steps as f32 * part) as i32 - 1).filter(|step| step % 3 != 1) {
        let far = step as f32 / steps as f32;
        let place = (from.0 + (to.0 - from.0) * far, from.1 + (to.1 - from.1) * far);
        on.dot(place.0 as i32, place.1 as i32, Ink::Light);
    }
}

/// So many of its stars, and so many of the lines between them.
pub fn figure(on: &mut Picture, dolphin: Dolphin, stars: f32, lines: f32, has_eye: bool) {
    let points = FIGURE.map(|(at, up)| dolphin.place(at, up)).map(|(x, y)| (x.round(), y.round()));
    for (one, from) in points.iter().enumerate() {
        dotted(on, *from, points[(one + 1) % points.len()], (lines - one as f32).clamp(0.0, 1.0));
    }
    for (one, (x, y)) in points.iter().enumerate() {
        let age = stars - one as f32;
        if age > 0.0 {
            // It flares up when it comes, and is small afterwards.
            let size = if age < 0.8 { 2 } else { 1 };
            on.fill(*x as i32 - size, *y as i32, 2 * size + 1, 1, Ink::Light);
            on.fill(*x as i32, *y as i32 - size, 1, 2 * size + 1, Ink::Light);
        }
    }
    if has_eye {
        let (x, y) = dolphin.place(0.22, 0.08);
        on.fill(x as i32, y as i32, 2, 2, Ink::Light);
    }
}

/// There is somebody it knows among them, and for once that one comes down.
fn stars_live(on: &mut Picture, time: f32) {
    let water = Water::new(time, 18.0);
    let far =
        |x: f32, y: f32, heading: f32| Dolphin { bend: 20.0, ..Dolphin { at: (x, y), heading, size: 42.0, ..HOME } };
    let keys = [
        (8.2, far(38.0, 17.0, 6.0)),
        (9.0, far(38.0, 19.0, 0.0)),
        (9.8, far(40.0, 14.0, 12.0)),
        (10.6, Dolphin { bend: 34.0, ..far(52.0, 13.0, 8.0) }),
        (11.4, Dolphin { bend: 44.0, ..far(84.0, 17.0, -16.0) }),
        (12.1, Dolphin { bend: 48.0, ..far(106.0, 38.0, -52.0) }),
        (12.7, Dolphin { bend: 30.0, ..far(114.0, 74.0, -72.0) }),
    ];
    let swims = eased(8.2, 8.8, time) * (1.0 - eased(11.0, 11.6, time));
    let star = poses(&keys, time).swims(time, 1.25, 16.0 * swims);
    let eye = match time {
        2.6..6.2 => Eye::Up,
        6.2..8.4 => Eye::Up,
        8.4..9.4 => Eye::Wide,
        9.4..11.2 => Eye::Up,
        11.2..12.2 => Eye::Open,
        12.2..12.9 => Eye::Down,
        12.9..16.6 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(2.4, 0.0), (3.2, 10.0), (10.8, 10.0), (12.0, -4.0), (13.0, 0.0)], time);
    night(on, time, [0.8, 2.6, 14.6, 16.8], |on, light| {
        let mut water = water;
        if light == Light::Night {
            on.fill(0, 0, on.width, on.height, DARK);
            for (x, y) in [(4, 36), (70, 4), (84, 14), (116, 20), (122, 34), (108, 44), (6, 5)] {
                on.dot(x, y, Ink::Light);
            }
            // The last thing it does is wink.
            let is_there = !(8.0..8.2).contains(&time);
            if time < 12.7 {
                let lines = if is_there { (time - 5.9) * 5.6 } else { 0.0 };
                figure(on, star, (time - 2.8) * 4.2, lines, time > 8.2);
            }
        }
        water.show(on, Dolphin { eye, nod: HOME.nod + nod, ..LIT });
        water.splash(on, 113.0, time - 12.3, 1.2, light.ink());
        water.splash(on, 110.0, time - 12.5, 0.9, light.ink());
        water.draw(on, light);
        if light == Light::Night {
            // It still shines where it went in, and that goes out from there.
            for one in 0..14 {
                let age = time - 12.6 - 0.05 * one as f32;
                if (0.0..1.7).contains(&age) {
                    let x = 113 + ((one % 2 * 2 - 1) as f32 * age * (8.0 + 5.0 * (one % 5) as f32)) as i32;
                    let y = SEA + 4 + one * 5 % 9;
                    on.dot(x, y, Ink::Light);
                    if age < 0.8 {
                        on.dot(x + 1, y, Ink::Light);
                    }
                }
            }
        }
    });
}

fn stars_fall(on: &mut Picture, time: f32) {
    let water = Water::new(time, 5.0);
    let eye = match time {
        0.7..3.0 => Eye::Up,
        3.0..3.4 => Eye::Shut,
        3.4..4.6 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(0.4, 0.0), (0.9, 8.0), (2.8, 8.0), (3.2, 0.0)], time);
    night(on, time, [0.0, 0.8, 4.1, 4.9], |on, light| {
        let mut water = water;
        sky(on, light, time);
        if light == Light::Night {
            let falls = [
                (0.8, (60.0, 2.0), (16.0, 20.0)),
                (1.4, (84.0, 5.0), (52.0, 18.0)),
                (1.7, (36.0, 1.0), (2.0, 15.0)),
                (2.2, (126.0, 14.0), (104.0, 23.0)),
                (2.5, (78.0, 1.0), (20.0, 25.0)),
            ];
            for (from, one, other) in falls {
                shooting_star(on, one, other, time - from);
            }
        }
        water.show(on, Dolphin { eye, nod: HOME.nod + nod, ..LIT });
        water.draw(on, light);
    });
}

/// One rocket: from this place at the horizon, at this time, up to there, and how large it gets.
struct Rocket {
    from: f32,
    starts: f32,
    top: Point,
    size: f32,
    rays: i32,
}

const FLIES: f32 = 0.9;

impl Rocket {
    fn draw(&self, on: &mut Picture, time: f32) {
        let up = part(self.starts, self.starts + FLIES, time);
        if up > 0.0 && up < 1.0 {
            let place = |up: f32| {
                let slows = 1.0 - (1.0 - up).powi(2);
                (self.from + (self.top.0 - self.from) * up, SEA as f32 + (self.top.1 - SEA as f32) * slows)
            };
            on.line(place((up - 0.14).max(0.0)), place(up), 1.0, Ink::Light);
        }
        burst(on, self.top, time - self.starts - FLIES, self.size, self.rays, Ink::Light);
    }
}

/// Somewhere over there they have a feast. One of the rockets has not learned it yet.
fn fireworks(on: &mut Picture, time: f32) {
    let water = Water::new(time, 18.0);
    let rocket = |starts, from, top, size, rays| Rocket { from, starts, top, size, rays };
    let all = [
        rocket(2.8, 28.0, (24.0, 20.0), 17.0, 10),
        rocket(5.0, 70.0, (66.0, 14.0), 13.0, 8),
        rocket(6.3, 10.0, (14.0, 24.0), 12.0, 8),
        rocket(6.8, 50.0, (42.0, 13.0), 15.0, 10),
        rocket(7.5, 100.0, (108.0, 28.0), 13.0, 9),
        // The one after which all of them wait.
        rocket(12.4, 40.0, (36.0, 22.0), 25.0, 14),
        rocket(12.6, 96.0, (82.0, 17.0), 13.0, 9),
        rocket(12.9, 6.0, (12.0, 14.0), 11.0, 8),
    ];
    let dud = path(&[(9.9, (56.0, 50.0)), (10.6, (52.0, 20.0)), (11.0, (51.0, 21.0)), (11.6, (49.0, 52.0))], time);
    let eye = match time {
        3.0..3.8 => Eye::Up,
        3.8..4.8 => Eye::Wide,
        4.8..6.0 => Eye::Up,
        6.0..9.6 => Eye::Glad,
        9.6..11.0 => Eye::Up,
        11.0..11.9 => Eye::Tired,
        11.9..13.3 => Eye::Up,
        13.3..13.7 => Eye::Wide,
        13.7..16.6 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(2.6, 0.0), (3.2, 8.0), (11.0, 8.0), (11.4, 0.0), (12.2, 8.0), (14.6, 8.0), (15.4, 0.0)], time);
    let back = bump(time, 13.45, 0.4) * 3.0;
    night(on, time, [0.8, 2.6, 15.0, 17.0], |on, light| {
        let mut water = water;
        sky(on, light, time);
        if light == Light::Night {
            all.iter().for_each(|rocket| rocket.draw(on, time));
            if (9.9..11.5).contains(&time) {
                // It turns over, and that was all.
                on.line(dud, (dud.0, dud.1 + 3.0), 1.0, Ink::Light);
                if (10.6..10.9).contains(&time) {
                    burst(on, dud, time - 10.6, 3.0, 5, Ink::Light);
                }
            }
        }
        let fin = if (14.0..15.2).contains(&time) { greeting(time) } else { HOME.fin };
        water
            .show(on, Dolphin { eye, nod: HOME.nod + nod, fin, at: (HOME.at.0 - back, HOME.at.1 + back / 2.0), ..LIT });
        water.draw(on, light);
        if light == Light::Night {
            // The sea sees it as well.
            for rocket in &all {
                let age = time - rocket.starts - FLIES;
                if (0.0..0.7).contains(&age) {
                    for line in 0..4 {
                        let wide = (rocket.size * (1.0 - age) * (0.8 - 0.15 * line as f32)) as i32;
                        on.fill(rocket.top.0 as i32 - wide / 2, SEA + 3 + 3 * line, wide, 1, Ink::Light);
                    }
                }
            }
        }
    });
}

fn three_more(on: &mut Picture, time: f32) {
    let water = Water::new(time, 5.0);
    let all = [
        Rocket { from: 30.0, starts: 0.5, top: (22.0, 20.0), size: 15.0, rays: 10 },
        Rocket { from: 60.0, starts: 1.0, top: (58.0, 14.0), size: 13.0, rays: 9 },
        Rocket { from: 110.0, starts: 1.5, top: (110.0, 28.0), size: 13.0, rays: 9 },
        Rocket { from: 44.0, starts: 2.1, top: (38.0, 16.0), size: 20.0, rays: 12 },
    ];
    let eye = match time {
        0.6..1.5 => Eye::Up,
        1.5..4.5 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(0.4, 0.0), (0.9, 8.0), (3.4, 8.0), (4.0, 0.0)], time);
    night(on, time, [0.0, 0.7, 4.0, 4.9], |on, light| {
        let mut water = water;
        sky(on, light, time);
        if light == Light::Night {
            all.iter().for_each(|rocket| rocket.draw(on, time));
        }
        water.show(on, Dolphin { eye, nod: HOME.nod + nod, ..LIT });
        water.draw(on, light);
    });
}
