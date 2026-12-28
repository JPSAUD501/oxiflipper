// SPDX-License-Identifier: GPL-3.0-only

//! What happens over the water, by day.

use crate::{
    dolphin::{Dolphin, Eye},
    motion::{curve, eased, part, path, poses, thrown},
    picture::{Ink, Picture, Point},
    props::{GULL, NOTE, NOTES, PENGUIN, put, put_mirrored},
    stage::{HOME, Light, SEA, Water, bubble, comes_up, dives, drips, leaps, rises, splash, waves},
    things::{
        Bottle, Eyes, ball, boat, bottle, buoy, floe, fluke, flying_gull, heart, letter, periscope, spout, sun, whale,
    },
};

use super::{DARK, HAPPY, Part, Story, at, beak, bump, call, drops, forehead, greeting};

pub const ALL: [Story; 12] = [
    Story {
        name: "Ball",
        anger: [0, 4],
        level: [1, 30],
        weight: 4,
        per_second: 12,
        passive: Part { seconds: 15, draw: ball_dances },
        active: Part { seconds: 5, draw: ball_bonks },
    },
    Story {
        name: "Gull",
        anger: HAPPY,
        level: [1, 30],
        weight: 4,
        per_second: 10,
        passive: Part { seconds: 16, draw: gull_lands },
        active: Part { seconds: 5, draw: gull_passes },
    },
    Story {
        name: "Hiccup",
        anger: [0, 12],
        level: [1, 30],
        weight: 3,
        per_second: 12,
        passive: Part { seconds: 15, draw: hiccup },
        active: Part { seconds: 5, draw: hiccups },
    },
    Story {
        name: "Leap",
        anger: [0, 6],
        level: [2, 30],
        weight: 4,
        per_second: 12,
        passive: Part { seconds: 15, draw: leap },
        active: Part { seconds: 5, draw: somersault },
    },
    Story {
        name: "Buoy",
        anger: HAPPY,
        level: [3, 30],
        weight: 4,
        per_second: 10,
        passive: Part { seconds: 18, draw: buoy_answers },
        active: Part { seconds: 4, draw: calls },
    },
    Story {
        name: "Boat",
        anger: HAPPY,
        level: [4, 30],
        weight: 3,
        per_second: 10,
        passive: Part { seconds: 17, draw: boat_goes },
        active: Part { seconds: 5, draw: boat_surfs },
    },
    Story {
        name: "Letter",
        anger: HAPPY,
        level: [7, 30],
        weight: 3,
        per_second: 10,
        passive: Part { seconds: 18, draw: letter_comes },
        active: Part { seconds: 4, draw: hearts },
    },
    Story {
        name: "Surf",
        anger: [0, 6],
        level: [9, 30],
        weight: 4,
        per_second: 12,
        passive: Part { seconds: 15, draw: surfs },
        active: Part { seconds: 4, draw: hops },
    },
    Story {
        name: "Music",
        anger: HAPPY,
        level: [10, 30],
        weight: 3,
        per_second: 10,
        passive: Part { seconds: 17, draw: sings },
        active: Part { seconds: 5, draw: dances },
    },
    Story {
        name: "Whale",
        anger: HAPPY,
        level: [12, 30],
        weight: 3,
        per_second: 10,
        passive: Part { seconds: 18, draw: whale_comes },
        active: Part { seconds: 5, draw: whale_greets },
    },
    Story {
        name: "Periscope",
        anger: HAPPY,
        level: [18, 30],
        weight: 3,
        per_second: 10,
        passive: Part { seconds: 18, draw: submarine },
        active: Part { seconds: 5, draw: submarine_again },
    },
    Story {
        name: "Penguin",
        anger: HAPPY,
        level: [22, 30],
        weight: 3,
        per_second: 10,
        passive: Part { seconds: 18, draw: penguin_rides },
        active: Part { seconds: 5, draw: penguin_leaps },
    },
];

/// A ball falls out of the sky, and it does not let it go.
fn ball_dances(on: &mut Picture, time: f32) {
    const HITS: [f32; 5] = [2.7, 3.7, 4.6, 5.7, 7.6];
    const OVER: [f32; 4] = [16.0, 15.0, 20.0, 56.0];
    let mut water = Water::new(time, 15.0);
    let ready = Dolphin { nod: 14.0, eye: Eye::Up, ..at(66.0, 45.0, 22.0) };
    let glad = Dolphin { eye: Eye::Glad, ..ready };
    let keys = [
        (0.9, HOME),
        (1.35, Dolphin { eye: Eye::Wide, ..at(71.0, 45.0, 7.0) }),
        (1.9, Dolphin { eye: Eye::Down, ..at(75.0, 46.5, -2.0) }),
        (2.35, Dolphin { eye: Eye::Down, ..at(77.0, 47.5, -14.0) }),
        (2.7, Dolphin { nod: 16.0, eye: Eye::Up, ..at(74.0, 42.0, 28.0) }),
        (3.3, ready),
        (7.6, glad),
        (10.4, glad),
        (10.75, Dolphin { nod: 2.0, eye: Eye::Down, ..at(70.0, 45.5, 2.0) }),
        (11.6, Dolphin { eye: Eye::Glad, ..HOME }),
        (12.6, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[13.6]);
    for hit in &HITS[1..] {
        let push = bump(time, *hit, 0.26);
        (dolphin.at.1, dolphin.heading) = (dolphin.at.1 + 3.0 * push, dolphin.heading - 6.0 * push);
        dolphin.tail -= 14.0 * bump(time, hit + 0.15, 0.3);
    }
    if (7.9..10.4).contains(&time) {
        // It has to work for it.
        dolphin.heading += ((time - 7.9) * 5.0).sin() * 3.0;
        dolphin.tail += ((time - 7.9) * 5.0).cos() * 8.0;
    }
    let on_beak = |dolphin: Dolphin| {
        let (x, y) = beak(water.carries(dolphin));
        (x, y - 6.5)
    };
    let floats = (100.0, SEA as f32 - 4.0);
    let place = match time {
        ..1.45 => thrown((112.0, -8.0), floats, 1.0, part(0.8, 1.45, time)),
        1.45..2.7 => (100.0, water.holds(100.0, 5.0) - 3.0 + 6.0 * bump(time, 1.55, 0.3)),
        2.7..7.6 => {
            let hit = HITS.iter().rposition(|hit| *hit <= time).unwrap_or(0);
            let from = if hit == 0 { floats } else { on_beak(ready) };
            thrown(from, on_beak(ready), OVER[hit], part(HITS[hit], HITS[hit + 1], time))
        }
        7.6..10.6 => on_beak(dolphin),
        10.6..11.3 => thrown((86.0, 28.0), (106.0, SEA as f32 - 4.0), 3.0, part(10.6, 11.3, time)),
        _ => {
            let x = 106.0 + 30.0 * eased(11.5, 14.0, time);
            (x, water.holds(x, 5.0) - 3.0)
        }
    };
    let turns = curve(&[(0.8, 0.0), (1.45, 0.4), (2.7, 0.5), (7.6, 3.0), (10.4, 3.0), (11.3, 3.6), (14.0, 4.3)], time);
    water.show(on, dolphin);
    ball(on, place, turns);
    water.splash(on, 100.0, time - 1.45, 0.7, DARK);
    water.splash(on, 106.0, time - 11.25, 0.6, DARK);
    water.draw(on, Light::Day);
}

/// Somebody else throws it.
fn ball_bonks(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let keys = [
        (0.55, HOME),
        (0.72, Dolphin { eye: Eye::Shut, nod: -6.0, ..at(72.0, 47.0, 2.0) }),
        (1.1, Dolphin { eye: Eye::Wide, ..at(73.0, 44.0, 10.0) }),
        (2.2, Dolphin { eye: Eye::Down, ..HOME }),
        (3.0, Dolphin { eye: Eye::Glad, ..HOME }),
        (4.4, HOME),
    ];
    water.show(on, poses(&keys, time));
    let place = match time {
        ..0.65 => thrown((8.0, -10.0), (83.0, 25.0), 1.0, part(0.0, 0.65, time)),
        0.65..1.55 => thrown((83.0, 25.0), (108.0, SEA as f32 - 4.0), 16.0, part(0.65, 1.55, time)),
        _ => {
            let x = 108.0 + 30.0 * eased(2.0, 4.2, time);
            (x, water.holds(x, 5.0) - 3.0 + 5.0 * bump(time, 1.65, 0.3))
        }
    };
    ball(on, place, time * 0.7);
    water.splash(on, 108.0, time - 1.55, 0.7, DARK);
    water.draw(on, Light::Day);
}

/// A gull thinks that it is a rock.
fn gull_lands(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 16.0);
    let keys = [
        (1.2, HOME),
        (1.6, Dolphin { eye: Eye::Up, nod: 10.0, ..HOME }),
        (2.5, Dolphin { eye: Eye::Wide, ..HOME }),
        (2.75, Dolphin { eye: Eye::Wide, ..at(73.0, 46.5, 5.0) }),
        (3.2, Dolphin { eye: Eye::Up, ..at(73.0, 45.5, 7.0) }),
        (5.0, Dolphin { eye: Eye::Tired, ..at(73.0, 45.5, 7.0) }),
        (6.2, Dolphin { eye: Eye::Tired, ..at(73.0, 45.5, 7.0) }),
        (6.7, Dolphin { eye: Eye::Shut, tail: -10.0, ..at(72.0, 47.0, 5.0) }),
        (7.0, Dolphin { eye: Eye::Shut, tail: 10.0, ..at(73.0, 44.0, 8.0) }),
        (7.4, Dolphin { eye: Eye::Glad, mouth: 22.0, ..HOME }),
        (9.0, Dolphin { eye: Eye::Glad, mouth: 0.0, ..HOME }),
        (9.6, Dolphin { eye: Eye::Up, ..HOME }),
        (12.0, Dolphin { eye: Eye::Down, ..HOME }),
        (13.4, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[4.2, 14.6]);
    if (7.4..9.0).contains(&time) {
        dolphin.mouth *= 0.5 + 0.5 * (time * 22.0).sin().abs();
        dolphin.at.1 += (time * 22.0).sin();
    }
    let head = water.carries(dolphin).place(0.25, 0.17);
    let high = 20.0 * eased(6.85, 7.05, time) * (1.0 - eased(7.3, 7.8, time));
    spout(on, (head.0 - 1.0, head.1), high, time);
    water.show(on, dolphin);
    // Its feet are under the ninth dot of the drawing.
    let stands = (head.0 - 8.0, head.1 - 11.0);
    let flies = head.1 - 8.0;
    match time {
        0.7..2.7 => {
            let place =
                path(&[(0.7, (138.0, 6.0)), (1.9, (100.0, 14.0)), (2.4, (89.0, 13.0)), (2.7, (82.0, 23.0))], time);
            flying_gull(on, place, (time * 13.0).sin() * curve(&[(1.4, 1.0), (1.8, 0.3), (2.3, 1.0)], time));
        }
        2.7..6.9 => {
            // It looks around.
            if (3.9..4.6).contains(&time) || (5.4..5.8).contains(&time) {
                put_mirrored(on, GULL, (stands.0 + 2.0, stands.1));
            } else {
                put(on, GULL, stands);
            }
        }
        6.9..10.0 => {
            let keys = [
                (6.9, (82.0, flies)),
                (7.15, (81.0, 10.0)),
                (7.7, (74.0, 12.0)),
                (8.4, (48.0, 16.0)),
                (9.8, (-18.0, 4.0)),
            ];
            flying_gull(on, path(&keys, time), (time * 17.0).sin());
        }
        _ => {}
    }
    // A feather is all that stays.
    if (7.3..15.0).contains(&time) {
        let fall = part(7.3, 12.0, time);
        let x = 98.0 + (fall * 16.0).sin() * 9.0 * (1.0 - fall * 0.5) + 34.0 * eased(12.4, 15.0, time);
        let y = if fall < 1.0 { 14.0 + 34.0 * fall } else { water.float(100.0) - 2.0 };
        let lean = (fall * 16.0).cos() * 2.0 * (1.0 - fall);
        on.line((x - 4.0, y - lean), (x + 4.0, y + lean), 2.0, DARK);
        on.dot(x as i32, y as i32, Ink::Light);
        on.line((x + 4.0, y + lean), (x + 6.0, y + lean * 1.4), 1.0, DARK);
    }
    water.draw(on, Light::Day);
}

fn gull_passes(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let eye = match time {
        0.5..1.5 => Eye::Up,
        1.5..2.8 => Eye::Back,
        2.8..4.4 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(0.4, 0.0), (0.9, 8.0), (1.7, 10.0), (2.8, 0.0)], time);
    let wave = if (2.8..4.2).contains(&time) { 40.0 + 40.0 * ((time - 2.8) * 11.0).sin().abs() } else { 40.0 };
    water.show(on, Dolphin { eye, nod: HOME.nod + nod, fin: wave, ..HOME });
    let place = path(&[(0.0, (152.0, 6.0)), (0.9, (104.0, 18.0)), (1.6, (76.0, 15.0)), (3.0, (-20.0, 6.0))], time);
    if time < 3.0 {
        flying_gull(on, place, (time * 13.0).sin() * curve(&[(0.8, 1.0), (1.2, 0.2), (1.8, 0.2), (2.1, 1.0)], time));
    }
    water.draw(on, Light::Day);
}

/// How far one hiccup throws it up.
pub fn hic(time: f32, moment: f32, high: f32) -> f32 {
    let age = time - moment;
    if (0.0..0.16).contains(&age) {
        high * age / 0.16
    } else {
        high * (1.0 - eased(0.16, 0.6, age)) * f32::from(age > 0.0)
    }
}

/// It holds its breath, and that helps. Or not.
fn hiccup(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 15.0);
    let small = [(1.3, 5.0), (2.5, 7.0), (3.6, 9.0)];
    let keys = [
        (4.4, Dolphin { eye: Eye::Tired, ..HOME }),
        (4.8, Dolphin { eye: Eye::Wide, nod: 14.0, ..at(73.0, 43.0, 11.0) }),
        (5.2, Dolphin { eye: Eye::Shut, fin: 60.0, bend: 4.0, ..at(73.0, 47.5, 7.0) }),
        (7.4, Dolphin { eye: Eye::Shut, fin: 60.0, bend: 0.0, ..at(73.0, 48.0, 7.0) }),
        (7.9, Dolphin { eye: Eye::Open, ..HOME }),
        (8.4, Dolphin { eye: Eye::Back, ..HOME }),
        (8.8, Dolphin { eye: Eye::Open, ..HOME }),
        (9.2, Dolphin { eye: Eye::Glad, ..HOME }),
        (10.2, Dolphin { eye: Eye::Glad, ..HOME }),
        (10.35, Dolphin { eye: Eye::Wide, mouth: 26.0, tail: -20.0, ..at(73.0, 38.0, 24.0) }),
        (10.75, Dolphin { eye: Eye::Wide, mouth: 26.0, tail: -26.0, bend: 34.0, ..at(73.0, 21.0, 18.0) }),
        (10.95, Dolphin { eye: Eye::Wide, mouth: 20.0, tail: 10.0, bend: 34.0, ..at(73.0, 21.0, 2.0) }),
        (11.45, Dolphin { eye: Eye::Shut, ..at(73.0, 50.5, -6.0) }),
        (12.0, Dolphin { eye: Eye::Tired, ..at(73.0, 43.0, 10.0) }),
        (12.5, Dolphin { eye: Eye::Glad, ..HOME }),
        (13.8, HOME),
    ];
    let mut dolphin = if time < 4.4 { HOME } else { poses(&keys, time) };
    for (moment, high) in small {
        let up = hic(time, moment, high);
        dolphin.at.1 -= up;
        dolphin.heading += up;
        dolphin.mouth += up * 2.4;
        if (0.0..0.45).contains(&(time - moment)) {
            dolphin.eye = Eye::Wide;
        } else if (0.45..0.95).contains(&(time - moment)) {
            dolphin.eye = Eye::Tired;
        }
        let age = time - moment - 0.1;
        if (0.0..0.7).contains(&age) {
            bubble(on, (97.0 + 14.0 * age, 34.0 - 22.0 * age), 1.5 + high * 0.25);
        }
        water.splash(on, 60.0, time - moment - 0.3, high / 16.0, DARK);
    }
    if (5.4..7.4).contains(&time) {
        // It is not easy.
        dolphin.at.0 += if (time * 12.0) as i32 % 4 < 2 { 0.0 } else { 1.0 };
        for (one, x) in [88.0, 100.0, 94.0].into_iter().enumerate() {
            let age = (time * 1.6 + one as f32 * 0.37).fract();
            bubble(on, (x, SEA as f32 + 1.0 - 5.0 * age), 1.0 + age);
        }
    }
    water.show(on, dolphin);
    water.splash(on, 76.0, time - 10.4, 0.8, DARK);
    water.splash(on, 84.0, time - 11.25, 1.0, DARK);
    water.splash(on, 60.0, time - 11.35, 0.9, DARK);
    water.draw(on, Light::Day);
}

fn hiccups(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let mut dolphin = Dolphin { eye: if (3.0..4.4).contains(&time) { Eye::Glad } else { Eye::Open }, ..HOME };
    for (moment, high) in [(0.3, 6.0), (1.1, 8.0), (1.8, 12.0)] {
        let up = hic(time, moment, high);
        (dolphin.at.1, dolphin.heading) = (dolphin.at.1 - up, dolphin.heading + up);
        dolphin.mouth += up * 2.0;
        if (0.0..0.6).contains(&(time - moment)) {
            dolphin.eye = Eye::Wide;
        }
        let age = time - moment - 0.1;
        if (0.0..0.8).contains(&age) {
            bubble(on, (97.0 + 14.0 * age, 34.0 - 22.0 * age), 1.0 + high * 0.25);
        }
        water.splash(on, 64.0, time - moment - 0.35, high / 14.0, DARK);
    }
    water.show(on, dolphin);
    water.draw(on, Light::Day);
}

/// The sun comes up, and it has to say hello.
fn leap(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 15.0);
    let up = eased(0.8, 3.0, time) - eased(11.4, 13.4, time);
    if up > 0.0 {
        sun(on, (26.0, 62.0 - 44.0 * up), 7.5, time * 0.5);
    }
    if (2.9..5.3).contains(&time) {
        // A fin says that somebody is there, and takes a run.
        let x = 128.0 - 60.0 * (time - 2.9);
        let fin = 9.0 * (1.0 - bump(time, 4.1, 1.2)) + 3.0;
        water.show(on, Dolphin { faces_left: true, ..at(x, SEA as f32 + 2.0 + fin, 0.0) });
    }
    let (first, second) = (part(5.8, 7.3, time), part(8.2, 9.4, time));
    let goes = |part: f32| Dolphin { eye: Eye::Glad, ..leaps(48.0, 14.0, 104.0, 28.0, part) };
    let returns = |part: f32| {
        let leap = leaps(48.0, 30.0, 96.0, 20.0, part);
        Dolphin { eye: Eye::Glad, faces_left: true, at: (128.0 - leap.at.0, leap.at.1), ..leap }
    };
    if first > 0.0 && first < 1.0 {
        water.show(on, goes(first));
    }
    if second > 0.0 && second < 1.0 {
        water.show(on, returns(second));
    }
    drips(on, goes, first, 1.5, DARK);
    drips(on, returns, second, 1.2, DARK);
    water.splash(on, 24.0, time - 5.95, 0.9, DARK);
    water.splash(on, 98.0, time - 6.95, 1.0, DARK);
    water.splash(on, 88.0, time - 8.35, 0.8, DARK);
    water.splash(on, 40.0, time - 9.1, 0.9, DARK);
    let dolphin = match time {
        ..0.8 => Some(HOME),
        0.8..2.6 => Some(dives(time - 0.8)),
        10.0..12.2 => Some(Dolphin { eye: Eye::Glad, ..comes_up(time - 10.0) }.blinks(time, &[12.0])),
        // From here on it looks as at home.
        12.2.. => Some(HOME.blinks(time, &[13.7])),
        _ => None,
    };
    if let Some(dolphin) = dolphin {
        water.show(on, dolphin);
    }
    water.dive_splash(on, time - 0.8, Light::Day);
    water.rise_splash(on, time - 10.0, Light::Day);
    water.draw(on, Light::Day);
}

/// Once around itself, backwards.
fn somersault(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let way = part(1.0, 2.5, time);
    let flight = |part: f32| {
        let leap = leaps(48.0, 52.0, 84.0, 25.0, part);
        Dolphin { eye: Eye::Glad, heading: leap.heading + 360.0 * eased(0.22, 0.8, part), ..leap }
    };
    let runs = [(0.0, HOME), (0.35, at(71.0, 46.0, 10.0)), (0.7, at(66.0, 57.0, 22.0)), (1.0, at(62.0, 72.0, 42.0))];
    let dolphin = match time {
        ..1.0 => poses(&runs, time),
        1.0..2.5 => flight(way),
        _ => Dolphin { eye: if time < 4.4 { Eye::Glad } else { Eye::Open }, ..comes_up(time - 2.6) },
    };
    water.show(on, dolphin);
    drips(on, flight, way, 1.5, DARK);
    water.rise_splash(on, time - 2.6, Light::Day);
    water.splash(on, 62.0, time - 1.1, 1.0, DARK);
    water.splash(on, 82.0, time - 2.2, 1.0, DARK);
    water.draw(on, Light::Day);
}

/// A buoy sends its signal into the world, and for once somebody answers.
fn buoy_answers(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 18.0);
    // It is the dolphin that swims.
    let x = curve(&[(0.8, 150.0), (3.6, 112.0), (12.4, 112.0), (15.6, -24.0)], time);
    let swims = eased(0.8, 1.4, time) * (1.0 - eased(3.2, 3.8, time))
        + eased(12.2, 12.8, time) * (1.0 - eased(15.2, 15.8, time));
    let keys = [
        (3.8, HOME),
        (4.8, Dolphin { eye: Eye::Wide, nod: 12.0, ..HOME }),
        (6.4, Dolphin { eye: Eye::Back, ..HOME }),
        (6.9, Dolphin { eye: Eye::Open, ..HOME }),
        (7.3, Dolphin { eye: Eye::Shut, nod: 0.0, ..at(72.0, 46.0, 5.0) }),
        (7.6, Dolphin { eye: Eye::Open, nod: 12.0, mouth: 16.0, ..at(73.0, 44.0, 9.0) }),
        (8.6, Dolphin { eye: Eye::Open, nod: 10.0, ..HOME }),
        (9.4, Dolphin { eye: Eye::Glad, ..HOME }),
        (15.8, HOME),
    ];
    let dolphin = poses(&keys, time).swims(time, 1.25, 12.0 * swims).blinks(time, &[2.2, 16.6]);
    let is_lit = [4.0, 4.5, 9.0, 9.3, 9.6, 10.4, 11.0].iter().any(|at| (*at..at + 0.2).contains(&time));
    let lean = (time * 2.2).sin() * 5.0;
    let tip = buoy(on, (x, water.holds(x, 9.0) + 1.0), lean, is_lit);
    let dolphin = water.show(on, dolphin);
    for (from, lines) in [(4.0, 3), (9.0, 3)] {
        waves(on, tip, 180.0, 34.0, &call(time, from, lines), DARK);
    }
    waves(on, forehead(dolphin), 24.0, 26.0, &call(time, 7.6, 3), DARK);
    // Now both of them at the same time.
    let grows = curve(&[(10.3, 0.0), (10.7, 7.0), (11.0, 6.0), (11.3, 7.0), (11.9, 7.0), (12.2, 0.0)], time);
    if grows > 1.0 {
        heart(on, (95.0, 22.0 - 4.0 * eased(10.3, 12.2, time)), grows, DARK);
    }
    water.draw(on, Light::Day);
}

/// It calls, and the call comes back.
fn calls(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 4.0);
    let keys = [
        (0.1, HOME),
        (0.35, Dolphin { eye: Eye::Shut, nod: 0.0, ..at(72.0, 46.0, 5.0) }),
        (0.6, Dolphin { eye: Eye::Open, nod: 12.0, mouth: 16.0, ..at(73.0, 44.0, 9.0) }),
        (1.4, Dolphin { eye: Eye::Wide, ..HOME }),
        (2.5, Dolphin { eye: Eye::Glad, ..HOME }),
        (3.5, HOME),
    ];
    let dolphin = water.show(on, poses(&keys, time));
    waves(on, forehead(dolphin), 14.0, 32.0, &call(time, 0.6, 3), DARK);
    let back: Vec<f32> = call(time, 1.7, 3);
    waves(on, (132.0, 30.0), 180.0, 28.0, &back, DARK);
    water.draw(on, Light::Day);
}

/// There is no wind, so the boat needs somebody.
fn boat_goes(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 17.0);
    let x = curve(
        &[
            (0.8, 152.0),
            (4.2, 109.0),
            (4.5, 111.0),
            (5.2, 109.0),
            (7.2, 109.0),
            (7.8, 114.0),
            (9.0, 128.0),
            (11.0, 162.0),
        ],
        time,
    );
    let keys = [
        (4.0, HOME),
        (4.2, Dolphin { eye: Eye::Shut, ..at(71.0, 45.0, 7.0) }),
        (4.45, Dolphin { eye: Eye::Open, ..at(71.0, 45.0, 7.0) }),
        (5.0, Dolphin { eye: Eye::Down, ..at(71.0, 45.0, 6.0) }),
        (6.0, Dolphin { eye: Eye::Open, ..HOME }),
        (6.7, Dolphin { eye: Eye::Shut, tail: -14.0, ..at(62.0, 46.0, 5.0) }),
        (7.2, Dolphin { eye: Eye::Cross, ..at(73.0, 46.0, 2.0) }),
        (8.0, Dolphin { eye: Eye::Cross, ..at(81.0, 45.5, 4.0) }),
        (8.4, Dolphin { eye: Eye::Glad, ..at(80.0, 45.0, 7.0) }),
        (10.6, Dolphin { eye: Eye::Glad, ..at(74.0, 45.0, 7.0) }),
        (11.6, HOME),
    ];
    let pushes = bump(time, 7.5, 1.1);
    let dolphin = poses(&keys, time).swims(time, 2.0, 16.0 * pushes).blinks(time, &[2.6, 13.4, 15.2]);
    water.show(on, Dolphin { fin: if (9.0..10.4).contains(&time) { greeting(time) } else { dolphin.fin }, ..dolphin });
    let lean = (time * 2.0).sin() * 3.0 - 6.0 * bump(time, 7.6, 0.6);
    boat(on, (x, water.holds(x, 12.0) + 1.0), lean, time > 8.2 && (time * 5.0) as i32 % 2 == 0);
    water.splash(on, 50.0, time - 7.0, 0.7, DARK);
    water.splash(on, 56.0, time - 7.6, 0.6, DARK);
    water.draw(on, Light::Day);
}

/// The next one has more luck, and rides on a wave.
fn boat_surfs(on: &mut Picture, time: f32) {
    let middle = 190.0 - 70.0 * time;
    let mut water = Water::new(time, 5.0).with_swell(middle, 13.0 * eased(0.0, 0.5, time), 44.0);
    let eye = match time {
        0.6..1.4 => Eye::Wide,
        1.4..2.2 => Eye::Up,
        2.2..4.3 => Eye::Glad,
        _ => Eye::Open,
    };
    let dolphin = rises(Dolphin { eye, ..HOME }, &water);
    boat(on, (middle - 13.0, water.float(middle - 13.0) - 1.0), 14.0, true);
    water.show(on, dolphin);
    water.draw(on, Light::Day);
}

/// A bottle with a letter in it. It is for whoever holds the device.
fn letter_comes(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 18.0);
    let keys = [
        (2.6, HOME),
        (3.4, Dolphin { eye: Eye::Down, ..HOME }),
        (4.3, Dolphin { eye: Eye::Down, nod: 2.0, ..at(72.0, 45.0, 5.0) }),
        (4.6, Dolphin { eye: Eye::Shut, nod: -4.0, ..at(75.0, 46.0, 2.0) }),
        (4.9, Dolphin { eye: Eye::Wide, nod: 10.0, ..at(70.0, 44.0, 9.0) }),
        (5.8, Dolphin { eye: Eye::Up, nod: 10.0, ..at(70.0, 45.0, 7.0) }),
        (7.4, Dolphin { eye: Eye::Glad, nod: 10.0, ..at(70.0, 45.0, 7.0) }),
        (10.4, Dolphin { eye: Eye::Glad, nod: 6.0, ..at(70.0, 45.0, 7.0) }),
        (11.6, Dolphin { eye: Eye::Open, ..at(69.0, 45.0, 7.0) }),
        (12.1, Dolphin { eye: Eye::Open, nod: 0.0, ..at(76.0, 45.5, 4.0) }),
        (12.8, Dolphin { eye: Eye::Glad, ..HOME }),
        (15.0, HOME),
    ];
    let x = curve(&[(0.8, 154.0), (4.2, 112.0), (12.0, 112.0), (13.0, 118.0), (15.6, 156.0)], time);
    let state = if (4.75..11.3).contains(&time) { Bottle::Empty } else { Bottle::Closed };
    let lean = 150.0 + (time * 2.0).sin() * 4.0 - 8.0 * bump(time, 4.75, 0.3);
    let place = (x, water.holds(x, 9.0) - 3.0);
    water.show(on, poses(&keys, time).blinks(time, &[1.8, 16.4]));
    // The cork flies.
    let cork = part(4.75, 5.7, time);
    if cork > 0.0 && cork < 1.0 {
        let (x, y) = thrown((96.0, 34.0), (122.0, 52.0), 14.0, cork);
        on.fill(x as i32, y as i32, 4, 3, DARK);
    }
    water.splash(on, 121.0, time - 5.65, 0.4, DARK);
    let up = eased(5.1, 5.9, time) - eased(10.4, 11.2, time);
    if up > 0.0 {
        let wide = 24.0 * (eased(5.9, 6.6, time) - eased(9.7, 10.4, time));
        let beat = 1.6 * (bump(time, 7.6, 0.25) + bump(time, 8.3, 0.25) + bump(time, 9.0, 0.25));
        let before = on.clone();
        letter(on, (100.0 + 6.0 * up, 46.0 - 23.0 * up), wide, beat);
        // What is still in the neck of the bottle is not seen.
        for (x, y) in before.places().filter(|(_, y)| *y >= 38) {
            on.dot(x, y, if before.is_dark(x, y) { DARK } else { Ink::Light });
        }
    }
    bottle(on, place, lean, state);
    water.draw(on, Light::Day);
}

fn hearts(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 4.0);
    let eye = if (0.2..3.4).contains(&time) { Eye::Glad } else { Eye::Open };
    let bob = (time * 6.0).sin() * eased(0.2, 0.6, time) * (1.0 - eased(2.6, 3.2, time));
    water.show(on, Dolphin { eye, nod: HOME.nod + 4.0 * bob, tail: -8.0 * bob, ..HOME });
    for (one, (x, size)) in [(98.0, 4.0), (108.0, 5.5), (92.0, 3.4), (112.0, 4.2)].into_iter().enumerate() {
        let age = time - 0.3 - 0.45 * one as f32;
        if (0.0..2.0).contains(&age) {
            let grows = eased(0.0, 0.4, age) * (1.0 - eased(1.6, 2.0, age));
            heart(on, (x + (age * 4.0).sin() * 3.0, 36.0 - 17.0 * age), size * grows, DARK);
        }
    }
    water.draw(on, Light::Day);
}

/// The wave of the day.
fn surfs(on: &mut Picture, time: f32) {
    let middle = curve(&[(0.6, -80.0), (3.6, 44.0), (5.4, 52.0), (7.6, 44.0), (8.8, 54.0), (12.0, 196.0)], time);
    let high = curve(&[(0.6, 14.0), (3.6, 25.0), (8.8, 25.0), (12.0, 12.0)], time);
    // While it rides, the sea runs under it: four times as far as it would.
    let mut water = Water::new(time, 15.0).runs(6.0 * eased(2.0, 10.5, time)).with_swell(middle, high, 74.0);
    let keys = [
        (0.8, HOME),
        (1.4, Dolphin { eye: Eye::Back, ..HOME }),
        (2.2, Dolphin { eye: Eye::Wide, ..HOME }),
        (3.4, Dolphin { eye: Eye::Open, fin: 64.0, ..at(80.0, 45.0, 7.0) }),
        (5.0, Dolphin { eye: Eye::Glad, fin: 72.0, ..at(82.0, 45.0, 7.0) }),
        (9.0, Dolphin { eye: Eye::Glad, fin: 72.0, ..at(80.0, 45.0, 7.0) }),
        (11.0, Dolphin { eye: Eye::Glad, ..HOME }),
        (13.0, HOME),
    ];
    let mut dolphin = rises(poses(&keys, time), &water).blinks(time, &[13.8]);
    // In the middle of it, a hop over its own wave.
    let trick = part(6.0, 7.1, time);
    if trick > 0.0 && trick < 1.0 {
        dolphin.at.1 -= 32.0 * trick * (1.0 - trick);
        dolphin.heading += 22.0 * (std::f32::consts::PI * trick).cos() * (std::f32::consts::PI * trick).sin();
    }
    water.show(on, dolphin);
    // The crest of it breaks.
    let foam = eased(2.0, 3.2, time) * (1.0 - eased(8.8, 9.6, time));
    if foam > 0.0 {
        for one in 0..9 {
            let age = (time * 1.7 + one as f32 * 0.21).fract();
            let x = middle + 4.0 + 22.0 * age + (one % 3) as f32 * 3.0;
            let y = water.surface(x as i32) as f32 - 3.0 - 9.0 * age * (1.0 - age) * 4.0 * foam;
            on.fill(x as i32, y as i32, 1 + one % 2, 1 + one % 2, DARK);
        }
    }
    splash(on, 58.0, SEA - 24, time - 6.05, 0.8, DARK);
    splash(on, 62.0, SEA - 24, time - 7.05, 0.9, DARK);
    water.draw(on, Light::Day);
}

/// A small one, on the back of which it jumps.
fn hops(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 4.0).with_swell(-40.0 + 74.0 * time, 11.0, 34.0);
    let hop = part(1.5, 2.3, time);
    let mut dolphin = rises(HOME, &water);
    dolphin.at.1 -= 44.0 * hop * (1.0 - hop);
    dolphin.heading += 24.0 * (0.5 - hop) * f32::from(hop > 0.0 && hop < 1.0);
    dolphin.eye = if (0.8..3.4).contains(&time) { Eye::Glad } else { Eye::Open };
    water.show(on, dolphin);
    water.splash(on, 84.0, time - 2.25, 0.8, DARK);
    water.draw(on, Light::Day);
}

/// A note on its way: up, and to and fro.
pub fn note(on: &mut Picture, (x, y): Point, age: f32, is_pair: bool) {
    if (0.0..2.0).contains(&age) {
        let place = (x + 9.0 * age + (age * 5.0).sin() * 2.0, y - 15.0 * age);
        put(on, if is_pair { NOTES } else { NOTE }, place);
    }
}

/// It sings with all its heart, until one note goes wrong.
fn sings(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 17.0);
    let is_singing = (0.9..6.3).contains(&time) || (9.6..14.0).contains(&time);
    let loud = if time > 9.0 { 1.4 } else { 1.0 };
    let beat = (time * std::f32::consts::TAU / 0.9).sin() * loud;
    let force = eased(0.9, 1.5, time) * (1.0 - eased(5.9, 6.3, time))
        + eased(9.6, 10.2, time) * (1.0 - eased(13.2, 14.0, time));
    let eye = match time {
        0.8..6.4 | 9.4..11.4 => Eye::Shut,
        6.4..7.3 => Eye::Wide,
        7.3..7.9 => Eye::Down,
        7.9..8.5 => Eye::Back,
        11.4..14.8 => Eye::Glad,
        _ => Eye::Open,
    };
    let mouth = if is_singing { 10.0 + 9.0 * beat } else { 0.0 };
    water.show(
        on,
        Dolphin {
            eye,
            nod: HOME.nod + 5.0 * beat * force + curve(&[(6.3, 0.0), (6.5, -6.0), (8.6, -4.0), (9.2, 0.0)], time),
            tail: -9.0 * beat * force,
            mouth: mouth * force,
            heading: HOME.heading + 3.0 * force,
            ..HOME
        }
        .blinks(time, &[15.8]),
    );
    for one in 0..5 {
        note(on, (98.0, 28.0), time - 1.2 - 0.9 * one as f32, one % 2 == 1);
    }
    for one in 0..7 {
        note(on, (94.0 + 5.0 * (one % 2) as f32, 28.0), time - 9.9 - 0.6 * one as f32, one % 2 == 0);
    }
    // This one is too heavy. It hangs in the air for a moment, tips over, and falls into the water.
    let sour = part(5.7, 6.5, time);
    if sour > 0.0 && time < 7.3 {
        let fall = 60.0 * (time - 6.5).max(0.0).powi(2);
        let place = (98.0 + 10.0 * sour, 28.0 - 12.0 * sour + fall);
        if fall > 0.0 {
            let falls: Vec<&str> = NOTE.iter().rev().copied().collect();
            for (row, line) in (0..).zip(&falls) {
                for (column, _) in (0..).zip(line.bytes()).filter(|(_, letter)| *letter == b'#') {
                    on.dot(place.0 as i32 + column, place.1 as i32 + row, DARK);
                }
            }
        } else {
            put(on, NOTE, place);
        }
    }
    water.splash(on, 111.0, time - 7.2, 0.7, DARK);
    water.draw(on, Light::Day);
}

fn dances(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let force = eased(0.1, 0.5, time) * (1.0 - eased(3.8, 4.4, time));
    let turn = time * std::f32::consts::TAU / 0.6;
    let (sin, cos) = turn.sin_cos();
    water.show(
        on,
        Dolphin {
            at: (HOME.at.0 + 2.0 * sin * force, HOME.at.1 - 4.0 * cos.abs() * force),
            heading: HOME.heading + 9.0 * sin * force,
            tail: -18.0 * sin * force,
            nod: HOME.nod + 7.0 * cos * force,
            fin: 40.0 + 34.0 * sin.abs() * force,
            mouth: 14.0 * cos.abs() * force,
            eye: if force > 0.0 { Eye::Glad } else { Eye::Open },
            ..HOME
        },
    );
    for one in 0..6 {
        let x = [98.0, 26.0, 106.0, 14.0, 94.0, 34.0][one];
        note(on, (x, 28.0), time - 0.3 - 0.5 * one as f32, one % 2 == 0);
    }
    water.draw(on, Light::Day);
}

/// What it lies on is no island.
fn whale_comes(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 18.0);
    let top = curve(&[(1.9, 74.0), (4.4, 33.0), (5.0, 35.0), (11.2, 35.0), (13.2, 76.0)], time);
    let on_top = |y: f32| (top - 6.5).min(y);
    let high = 15.0 * (eased(6.8, 7.3, time) - eased(9.2, 9.8, time));
    let keys = [
        (1.0, HOME),
        (1.4, Dolphin { eye: Eye::Down, ..HOME }),
        (2.4, Dolphin { eye: Eye::Wide, fin: 60.0, ..at(66.0, 45.0, 7.0) }),
        (4.8, Dolphin { eye: Eye::Down, fin: 60.0, nod: 0.0, ..at(62.0, 45.0, 7.0) }),
        (6.8, Dolphin { eye: Eye::Wide, fin: 60.0, ..at(62.0, 45.0, 7.0) }),
        (7.4, Dolphin { eye: Eye::Glad, fin: 60.0, ..at(62.0, 45.0, 7.0) }),
        (11.4, Dolphin { eye: Eye::Glad, ..at(63.0, 45.0, 7.0) }),
        (13.4, Dolphin { eye: Eye::Glad, ..HOME }),
        (16.4, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[17.2]);
    dolphin.at.1 = on_top(dolphin.at.1) - high;
    if high > 3.0 {
        // It dances on the water, and once goes around.
        dolphin.at.1 += (time * 9.0).sin() * 2.0;
        dolphin.heading += (time * 7.0).sin() * 6.0;
    }
    let eyes = match time {
        5.3..5.5 | 6.3..6.8 => Eyes::Shut,
        7.4..13.0 => Eyes::Glad,
        _ => Eyes::Open,
    };
    if top < 70.0 {
        spout(on, (62.0, top), high + 4.0 * eased(6.7, 7.0, time) * (1.0 - eased(9.4, 9.9, time)), time);
        whale(on, (62.0, top), eyes);
    }
    // The water runs off its back.
    for (from, x) in [(3.0, 16.0), (3.2, 108.0), (3.5, 34.0), (12.2, 12.0), (12.4, 106.0)] {
        water.splash(on, x, time - from, 0.7, DARK);
    }
    for (one, x) in [40.0, 58.0, 78.0, 50.0, 70.0].into_iter().enumerate() {
        let age = (time - 1.0 - 0.2 * one as f32) * 1.4;
        if (0.0..1.0).contains(&age) {
            bubble(on, (x, SEA as f32 + 1.0 - 4.0 * age), 1.4 + age);
        }
    }
    // It says goodbye with its tail.
    fluke(on, (22.0, curve(&[(13.0, 84.0), (14.0, 39.0), (14.9, 39.0), (16.2, 86.0)], time)), (time * 4.0).sin() * 5.0);
    water.show(on, dolphin);
    water.draw(on, Light::Day);
}

fn whale_greets(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let up = curve(&[(0.2, 86.0), (1.1, 42.0), (1.5, 40.0), (1.9, 60.0), (2.4, 90.0)], time);
    let eye = match time {
        0.5..1.8 => Eye::Back,
        1.8..2.6 => Eye::Shut,
        2.6..4.3 => Eye::Glad,
        _ => Eye::Open,
    };
    let push = bump(time, 2.1, 0.5);
    fluke(on, (24.0, up), 6.0 * (time * 3.0).sin());
    water.show(on, Dolphin { eye, ..at(73.0 + 4.0 * push, 45.0 - 6.0 * push, 7.0 - 10.0 * push) });
    water.splash(on, 24.0, time - 1.75, 1.3, DARK);
    water.splash(on, 36.0, time - 1.85, 1.1, DARK);

    water.draw(on, Light::Day);
}

/// Somebody looks at it, and it looks back.
fn submarine(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 18.0);
    let x = 110.0;
    let top = curve(&[(1.0, 62.0), (2.2, 24.0), (2.5, 26.0), (11.6, 26.0), (13.0, 64.0)], time);
    let looks = curve(
        &[
            (2.6, 1.0),
            (3.2, 1.0),
            (3.8, 0.0),
            (4.3, 0.0),
            (4.8, -1.0),
            (8.5, -1.0),
            (8.7, -0.5),
            (8.9, -1.0),
            (9.1, -0.5),
            (9.3, -1.0),
        ],
        time,
    );
    let lid = match time {
        5.7..5.9 | 8.2..9.2 => 1.0,
        9.2..11.6 => 0.45,
        _ => 0.0,
    };
    let keys = [
        (1.2, HOME),
        (1.8, Dolphin { eye: Eye::Wide, ..HOME }),
        (4.8, Dolphin { eye: Eye::Open, ..HOME }),
        (6.1, HOME),
        (6.7, Dolphin { nod: 10.0, ..at(76.0, 44.0, 13.0) }),
        (7.4, Dolphin { nod: 10.0, ..at(76.0, 44.0, 13.0) }),
        (7.7, Dolphin { eye: Eye::Shut, nod: 2.0, ..at(71.0, 45.5, 7.0) }),
        (7.9, Dolphin { eye: Eye::Cross, nod: 12.0, mouth: 10.0, ..at(74.0, 44.0, 12.0) }),
        (8.6, Dolphin { eye: Eye::Glad, mouth: 0.0, ..HOME }),
        (9.3, Dolphin { eye: Eye::Up, nod: 14.0, ..HOME }),
        (11.4, Dolphin { eye: Eye::Up, nod: 14.0, ..HOME }),
        (12.0, Dolphin { eye: Eye::Glad, ..HOME }),
        (14.8, HOME),
    ];
    let dolphin = poses(&keys, time).blinks(time, &[3.2, 5.3, 16.2]);
    if top < 60.0 {
        periscope(on, x, top, looks, lid);
    }
    water.show(on, dolphin);
    // A little water, right into the glass.
    let from = beak(at(74.0, 43.0, 16.0));
    for drop in 0..7 {
        let way = part(7.85, 8.2, time - 0.05 * drop as f32);
        if way > 0.0 && way < 1.0 {
            let (dx, dy) = thrown(from, (101.0, 33.0), 3.0, way);
            on.fill(dx as i32, dy as i32, 2, 1 + drop % 2, DARK);
        }
    }
    drops(on, (103.0, 38.0), time - 8.2, DARK);
    // Nobody has seen anything.
    note(on, (97.0, 22.0), time - 9.6, false);
    water.splash(on, x, time - 1.3, 0.8, DARK);
    for one in 0..6 {
        let age = (time - 12.5 - 0.25 * one as f32) * 1.5;
        if (0.0..1.0).contains(&age) {
            bubble(on, (x - 6.0 + 5.0 * (one % 3) as f32, SEA as f32 + 1.0 - 5.0 * age), 1.4 + age);
        }
    }
    water.draw(on, Light::Day);
}

/// Now on the other side.
fn submarine_again(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let top = curve(&[(0.2, 62.0), (0.9, 26.0), (2.6, 26.0), (2.9, 64.0)], time);
    let looks = curve(&[(0.9, -1.0), (1.3, 0.0), (1.7, 1.0)], time);
    let eye = match time {
        1.1..1.9 => Eye::Back,
        1.9..2.6 => Eye::Wide,
        2.6..4.3 => Eye::Glad,
        _ => Eye::Open,
    };
    if top < 60.0 {
        periscope(on, 18.0, top, looks, 0.0);
    }
    water.show(on, Dolphin { eye, ..HOME });
    water.splash(on, 18.0, time - 0.5, 0.8, DARK);
    water.splash(on, 18.0, time - 2.75, 0.9, DARK);
    water.draw(on, Light::Day);
}

/// It asks if it may, and it may.
fn penguin_rides(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 18.0);
    let ice = curve(&[(0.8, 152.0), (4.4, 112.0), (11.8, 112.0), (15.4, 154.0)], time);
    let top = water.holds(ice, 18.0) - 5.0;
    let rides = (7.0..11.0).contains(&time);
    let keys = [
        (3.0, HOME),
        (4.8, Dolphin { eye: Eye::Glad, ..HOME }),
        (6.0, Dolphin { eye: Eye::Up, ..HOME }),
        (7.0, Dolphin { eye: Eye::Shut, ..at(72.0, 47.0, 5.0) }),
        (7.5, Dolphin { eye: Eye::Glad, ..at(70.0, 45.0, 7.0) }),
        (10.2, Dolphin { eye: Eye::Glad, ..at(72.0, 45.0, 7.0) }),
        (11.0, Dolphin { eye: Eye::Glad, ..at(73.0, 43.0, 7.0) }),
        (15.0, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[1.8, 16.4]);
    if (7.5..10.4).contains(&time) {
        let force = eased(7.5, 8.0, time) * (1.0 - eased(9.8, 10.4, time));
        dolphin.at.1 -= 5.0 * force * ((time - 7.5) * 6.5).sin().abs();
        dolphin.heading += 8.0 * force * ((time - 7.5) * 6.5).sin();
        dolphin.tail -= 14.0 * force * ((time - 7.5) * 6.5).sin();
    }
    let head = water.carries(dolphin).place(0.27, 0.175);
    let (on_ice, on_head) = ((ice - 6.0, top - 11.0), (head.0 - 6.0, head.1 - 11.0));
    let greets = (4.8..6.2).contains(&time) || (12.4..14.8).contains(&time) || rides;
    let place = match time {
        6.4..7.0 => thrown(on_ice, on_head, 8.0, part(6.4, 7.0, time)),
        7.0..11.0 => on_head,
        11.0..11.7 => thrown(on_head, on_ice, 9.0, part(11.0, 11.7, time)),
        _ => on_ice,
    };
    let is_up = greets && (time * 5.0) as i32 % 2 == 0 || (6.4..7.0).contains(&time) || (11.0..11.7).contains(&time);
    if ice < 150.0 {
        floe(on, ice, top + 2.0 * bump(time, 11.75, 0.35));
    }
    water.show(on, Dolphin { fin: if (12.6..14.6).contains(&time) { greeting(time) } else { dolphin.fin }, ..dolphin });
    if ice < 150.0 {
        put(on, PENGUIN[usize::from(is_up)], place);
    }
    water.draw(on, Light::Day);
}

/// It comes by on its own.
fn penguin_leaps(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let eye = match time {
        0.4..2.2 => Eye::Wide,
        2.2..4.2 => Eye::Glad,
        _ => Eye::Open,
    };
    water.show(on, Dolphin { eye, ..HOME });
    for (from, x, to) in [(0.3, 116.0, 98.0), (1.5, 44.0, 22.0)] {
        let way = part(from, from + 0.95, time);
        if way > 0.0 && way < 1.0 {
            let place = thrown((x, 54.0), (to, 54.0), 34.0, way);
            put(on, PENGUIN[usize::from((0.3..0.8).contains(&way))], place);
        }
        water.splash(on, x + 5.0, time - from - 0.05, 0.6, DARK);
        water.splash(on, to + 5.0, time - from - 0.9, 0.7, DARK);
    }
    water.draw(on, Light::Day);
}
