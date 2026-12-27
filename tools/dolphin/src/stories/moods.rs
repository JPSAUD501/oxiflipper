// SPDX-License-Identifier: GPL-3.0-only

//! What happens when nobody came for a while.

use crate::{
    dolphin::{Dolphin, Eye},
    motion::{curve, eased, part, path, poses},
    picture::{Ink, Picture, Point},
    props::{CRAB, put, put_mirrored},
    stage::{BED, HOME, Light, SEA, Water, bubble, ground, leaps, leaves, pop, show, under, waves},
    things::{cloud, sun},
};

use super::{DARK, Part, Story, at, beak, below, bump, call, forehead, greeting};

pub const ALL: [Story; 3] = [
    Story {
        name: "Rain",
        anger: [8, 14],
        level: [1, 30],
        weight: 4,
        per_second: 10,
        passive: Part { seconds: 18, draw: rains },
        active: Part { seconds: 5, draw: sun_helps },
    },
    Story {
        name: "Sulk",
        anger: [10, 14],
        level: [1, 30],
        weight: 4,
        per_second: 8,
        passive: Part { seconds: 21, draw: sinks },
        active: Part { seconds: 5, draw: turns_away },
    },
    Story {
        name: "Echo",
        anger: [5, 14],
        level: [1, 30],
        weight: 4,
        per_second: 8,
        passive: Part { seconds: 18, draw: echo },
        active: Part { seconds: 5, draw: is_answered },
    },
];

/// What falls out of a cloud that is so wide. `from` and `to` are when it begins and ends.
fn rain(on: &mut Picture, (x, y): Point, wide: f32, time: f32, [from, to]: [f32; 2]) {
    const COLUMNS: i32 = 7;
    for column in 0..COLUMNS {
        let place = x + wide * 0.8 * (2.0 * column as f32 / (COLUMNS - 1) as f32 - 1.0);
        for drop in 0..3 {
            let age = (time * 1.5 + (column * 5 % 7) as f32 / 7.0 + drop as f32 / 3.0).rem_euclid(1.0);
            let falls = y + 5.0 + (SEA as f32 - y - 5.0) * age;
            // Each of them left the cloud a while ago.
            let left = time - age / 1.5;
            if (from..to).contains(&left) {
                on.line((place, falls), (place - 1.0, falls + 3.0), 1.0, DARK);
            }
        }
    }
}

/// It rains only here, and nowhere else.
fn rains(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 18.0);
    let wet = |eye: Eye, x: f32| Dolphin { eye, nod: -2.0, ..at(x, 45.5, 7.0) };
    let keys = [
        (1.2, HOME),
        (1.9, Dolphin { eye: Eye::Up, nod: 12.0, ..HOME }),
        (3.0, Dolphin { eye: Eye::Up, nod: 12.0, ..HOME }),
        (3.3, wet(Eye::Shut, 73.0)),
        (3.7, wet(Eye::Cross, 73.0)),
        (4.6, wet(Eye::Cross, 73.0)),
        (5.3, wet(Eye::Glad, 40.0)),
        (6.1, Dolphin { eye: Eye::Up, ..at(40.0, 45.0, 7.0) }),
        (6.8, wet(Eye::Cross, 40.0)),
        (7.6, wet(Eye::Glad, 80.0)),
        (8.5, Dolphin { eye: Eye::Up, ..at(80.0, 45.0, 7.0) }),
        (9.0, wet(Eye::Cross, 78.0)),
        // Then it is so.
        (9.8, wet(Eye::Tired, 73.0)),
        (13.6, Dolphin { eye: Eye::Up, nod: 12.0, ..at(73.0, 45.5, 7.0) }),
        (14.7, Dolphin { eye: Eye::Shut, nod: 2.0, ..at(73.0, 45.5, 7.0) }),
        (15.1, Dolphin { eye: Eye::Tired, ..HOME }),
        (15.9, HOME),
    ];
    let hurries = bump(time, 4.95, 0.5) + bump(time, 7.2, 0.5);
    let dolphin = poses(&keys, time).swims(time, 2.5, 12.0 * hurries).blinks(time, &[11.4, 16.8]);
    let x = curve(
        &[
            (0.8, -24.0),
            (2.7, 74.0),
            (5.4, 74.0),
            (6.4, 44.0),
            (7.8, 44.0),
            (8.8, 72.0),
            (13.0, 74.0),
            (14.6, 92.0),
            (15.4, 92.0),
            (17.2, 140.0),
        ],
        time,
    );
    let size = curve(&[(10.4, 19.0), (12.8, 7.0)], time);
    let place = (x, curve(&[(10.4, 11.0), (12.8, 14.0), (15.4, 15.0), (17.2, 4.0)], time));
    rain(on, place, size, time, [2.8, 12.4]);
    water.show(on, dolphin);
    // The last drop knows where to go.
    let nose = beak(at(73.0, 45.5, 7.0));
    let last = part(14.2, 14.7, time);
    if last > 0.0 && last < 1.0 {
        let y = 18.0 + (nose.1 - 20.0) * last * last;
        on.fill(nose.0 as i32 - 5, y as i32, 2, 3, DARK);
    }
    pop(on, (nose.0 - 4.0, nose.1 - 2.0), 1.0, time - 14.7, DARK);
    if (-22.0..150.0).contains(&x) {
        cloud(on, place, size);
    }
    water.draw(on, Light::Day);
}

/// Somebody is there, and the sun is as well.
fn sun_helps(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let x = curve(&[(0.0, -24.0), (0.9, 72.0)], time);
    let size = curve(&[(1.9, 19.0), (3.0, 0.0)], time);
    let up = eased(1.4, 2.3, time) - eased(3.8, 4.7, time);
    let eye = match time {
        0.4..1.1 => Eye::Up,
        1.1..1.9 => Eye::Cross,
        1.9..2.8 => Eye::Up,
        2.8..4.4 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(1.0, 0.0), (1.3, -8.0), (1.8, -8.0), (2.3, 6.0), (3.4, 6.0), (4.0, 0.0)], time);
    if up > 0.0 {
        sun(on, (24.0, 66.0 - 48.0 * up), 8.5, time * 0.8);
    }
    rain(on, (x, 11.0), 19.0, time, [0.9, 1.9]);
    water.show(on, Dolphin { eye, nod: HOME.nod + nod, ..HOME });
    if size > 3.0 {
        cloud(on, (x, 11.0), size);
    }
    water.draw(on, Light::Day);
}

/// A flower that somebody holds by its stem.
pub fn flower(on: &mut Picture, (x, y): Point) {
    on.lines(&[(x, y), (x + 1.0, y + 5.0), (x, y + 10.0)], 1.0, DARK);
    for petal in 0..5 {
        let (sin, cos) = (petal as f32 * std::f32::consts::TAU / 5.0 - 0.3).sin_cos();
        on.disc((x + 0.5 + cos * 2.7, y - 1.0 + sin * 2.7), 2.0, DARK);
    }
    for petal in 0..5 {
        let (sin, cos) = (petal as f32 * std::f32::consts::TAU / 5.0 - 0.3).sin_cos();
        on.disc((x + 0.5 + cos * 2.7, y - 1.0 + sin * 2.7), 1.1, Ink::Light);
    }
    on.disc((x + 0.5, y - 1.0), 1.3, DARK);
}

/// It wants to be left alone, and does not swim: it just sinks. A crab thinks otherwise.
fn sinks(on: &mut Picture, time: f32) {
    const END: f32 = crate::stage::deep_ends(21.0);
    let lies = |eye: Eye, nod: f32| Dolphin { eye, nod, bend: 4.0, fin: 8.0, ..below(40.0, 47.0, 0.0) };
    let goes = |time: f32| {
        let cross = Dolphin { eye: Eye::Cross, nod: -8.0, ..HOME };
        poses(&[(0.0, HOME), (0.3, cross), (1.6, Dolphin { at: (72.0, 78.0), ..cross })], time)
    };
    if time < 2.4 {
        for (one, x) in [70.0, 92.0, 58.0, 82.0, 76.0].into_iter().enumerate() {
            let age = (time - 1.5 - 0.14 * one as f32) * 1.6;
            if (0.0..1.0).contains(&age) {
                bubble(on, (x, SEA as f32 + 1.0 - 5.0 * age), 1.4 + age);
            }
        }
    }
    under(on, time, 21.0, goes, false, |on, time| {
        ground(on, time, &[(122, 12)]);
        let away = Dolphin { at: (0.0, -99.0), ..lies(Eye::Cross, -8.0) };
        let mut keys = vec![
            (0.0, away),
            (0.6, away),
            (0.61, Dolphin { at: (40.0, -34.0), heading: 6.0, ..lies(Eye::Cross, -8.0) }),
            (2.6, lies(Eye::Cross, -8.0)),
            (4.0, lies(Eye::Shut, -8.0)),
            (4.3, lies(Eye::Cross, -8.0)),
            (6.6, lies(Eye::Open, -4.0)),
            (7.6, lies(Eye::Down, -4.0)),
            (8.6, lies(Eye::Shut, -10.0)),
            (9.4, lies(Eye::Cross, -10.0)),
            (12.0, lies(Eye::Open, -6.0)),
            (12.7, lies(Eye::Wide, 0.0)),
            (13.5, lies(Eye::Glad, 0.0)),
            (END - 0.2, lies(Eye::Glad, 0.0)),
        ];
        keys.extend(&leaves(lies(Eye::Glad, 0.0), END)[1..]);
        let dolphin = poses(&keys, time).blinks(time, &[5.8]);
        show(on, dolphin);
        // A little sand, where it comes down.
        for grain in 0..8 {
            let age = time - 2.45;
            if (0.0..0.8).contains(&age) {
                let aside = (grain as f32 - 3.5) * (7.0 + 5.0 * age);
                let up = (3.0 + (grain * 5 % 4) as f32) * (age / 0.8 * std::f32::consts::PI).sin();
                on.fill((42.0 + aside) as i32, (BED as f32 - up) as i32, 1 + grain % 2, 1, DARK);
            }
        }
        // It sighs.
        let sigh = time - 4.1;
        if (0.0..2.4).contains(&sigh) {
            let radius = 3.4 * eased(0.0, 0.5, sigh);
            bubble(on, (68.0 + (sigh * 4.0).sin() * 1.5, 45.0 - 24.0 * (sigh - 0.4).max(0.0)), radius);
        }
        // It comes and looks, goes away, and comes back with something.
        let way = [
            (5.2, 132.0),
            (6.8, 78.0),
            (8.8, 78.0),
            (9.8, 132.0),
            (10.6, 132.0),
            (12.2, 80.0),
            (13.2, 80.0),
            (END + 0.4, 104.0),
        ];
        let x = curve(&way, time);
        let walks = (curve(&way, time + 0.1) - curve(&way, time - 0.1)).abs() > 0.4;
        let taps = (7.6..8.4).contains(&time) || (13.2..14.6).contains(&time);
        let step = if walks {
            (time * 8.0) as usize % 2
        } else if taps {
            (time * 4.0) as usize % 2
        } else {
            0
        };
        let place = (x, BED as f32 - 10.0 - if taps && step == 1 { 1.0 } else { 0.0 });
        if x < 130.0 {
            if (8.9..10.0).contains(&time) { put_mirrored(on, CRAB[step], place) } else { put(on, CRAB[step], place) }
        }
        if time > 10.4 {
            flower(on, (if time < 12.7 { x } else { 79.0 }, BED as f32 - if time < 12.7 { 18.0 } else { 10.0 }));
        }
    });
}

/// With its back to the one who was away for so long.
fn turns_away(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let turn = curve(&[(0.2, 0.0), (1.0, 1.0), (3.4, 1.0), (4.2, 0.0)], time);
    let cos = (turn * std::f32::consts::PI).cos();
    let eye = match time {
        0.1..1.6 => Eye::Cross,
        1.6..2.5 => Eye::Shut,
        2.5..3.3 => Eye::Back,
        3.3..3.8 => Eye::Cross,
        3.8..4.5 => Eye::Tired,
        _ => Eye::Open,
    };
    let nod = curve(&[(0.1, 0.0), (0.5, -8.0), (1.5, -8.0), (1.8, 6.0), (2.6, 0.0), (4.4, 0.0)], time);
    // Seen from the front it is still as wide as it is thick.
    let width = cos.abs().max(0.3);
    water.show(
        on,
        Dolphin {
            eye,
            nod: HOME.nod + nod,
            width,
            faces_left: cos < 0.0,
            at: (HOME.at.0 - 7.0 * turn, HOME.at.1),
            ..HOME
        },
    );
    // That was a snort.
    for (one, up) in [5.0, 0.0, 9.0].into_iter().enumerate() {
        let age = time - 1.75 - 0.12 * one as f32;
        if (0.0..0.7).contains(&age) {
            bubble(on, (36.0 - 26.0 * age, 38.0 - up * age), 1.2 + 2.6 * age);
        }
    }
    water.draw(on, Light::Day);
}

/// A small one far away: how far it is on its leap.
fn far_away(on: &mut Picture, from: f32, to: f32, way: f32) {
    if way > 0.0 && way < 1.0 {
        show(on, Dolphin { eye: Eye::Glad, ..leaps(20.0, from, to, 13.0, way) });
    }
}

/// It calls, and what comes back is only itself. Until it is not.
fn echo(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 18.0);
    let calls = |from: f32| {
        [
            (from - 0.4, HOME),
            (from - 0.15, Dolphin { eye: Eye::Shut, nod: 0.0, ..at(72.0, 46.0, 5.0) }),
            (from, Dolphin { nod: 12.0, mouth: 16.0, ..at(73.0, 44.0, 9.0) }),
            (from + 0.6, Dolphin { nod: 12.0, mouth: 16.0, ..at(73.0, 44.0, 9.0) }),
        ]
    };
    let mut keys = calls(1.4).to_vec();
    keys.extend([(3.2, Dolphin { eye: Eye::Wide, ..HOME }), (4.4, Dolphin { eye: Eye::Tired, ..HOME }), (5.0, HOME)]);
    keys.extend(calls(5.9));
    keys.extend([
        (7.7, Dolphin { eye: Eye::Open, ..HOME }),
        (8.6, Dolphin { eye: Eye::Tired, nod: 0.0, ..at(72.0, 46.0, 3.0) }),
        (9.2, Dolphin { eye: Eye::Shut, nod: -4.0, ..at(72.0, 46.5, 1.0) }),
        (10.0, Dolphin { eye: Eye::Down, nod: -4.0, ..at(72.0, 46.5, 1.0) }),
        (11.3, Dolphin { eye: Eye::Down, nod: -4.0, ..at(72.0, 46.5, 1.0) }),
        (11.6, Dolphin { eye: Eye::Wide, nod: 10.0, ..at(72.0, 44.0, 9.0) }),
        (12.8, Dolphin { eye: Eye::Glad, nod: 10.0, ..HOME }),
        (16.6, Dolphin { eye: Eye::Glad, ..HOME }),
        (17.0, HOME),
    ]);
    let dolphin = poses(&keys, time);
    let fin = if (14.0..15.6).contains(&time) { greeting(time) } else { dolphin.fin };
    let voice = forehead(at(73.0, 44.0, 9.0));
    // The other one is far away, and is behind.
    far_away(on, 100.0, 122.0, part(12.6, 13.6, time));
    far_away(on, 122.0 - 8.0, 134.0, part(14.4, 15.4, time));
    for (x, from) in [(104.0, 12.8), (119.0, 13.4), (118.0, 14.6)] {
        water.splash(on, x, time - from, 0.4, DARK);
    }
    water.show(on, Dolphin { fin, ..dolphin });
    waves(on, voice, 14.0, 32.0, &call(time, 1.4, 3), DARK);
    waves(on, voice, 14.0, 32.0, &call(time, 5.9, 3), DARK);
    // What comes back is less than what it sent.
    waves(on, (134.0, 30.0), 180.0, 24.0, &call(time, 3.0, 2), DARK);
    waves(on, (134.0, 30.0), 180.0, 20.0, &call(time, 7.5, 1), DARK);
    waves(on, (134.0, 34.0), 176.0, 34.0, &call(time, 11.0, 4), DARK);
    let sigh = time - 9.3;
    if (0.0..1.4).contains(&sigh) {
        bubble(on, (103.0 + 5.0 * sigh, 42.0 - 16.0 * sigh), 2.4 * eased(0.0, 0.4, sigh));
    }
    water.draw(on, Light::Day);
}

/// Now there is somebody.
fn is_answered(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let keys = [
        (0.1, HOME),
        (0.3, Dolphin { eye: Eye::Shut, nod: 0.0, ..at(72.0, 46.0, 5.0) }),
        (0.5, Dolphin { nod: 12.0, mouth: 16.0, ..at(73.0, 44.0, 9.0) }),
        (1.3, Dolphin { eye: Eye::Wide, ..HOME }),
        (2.1, Dolphin { eye: Eye::Glad, ..HOME }),
        (4.3, HOME),
    ];
    let dolphin = poses(&keys, time);
    let hops =
        path(&[(3.0, (0.0, 0.0)), (3.3, (0.0, 5.0)), (3.6, (0.0, 0.0)), (3.9, (0.0, 5.0)), (4.2, (0.0, 0.0))], time);
    far_away(on, 100.0, 122.0, part(2.2, 3.2, time));
    water.splash(on, 104.0, time - 2.4, 0.4, DARK);
    water.splash(on, 119.0, time - 3.0, 0.4, DARK);
    water.show(on, Dolphin { at: (dolphin.at.0, dolphin.at.1 - hops.1), ..dolphin });
    waves(on, forehead(at(73.0, 44.0, 9.0)), 14.0, 32.0, &call(time, 0.5, 3), DARK);
    waves(on, (134.0, 34.0), 176.0, 34.0, &call(time, 1.2, 3), DARK);
    water.draw(on, Light::Day);
}
