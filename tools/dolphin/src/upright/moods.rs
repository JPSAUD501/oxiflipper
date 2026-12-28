// SPDX-License-Identifier: GPL-3.0-only

//! When nobody was there for long. Each of them ends a little better than it began.

use super::{
    Story,
    stage::{GROUND, HOME, SEA, Stage, beak, breath, breathes, head, lies, within},
};
use crate::{
    dolphin::{Dolphin, Eye},
    motion::{curve, eased, part, path, poses},
    picture::{Ink, Picture, Point},
    props::{CRAB, put},
    stage::{Light, pop, waves},
    stories::{bump, call, greeting, moods::flower},
    things::{cloud, heart, sun},
};

pub const ALL: [Story; 3] = [
    Story { name: "Rain", per_second: 10, passive: (18, rains), active: (5, sun_helps) },
    Story { name: "Sulk", per_second: 9, passive: (20, sinks), active: (5, turns_away) },
    Story { name: "Echo", per_second: 10, passive: (18, echo), active: (5, is_answered) },
];

const DARK: Ink = Ink::Dark;
const DAY: Light = Light::Day;

/// What falls out of a cloud that is so wide, on the sea and on whoever is in it. `rains` is when it begins and ends.
fn rain(on: &mut Picture, (x, y): Point, wide: f32, time: f32, crown: Point, rains: &[[f32; 2]]) {
    const COLUMNS: i32 = 7;
    const TAKES: f32 = 0.6;
    for column in 0..COLUMNS {
        let place = x + wide * 0.8 * (2.0 * column as f32 / (COLUMNS - 1) as f32 - 1.0);
        let is_over = (place - crown.0).abs() < 11.0;
        let down = if is_over { crown.1.min(SEA as f32) } else { SEA as f32 };
        for drop in 0..3 {
            let age = (time / TAKES + (column * 5 % 7) as f32 / 7.0 + drop as f32 / 3.0).rem_euclid(1.0);
            let falls = y + 6.0 + (SEA as f32 - y - 6.0) * age;
            // Each of them left the cloud a while ago.
            let left = time - age * TAKES;
            if falls < down && rains.iter().any(|[from, to]| (*from..*to).contains(&left)) {
                on.line((place, falls), (place - 1.0, (falls + 3.0).min(down)), 1.0, DARK);
            }
        }
    }
}

/// It rains only here, and nowhere else. Under the water one hides from it, but not for long.
fn rains(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 18.0);
    let wet = |eye: Eye| Dolphin { eye, nod: -62.0, ..HOME }.by(0.0, 2.0);
    let deep = lies(27.0, 90.0, 6.0);
    let keys = [
        (1.2, HOME),
        (1.9, Dolphin { eye: Eye::Up, nod: -34.0, ..HOME }),
        (3.0, Dolphin { eye: Eye::Up, nod: -34.0, ..HOME }),
        (3.3, wet(Eye::Shut)),
        (3.7, wet(Eye::Cross)),
        (4.6, wet(Eye::Cross)),
        (5.8, deep.with(Eye::Glad)),
        (7.2, Dolphin { eye: Eye::Up, nod: 14.0, ..deep }),
        (8.0, deep.with(Eye::Up)),
        (9.0, HOME.with(Eye::Glad)),
        (9.6, wet(Eye::Shut)),
        (10.0, wet(Eye::Cross)),
        // Then it is so.
        (11.0, wet(Eye::Tired)),
        (13.8, Dolphin { eye: Eye::Up, nod: -40.0, ..HOME }),
        (14.7, Dolphin { eye: Eye::Shut, nod: -62.0, ..HOME }),
        (15.1, HOME.with(Eye::Tired)),
        (15.9, HOME),
    ];
    let dolphin = poses(&keys, time).blinks(time, &[12.2, 16.8]);
    let dolphin = if (4.6..9.0).contains(&time) { dolphin } else { stage.treads(dolphin) };
    let x = curve(&[(0.8, -24.0), (2.7, 31.0), (13.0, 31.0), (14.4, 42.0), (15.4, 42.0), (17.2, 82.0)], time);
    let size = curve(&[(10.8, 21.0), (13.2, 8.0)], time);
    let place = (x + (time * 1.1).sin(), 21.0);
    stage.sea(on, DAY);
    rain(on, place, size, time, head(dolphin), &[[2.8, 6.4], [8.8, 12.8]]);
    stage.show(on, dolphin);
    for one in 0..5 {
        breath(on, (47.0, 88.0), time - 5.8 - 0.4 * one as f32, [1.4, 0.0, 2.2][one % 3]);
    }
    // The last drop knows where to go.
    let nose = beak(HOME);
    let last = part(14.1, 14.7, time);
    if last > 0.0 && last < 1.0 {
        on.fill(nose.0 as i32 - 3, (28.0 + (nose.1 - 30.0) * last * last) as i32, 2, 3, DARK);
    }
    pop(on, (nose.0 - 2.0, nose.1 - 2.0), 1.0, time - 14.7, DARK);
    if (-24.0..80.0).contains(&x) {
        cloud(on, place, size);
    }
    stage.surface(on);
}

/// Somebody is there, and the sun is as well.
fn sun_helps(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let x = curve(&[(0.0, -26.0), (0.9, 31.0)], time);
    let size = curve(&[(1.9, 21.0), (2.9, 0.0)], time);
    let up = eased(1.5, 2.6, time) - eased(3.8, 4.7, time);
    let keys = [
        (0.4, HOME),
        (0.8, Dolphin { eye: Eye::Up, nod: -36.0, ..HOME }),
        (1.2, Dolphin { eye: Eye::Cross, nod: -62.0, ..HOME }),
        (1.9, Dolphin { eye: Eye::Up, nod: -44.0, ..HOME }),
        (2.8, Dolphin { eye: Eye::Glad, nod: -30.0, ..HOME }),
        (3.6, Dolphin { eye: Eye::Glad, nod: -30.0, ..HOME }),
        (4.4, HOME),
    ];
    let dolphin = stage.treads(poses(&keys, time));
    if up > 0.0 {
        within(on, 0..SEA, |on| sun(on, (32.0, 74.0 - 48.0 * up), 8.5, time * 0.8));
    }
    stage.sea(on, DAY);
    rain(on, (x, 21.0), 21.0, time, head(dolphin), &[[0.9, 1.9]]);
    stage.show(on, dolphin);
    if size > 3.0 {
        cloud(on, (x, 21.0), size);
    }
    stage.surface(on);
}

/// It wants to be left alone, and does not swim: it just sinks, all the way down. A crab thinks otherwise.
fn sinks(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 20.0);
    let below = lies(25.0, 107.0, -2.0);
    let keys = [
        (0.8, HOME.with(Eye::Open)),
        (1.6, HOME.with(Eye::Tired).by(0.0, 1.0)),
        (2.6, Dolphin { eye: Eye::Tired, nod: -62.0, tail: 0.0, ..HOME }.by(0.0, 6.0)),
        (4.4, Dolphin { eye: Eye::Tired, nod: -10.0, fin: 20.0, ..lies(26.0, 90.0, 22.0) }),
        (5.8, below.with(Eye::Tired)),
        (8.4, below.with(Eye::Down)),
        (9.0, below.with(Eye::Cross)),
        (10.4, below.with(Eye::Tired)),
        (13.4, below.with(Eye::Down)),
        (14.0, below.with(Eye::Wide)),
        (14.8, below.with(Eye::Glad)),
        (16.0, Dolphin { eye: Eye::Glad, nod: 6.0, ..below }),
        (17.6, HOME.with(Eye::Glad)),
        (19.0, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[7.0]);
    dolphin.at.0 += 2.0 * bump(time, 8.85, 0.2);
    stage.sea(on, DAY);
    stage.show(on, if time > 17.8 { stage.treads(dolphin) } else { dolphin });
    // A little sand, where it comes down.
    for grain in 0..8 {
        let age = time - 5.6;
        if (0.0..0.9).contains(&age) {
            let side = grain as f32 * 5.0 + 6.0;
            let up = 16.0 * age * (1.0 - age) * (1.0 + (grain % 3) as f32 * 0.6);
            on.dot((side + (side - 24.0) * age * 0.4) as i32, GROUND - 1 - up as i32, DARK);
        }
    }
    // It sighs.
    breathes(on, (44.0, 98.0), time - 6.4);
    // It comes and looks, goes away, and comes back with something.
    let crab = path(
        &[
            (7.2, (70.0, 108.0)),
            (8.3, (48.0, 108.0)),
            (8.7, (49.0, 108.0)),
            (8.85, (46.0, 108.0)),
            (9.1, (49.0, 108.0)),
            (9.8, (49.0, 108.0)),
            (10.8, (72.0, 108.0)),
            (12.2, (72.0, 108.0)),
            (13.6, (48.0, 108.0)),
            (18.0, (48.0, 108.0)),
            (19.0, (70.0, 108.0)),
        ],
        time,
    );
    if crab.0 < 68.0 {
        let is_walking = ![(8.3, 9.8), (13.6, 18.0)].iter().any(|(from, to)| (*from..*to).contains(&time));
        if time > 11.0 {
            // It holds a flower.
            flower(on, (crab.0 + 1.0, crab.1 - 9.0 + (time * 5.0).sin().round() * eased(14.0, 14.4, time)));
        }
        put(on, CRAB[usize::from(is_walking && (time * 7.0) as i32 % 2 == 0)], crab);
    }
    let grows = curve(&[(14.8, 0.0), (15.2, 5.0), (16.0, 5.0), (16.6, 0.0)], time);
    if grows > 1.0 {
        heart(on, (44.0, 88.0 - 14.0 * eased(14.8, 16.6, time)), grows, DARK);
    }
    stage.splash(on, 27.0, time - 17.0, 0.7, DARK);
    stage.surface(on);
}

/// With its back to the one who was away for so long.
fn turns_away(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let (there, back) = (part(0.3, 0.9, time), part(3.0, 3.6, time));
    let turn = there - back;
    // Seen from the front it is still as wide as it is thick.
    let width = (turn * std::f32::consts::PI).cos().abs().max(0.45);
    let eye = match time {
        0.2..2.2 => Eye::Cross,
        2.2..3.0 => Eye::Back,
        3.0..3.6 => Eye::Tired,
        3.6..4.4 => Eye::Glad,
        _ => Eye::Open,
    };
    // That was a snort.
    let snort = bump(time, 1.5, 0.3);
    let nod = HOME.nod + 26.0 * eased(0.8, 1.2, time) * (1.0 - eased(2.9, 3.1, time)) - 12.0 * snort;
    stage.sea(on, DAY);
    let dolphin = Dolphin { eye, nod, width, faces_left: turn > 0.5, ..HOME }.by(2.0 * turn, 2.0 * snort);
    stage.show(on, stage.treads(dolphin));
    for one in 0..3 {
        let age = (time - 1.5 - 0.12 * one as f32) * 2.0;
        if (0.0..1.0).contains(&age) {
            let (x, y) = (14.0 - 10.0 * age, 44.0 + 3.0 * one as f32);
            on.line((x, y), (x - 4.0 * (1.0 - age), y + 1.0), 1.0, DARK);
        }
    }
    stage.surface(on);
}

/// A small one at the horizon, by the time since its leap began.
fn far_away(on: &mut Picture, stage: &Stage, from: f32, age: f32) {
    let way = age / 1.2;
    if way > 0.0 && way < 1.0 {
        let rise = 4.0 * way * (1.0 - way);
        let small = Dolphin {
            at: (from + 12.0 * way, SEA as f32 + 7.0 - 20.0 * rise),
            heading: 66.0 - 132.0 * way,
            bend: 44.0,
            nod: 0.0,
            tail: 0.0,
            size: 15.0,
            eye: Eye::Glad,
            ..HOME
        };
        within(on, 0..SEA, |on| small.draw(on));
    }
    stage.splash(on, from + 1.0, age - 0.15, 0.4, DARK);
    stage.splash(on, from + 11.0, age - 1.05, 0.4, DARK);
}

/// Before it calls, while it does, and after.
fn calls(at: f32, after: Eye) -> [(f32, Dolphin); 4] {
    [
        (at - 0.35, HOME),
        (at - 0.1, HOME.with(Eye::Shut).by(0.0, 5.0)),
        (at + 0.2, Dolphin { mouth: 16.0, nod: -20.0, ..HOME }.by(0.0, -3.0)),
        (at + 1.1, HOME.with(after)),
    ]
}

/// It calls into the sky, and what comes back is only itself. Until it is not.
fn echo(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 18.0);
    let mut keys = vec![(0.8, HOME)];
    keys.extend(calls(1.4, Eye::Up));
    keys.extend([(4.0, HOME.with(Eye::Tired)), (5.0, HOME)]);
    keys.extend(calls(5.6, Eye::Up));
    keys.extend([
        (8.2, HOME.with(Eye::Tired)),
        (9.4, Dolphin { eye: Eye::Tired, nod: -64.0, ..HOME }.by(0.0, 3.0)),
        // The other one is far away, and is behind.
        (10.8, Dolphin { eye: Eye::Wide, nod: -44.0, ..HOME }),
        (12.4, HOME.with(Eye::Glad)),
        (15.8, HOME),
    ]);
    let dolphin = stage.treads(poses(&keys, time)).blinks(time, &[9.9, 16.8]);
    let fin = if (13.0..14.8).contains(&time) { greeting(time) } else { dolphin.fin };
    stage.sea(on, DAY);
    far_away(on, &stage, 49.0, time - 11.2);
    far_away(on, &stage, 49.0, time - 13.0);
    stage.show(on, Dolphin { fin, ..dolphin });
    for from in [1.5, 5.7] {
        waves(on, (42.0, 44.0), 76.0, 30.0, &call(time, from, 3), DARK);
        // What comes back is less than what it sent.
        waves(on, (52.0, 4.0), 256.0, 26.0, &call(time, from + 1.7, 1), DARK);
    }
    // And this comes from somebody.
    waves(on, (64.0, 40.0), 160.0, 24.0, &call(time, 10.4, 3), DARK);
    let grows = curve(&[(14.4, 0.0), (14.8, 6.0), (15.6, 6.0), (16.0, 0.0)], time);
    if grows > 1.0 {
        heart(on, (40.0, 30.0 - 8.0 * eased(14.4, 16.0, time)), grows, DARK);
    }
    stage.surface(on);
}

/// Now there is somebody.
fn is_answered(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let mut keys = calls(0.5, Eye::Wide).to_vec();
    keys.extend([(2.6, HOME.with(Eye::Glad)), (4.5, HOME)]);
    let dolphin = stage.treads(poses(&keys, time));
    let fin = if (2.8..4.2).contains(&time) { greeting(time) } else { dolphin.fin };
    stage.sea(on, DAY);
    far_away(on, &stage, 49.0, time - 2.0);
    stage.show(on, Dolphin { fin, ..dolphin });
    waves(on, (42.0, 44.0), 76.0, 30.0, &call(time, 0.6, 3), DARK);
    waves(on, (64.0, 36.0), 160.0, 24.0, &call(time, 1.6, 3), DARK);
    stage.surface(on);
}
