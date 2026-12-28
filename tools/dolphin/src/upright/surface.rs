// SPDX-License-Identifier: GPL-3.0-only

//! What happens over the water, by day. There is a lot of sky for all that is thrown, leaps or rises.

use std::f32::consts::{PI, TAU};

use super::{
    Story,
    stage::{
        FLIES, GROUND, HOME, RUNS, SEA, Stage, TURNS, UP, beak, breath, breathes, flies, forehead, head, leaps, lies,
        turns_under, within,
    },
};
use crate::{
    dolphin::{Dolphin, Eye},
    motion::{curve, eased, part, path, poses, thrown},
    picture::{Ink, Picture, Point},
    props::{GULL, NOTE, NOTES, PENGUIN, put, put_mirrored},
    stage::{Light, bubble, rises, splash, waves},
    stories::{bump, call, greeting, surface::hic},
    things::{Bottle, Eyes, ball, boat, bottle, buoy, floe, flying_gull, heart, letter, periscope, spout, sun, whale},
};

pub const ALL: [Story; 12] = [
    Story { name: "Ball", per_second: 12, passive: (15, ball_dances), active: (5, ball_bonks) },
    Story { name: "Gull", per_second: 10, passive: (16, gull_lands), active: (5, gull_passes) },
    Story { name: "Hiccup", per_second: 12, passive: (15, hiccup), active: (5, hiccups) },
    Story { name: "Leap", per_second: 12, passive: (15, leap), active: (5, somersault) },
    Story { name: "Buoy", per_second: 10, passive: (18, buoy_answers), active: (4, calls) },
    Story { name: "Boat", per_second: 10, passive: (14, boat_goes), active: (5, boat_surfs) },
    Story { name: "Letter", per_second: 10, passive: (18, letter_comes), active: (4, hearts) },
    Story { name: "Surf", per_second: 12, passive: (15, surfs), active: (4, hops) },
    Story { name: "Music", per_second: 10, passive: (17, sings), active: (5, dances) },
    Story { name: "Whale", per_second: 10, passive: (18, whale_comes), active: (5, whale_passes) },
    Story { name: "Periscope", per_second: 10, passive: (18, submarine), active: (5, submarine_again) },
    Story { name: "Penguin", per_second: 10, passive: (18, penguin_rides), active: (5, penguin_leaps) },
];

const DARK: Ink = Ink::Dark;
const DAY: Light = Light::Day;

/// A ball falls out of the sky, and it throws it back there.
fn ball_dances(on: &mut Picture, time: f32) {
    const HITS: [f32; 5] = [2.7, 3.7, 4.8, 6.2, 8.5];
    const OVER: [f32; 4] = [14.0, 18.0, 32.0, 72.0];
    let stage = Stage::new(time, 15.0);
    let glad = UP.with(Eye::Glad);
    let keys = [
        (0.9, HOME),
        (1.35, HOME.with(Eye::Wide)),
        (1.9, Dolphin { nod: -58.0, eye: Eye::Down, ..HOME }.by(1.0, 2.0)),
        (2.4, Dolphin { heading: 68.0, nod: -44.0, eye: Eye::Down, ..HOME }.by(2.0, 8.0)),
        (2.7, Dolphin { heading: 78.0, nod: -10.0, eye: Eye::Up, ..HOME }.by(1.0, -3.0)),
        (3.2, UP.with(Eye::Up)),
        (8.5, glad),
        (11.0, glad),
        (11.35, Dolphin { nod: -46.0, eye: Eye::Down, ..HOME }),
        (12.2, HOME.with(Eye::Glad)),
        (13.0, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[13.8]);
    for hit in &HITS[1..] {
        // Down before it comes, up to meet it, and it gives way.
        dolphin.at.1 += 4.0 * bump(time, hit - 0.24, 0.22) + 3.0 * bump(time, hit + 0.16, 0.15);
        dolphin.tail -= 16.0 * bump(time, hit + 0.15, 0.3);
    }
    // For the last one it waits, and it takes a while.
    if (6.9..8.2).contains(&time) {
        dolphin.eye = if (7.5..7.7).contains(&time) { Eye::Shut } else { Eye::Wide };
    }
    if (8.8..11.0).contains(&time) {
        // It has to work for it.
        let turn = (time - 8.8) * 5.0;
        dolphin.heading += turn.sin() * 5.0;
        dolphin.tail += turn.cos() * 12.0 - 12.0;
    }
    let on_beak = |dolphin: Dolphin| {
        let (x, y) = beak(dolphin);
        (x, y - 6.5)
    };
    let floats = (53.0, SEA as f32 - 4.0);
    let place = match time {
        ..1.45 => thrown((56.0, -8.0), floats, 1.0, part(0.7, 1.45, time)),
        1.45..2.7 => (floats.0, stage.holds(floats.0, 5.0) - 5.0 + 6.0 * bump(time, 1.55, 0.3)),
        2.7..8.5 => {
            let hit = HITS.iter().rposition(|hit| *hit <= time).unwrap_or(0);
            let from = if hit == 0 { floats } else { on_beak(UP) };
            thrown(from, on_beak(UP), OVER[hit], part(HITS[hit], HITS[hit + 1], time))
        }
        8.5..11.1 => on_beak(dolphin),
        11.1..11.8 => thrown(on_beak(UP), (54.0, floats.1), 4.0, part(11.1, 11.8, time)),
        _ => (54.0 + 22.0 * eased(12.0, 14.0, time), stage.holds(54.0, 5.0) - 5.0),
    };
    let turns = curve(&[(0.7, 0.0), (1.45, 0.4), (2.7, 0.5), (8.5, 3.6), (11.0, 3.6), (11.8, 4.1), (14.0, 4.8)], time);
    stage.sea(on, DAY);
    stage.show(on, stage.treads(dolphin));
    ball(on, place, turns);
    stage.splash(on, 53.0, time - 1.45, 0.9, DARK);
    stage.splash(on, 54.0, time - 11.75, 0.7, DARK);
    stage.surface(on);
}

/// Somebody else throws it.
fn ball_bonks(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let keys = [
        (0.55, HOME),
        (0.7, Dolphin { eye: Eye::Shut, nod: -70.0, ..HOME }.by(0.0, 6.0)),
        (1.1, HOME.with(Eye::Wide).by(0.0, -2.0)),
        (2.1, Dolphin { eye: Eye::Down, nod: -58.0, ..HOME }),
        (3.0, HOME.with(Eye::Glad)),
        (4.4, HOME),
    ];
    stage.sea(on, DAY);
    stage.show(on, stage.treads(poses(&keys, time)));
    let (floats, top) = (SEA as f32 - 4.0, (33.0, 36.0));
    let place = match time {
        ..0.6 => thrown((4.0, -10.0), top, 1.0, part(0.0, 0.6, time)),
        0.6..1.6 => thrown(top, (53.0, floats), 20.0, part(0.6, 1.6, time)),
        _ => (53.0 + 24.0 * eased(2.0, 4.0, time), stage.holds(53.0, 5.0) - 5.0 + 5.0 * bump(time, 1.7, 0.3)),
    };
    ball(on, place, time * 0.7);
    stage.splash(on, 53.0, time - 1.6, 0.9, DARK);
    stage.surface(on);
}

/// A gull thinks that it is a post. It is a fountain.
fn gull_lands(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 16.0);
    let keys = [
        (1.2, HOME),
        (1.6, Dolphin { eye: Eye::Up, nod: -40.0, ..HOME }),
        (2.5, HOME.with(Eye::Wide)),
        (2.8, HOME.with(Eye::Wide).by(0.0, 5.0)),
        (3.3, HOME.with(Eye::Up).by(0.0, 1.0)),
        (5.0, HOME.with(Eye::Tired).by(0.0, 1.0)),
        (6.2, HOME.with(Eye::Tired).by(0.0, 1.0)),
        (6.7, HOME.with(Eye::Shut).by(0.0, 7.0)),
        (7.0, HOME.with(Eye::Shut).by(0.0, -2.0)),
        (8.4, Dolphin { eye: Eye::Glad, mouth: 22.0, ..HOME }),
        (9.8, Dolphin { eye: Eye::Glad, mouth: 0.0, ..HOME }),
        (10.4, Dolphin { eye: Eye::Up, nod: -30.0, ..HOME }),
        (12.6, HOME.with(Eye::Down)),
        (13.6, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[4.2, 14.8]);
    if (8.4..9.8).contains(&time) {
        dolphin.mouth *= 0.5 + 0.5 * (time * 22.0).sin().abs();
        dolphin.at.1 += (time * 22.0).sin();
    }
    let blows = head(dolphin);
    let high = 25.0 * eased(6.85, 7.15, time) * (1.0 - eased(8.1, 8.7, time));
    stage.sea(on, DAY);
    spout(on, blows, high, time);
    stage.show(on, stage.treads(dolphin));
    // Its feet are under the ninth dot of the drawing.
    let stands = (blows.0 - 8.0, blows.1 - 12.0);
    match time {
        0.7..2.7 => {
            let keys = [(0.7, (80.0, 14.0)), (1.8, (52.0, 18.0)), (2.3, (43.0, 22.0)), (2.7, (blows.0, blows.1 - 9.0))];
            let flap = curve(&[(1.4, 1.0), (1.8, 0.3), (2.3, 1.0)], time);
            flying_gull(on, path(&keys, time), (time * 13.0).sin() * flap);
        }
        2.7..6.9 => {
            // It looks around.
            if (3.9..4.6).contains(&time) || (5.4..5.8).contains(&time) {
                put_mirrored(on, GULL, (stands.0 + 2.0, stands.1));
            } else {
                put(on, GULL, stands);
            }
        }
        6.9..8.2 => {
            // It did not come here to be on a fountain.
            let shakes = (time * 24.0).sin();
            put(on, GULL, (stands.0 + shakes, stands.1 - high + 2.0 * (time * 9.0).sin()));
        }
        8.2..10.4 => {
            let from = (blows.0, blows.1 - 32.0);
            flying_gull(on, path(&[(8.2, from), (8.8, (24.0, 22.0)), (10.4, (-20.0, 8.0))], time), (time * 17.0).sin());
        }
        _ => {}
    }
    // A feather is all that stays.
    if (8.2..15.4).contains(&time) {
        let fall = part(8.2, 12.6, time);
        let x = 50.0 + (fall * 19.0).sin() * 8.0 * (1.0 - fall * 0.5) + 24.0 * eased(13.0, 15.4, time);
        let y = if fall < 1.0 { 14.0 + 42.0 * fall } else { stage.water.float(50.0) - 2.0 };
        let lean = (fall * 19.0).cos() * 2.0 * (1.0 - fall);
        on.line((x - 4.0, y - lean), (x + 4.0, y + lean), 2.0, DARK);
        on.dot(x as i32, y as i32, Ink::Light);
        on.line((x + 4.0, y + lean), (x + 6.0, y + lean * 1.4), 1.0, DARK);
    }
    stage.surface(on);
}

fn gull_passes(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let eye = match time {
        0.4..1.4 => Eye::Up,
        1.4..2.5 => Eye::Back,
        2.5..4.4 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(0.4, -52.0), (0.9, -24.0), (1.7, -16.0), (2.6, -52.0)], time);
    let fin = if (2.5..4.2).contains(&time) { greeting(time) } else { HOME.fin };
    stage.sea(on, DAY);
    stage.show(on, stage.treads(Dolphin { eye, nod, fin, ..HOME }));
    if time < 2.9 {
        let place = path(&[(0.0, (82.0, 34.0)), (0.9, (52.0, 24.0)), (1.6, (32.0, 23.0)), (2.9, (-20.0, 12.0))], time);
        flying_gull(on, place, (time * 13.0).sin() * curve(&[(0.8, 1.0), (1.2, 0.2), (1.7, 0.2), (2.0, 1.0)], time));
    }
    stage.surface(on);
}

/// It holds its breath, and that helps. Or not.
fn hiccup(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 15.0);
    let small = [(1.2, 6.0), (2.4, 9.0), (3.6, 13.0)];
    let keys = [
        (4.5, HOME.with(Eye::Tired)),
        (4.9, Dolphin { eye: Eye::Wide, nod: -20.0, mouth: 16.0, ..HOME }.by(0.0, -4.0)),
        (5.2, Dolphin { eye: Eye::Shut, fin: 60.0, ..HOME }),
        (6.2, Dolphin { eye: Eye::Shut, fin: 60.0, heading: 62.0, nod: -36.0, size: 52.0, ..HOME }.by(2.0, 18.0)),
        (8.0, Dolphin { eye: Eye::Shut, fin: 60.0, heading: 62.0, nod: -36.0, size: 52.0, ..HOME }.by(2.0, 18.0)),
        (8.7, HOME),
        (9.1, HOME.with(Eye::Back)),
        (9.5, HOME.with(Eye::Glad)),
        (10.4, HOME.with(Eye::Glad)),
        (10.55, Dolphin { eye: Eye::Wide, mouth: 26.0, nod: -10.0, ..UP }.by(0.0, -14.0)),
        (11.0, Dolphin { eye: Eye::Wide, mouth: 26.0, nod: -20.0, tail: -26.0, ..UP }.by(1.0, -34.0)),
        (11.2, Dolphin { eye: Eye::Wide, mouth: 20.0, nod: -40.0, tail: 10.0, ..HOME }.by(1.0, -34.0)),
        (11.75, Dolphin { eye: Eye::Shut, heading: 66.0, nod: -40.0, size: 54.0, ..HOME }.by(1.0, 16.0)),
        (12.4, HOME.with(Eye::Tired).by(0.0, -3.0)),
        (12.9, HOME.with(Eye::Glad)),
        (14.0, HOME),
    ];
    let mut dolphin = if time < 4.4 { HOME } else { poses(&keys, time) };
    stage.sea(on, DAY);
    for (moment, high) in small {
        hops_up(on, &stage, &mut dolphin, time - moment, high);
    }
    if (6.2..8.0).contains(&time) {
        // It is not easy.
        dolphin.at.0 += if (time * 12.0) as i32 % 4 < 2 { 0.0 } else { 1.0 };
    }
    let dolphin = stage.treads(dolphin);
    let (x, y) = beak(dolphin);
    breathes(on, (30.0, 92.0), time - 11.8);
    stage.show(on, dolphin);
    for one in 0..6 {
        breath(on, (x + 2.0, y), time - 6.1 - 0.3 * one as f32, [1.2, 2.0, 0.0][one % 3]);
    }
    stage.splash(on, 30.0, time - 10.5, 1.2, DARK);
    stage.splash(on, 28.0, time - 11.5, 1.4, DARK);
    stage.surface(on);
}

/// What one hiccup does: it throws the dolphin up, and a bubble comes out.
fn hops_up(on: &mut Picture, stage: &Stage, dolphin: &mut Dolphin, age: f32, high: f32) {
    let up = hic(age, 0.0, high);
    dolphin.at.1 -= up;
    dolphin.nod += up * 1.6;
    dolphin.mouth += up * 1.8;
    match age {
        0.0..0.45 => dolphin.eye = Eye::Wide,
        0.45..0.95 => dolphin.eye = Eye::Tired,
        _ => {}
    }
    if (0.1..1.0).contains(&age) {
        bubble(on, (46.0 + 6.0 * age, 44.0 - 30.0 * age), 1.4 + high * 0.17);
    }
    stage.splash(on, 27.0, age - 0.3, high / 13.0, DARK);
}

fn hiccups(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let mut dolphin = HOME.with(if (3.0..4.4).contains(&time) { Eye::Glad } else { Eye::Open });
    stage.sea(on, DAY);
    for (moment, high) in [(0.3, 7.0), (1.1, 11.0), (1.9, 18.0)] {
        hops_up(on, &stage, &mut dolphin, time - moment, high);
    }
    stage.show(on, stage.treads(dolphin));
    stage.surface(on);
}

/// The sun comes up, and it has to say hello.
fn leap(on: &mut Picture, time: f32) {
    const FIRST: f32 = 3.0;
    const AGAIN: f32 = FIRST + RUNS + FLIES + TURNS;
    let stage = Stage::new(time, 15.0);
    let up = eased(0.6, 2.8, time) - eased(11.4, 13.4, time);
    if up > 0.0 {
        within(on, 0..SEA, |on| sun(on, (13.0, 70.0 - 46.0 * up), 6.5, time * 0.5));
    }
    stage.sea(on, DAY);
    let dolphin = match time - FIRST {
        ..0.0 => {
            let looks = eased(1.6, 2.1, time);
            let eye = if looks > 0.5 { Eye::Back } else { Eye::Open };
            stage.treads(Dolphin { eye, nod: HOME.nod + 24.0 * looks * (1.0 - eased(2.6, 3.0, time)), ..HOME })
        }
        age @ 0.0..2.0 => leaps(age, 40.0),
        // It does not come home yet, but goes for one more.
        age @ 2.0..3.3 => turns_under(flies(1.0, 40.0), flies(0.0, 27.0), (age - 2.0) / TURNS),
        _ => {
            let dolphin = leaps(time - AGAIN + RUNS, 27.0);
            let eye = if time < 12.4 { dolphin.eye } else { Eye::Open };
            stage.treads(dolphin).with(eye).blinks(time, &[13.4])
        }
    };
    stage.show(on, dolphin);
    stage.sprays(on, time - FIRST - RUNS, DAY);
    stage.sprays(on, time - AGAIN, DAY);
    breathes(on, (44.0, 100.0), time - FIRST - 2.0);
    breathes(on, (44.0, 100.0), time - AGAIN - 1.5);
    stage.surface(on);
}

/// Once around itself, backwards.
fn somersault(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let mut dolphin = leaps(time - 0.1, 30.0);
    let flight = part(0.1 + RUNS, 0.1 + RUNS + FLIES, time);
    if flight < 1.0 {
        dolphin.heading += 360.0 * eased(0.2, 0.8, flight);
    } else {
        dolphin = stage.treads(dolphin).with(if time < 4.5 { Eye::Glad } else { Eye::Open });
    }
    stage.sea(on, DAY);
    stage.show(on, dolphin);
    stage.sprays(on, time - 0.1 - RUNS, DAY);
    breathes(on, (44.0, 100.0), time - 2.0);
    stage.surface(on);
}

/// It lies at a chain in the deep, sends its signal into the world, and for once somebody answers.
fn buoy_answers(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 18.0);
    let x = curve(&[(0.8, 80.0), (3.4, 53.0), (13.0, 53.0), (15.6, 80.0)], time);
    let keys = [
        (3.6, HOME),
        (4.8, Dolphin { eye: Eye::Wide, nod: -40.0, ..HOME }),
        (6.4, HOME.with(Eye::Back)),
        (6.9, HOME),
        (7.3, HOME.with(Eye::Shut).by(0.0, 5.0)),
        (7.6, Dolphin { eye: Eye::Open, nod: -26.0, mouth: 16.0, ..HOME }.by(0.0, -3.0)),
        (8.6, HOME),
        (9.4, HOME.with(Eye::Glad)),
        (15.8, HOME),
    ];
    let dolphin = stage.treads(poses(&keys, time)).blinks(time, &[2.2, 16.6]);
    let is_lit = [4.0, 4.5, 9.0, 9.3, 9.6, 10.4, 11.0].iter().any(|at| (*at..at + 0.2).contains(&time));
    stage.sea(on, DAY);
    let place = (x, stage.holds(x, 9.0));
    for link in (0..60).filter(|link| link % 4 != 3) {
        let down = link as f32 / 60.0;
        let aside = (down * PI).sin() * 4.0 * (time * 0.9).sin();
        on.dot((x + aside) as i32, place.1 as i32 + 4 + (down * (GROUND as f32 - place.1 - 4.0)) as i32, DARK);
    }
    let tip = buoy(on, place, (time * 2.2).sin() * 5.0, is_lit);
    stage.show(on, dolphin);
    for from in [4.0, 9.0] {
        waves(on, tip, 165.0, 34.0, &call(time, from, 3), DARK);
    }
    waves(on, forehead(dolphin), 70.0, 28.0, &call(time, 7.6, 3), DARK);
    // Now both of them at the same time.
    let grows = curve(&[(10.3, 0.0), (10.7, 8.0), (11.0, 7.0), (11.3, 8.0), (12.1, 8.0), (12.4, 0.0)], time);
    if grows > 1.0 {
        heart(on, (32.0, 24.0 - 6.0 * eased(10.3, 12.4, time)), grows, DARK);
    }
    stage.surface(on);
}

/// It calls the sky, and the call comes back.
fn calls(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 4.0);
    let keys = [
        (0.1, HOME),
        (0.35, HOME.with(Eye::Shut).by(0.0, 5.0)),
        (0.6, Dolphin { mouth: 16.0, ..UP }.by(0.0, 1.0)),
        (1.4, UP.with(Eye::Wide)),
        (2.6, HOME.with(Eye::Glad)),
        (3.5, HOME),
    ];
    let dolphin = stage.treads(poses(&keys, time));
    stage.sea(on, DAY);
    stage.show(on, dolphin);
    waves(on, beak(dolphin), 88.0, 32.0, &call(time, 0.6, 3), DARK);
    waves(on, (32.0, 0.0), 270.0, 34.0, &call(time, 1.7, 3), DARK);
    stage.surface(on);
}

/// There is no wind, so the boat needs somebody.
fn boat_goes(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 14.0);
    let x = curve(&[(0.8, 84.0), (4.0, 46.0), (7.1, 46.0), (7.6, 50.0), (8.6, 66.0), (10.0, 86.0)], time);
    let there = HOME.by(-9.0, 0.0);
    let keys = [
        (1.6, HOME),
        (3.4, there),
        (4.8, Dolphin { eye: Eye::Up, ..there }),
        (5.6, Dolphin { eye: Eye::Back, ..there }),
        (6.2, there),
        // A deep breath, and out with it.
        (6.8, Dolphin { eye: Eye::Shut, nod: -20.0, bend: 4.0, mouth: 10.0, ..there }.by(-3.0, -5.0)),
        (7.1, Dolphin { eye: Eye::Shut, nod: -62.0, mouth: 14.0, ..there }.by(2.0, 1.0)),
        (8.4, Dolphin { eye: Eye::Shut, nod: -62.0, mouth: 14.0, ..there }.by(2.0, 1.0)),
        (8.7, there.with(Eye::Glad)),
        (11.2, HOME.with(Eye::Glad)),
        (12.4, HOME),
    ];
    let dolphin = stage.treads(poses(&keys, time)).blinks(time, &[2.6, 13.0]);
    let fin = if (9.0..10.6).contains(&time) { greeting(time) } else { dolphin.fin };
    let lean = (time * 2.0).sin() * 3.0 + 9.0 * bump(time, 7.7, 0.8);
    stage.sea(on, DAY);
    boat(on, (x, stage.holds(x, 12.0)), lean, time > 8.4 && (time * 5.0) as i32 % 2 == 0);
    stage.show(on, Dolphin { fin, ..dolphin });
    if (7.1..8.4).contains(&time) {
        for (one, up) in [-9.0, -2.0, -6.0].into_iter().enumerate() {
            let age = ((time - 7.1) * 2.2 + one as f32 * 0.33).fract();
            let from = 36.0 + 18.0 * age;
            on.line((from, 52.0 + up), (from + 7.0 * (1.0 - age), 52.0 + up - age), 1.0, DARK);
        }
    }
    stage.surface(on);
}

/// The next one has more luck, and rides on a wave.
fn boat_surfs(on: &mut Picture, time: f32) {
    let middle = 108.0 - 36.0 * time;
    let mut stage = Stage::new(time, 5.0);
    stage.water = stage.water.with_swell(middle, 24.0 * eased(0.0, 0.5, time) * (1.0 - eased(4.0, 4.6, time)), 40.0);
    let eye = match time {
        0.4..1.2 => Eye::Wide,
        1.2..2.2 => Eye::Up,
        2.2..4.3 => Eye::Glad,
        _ => Eye::Open,
    };
    stage.sea(on, DAY);
    let boat_at = middle - 11.0;
    if boat_at > -20.0 {
        boat(on, (boat_at, stage.water.float(boat_at) - 1.0), 20.0, true);
    }
    stage.show(on, rises(stage.treads(HOME.with(eye)), &stage.water));
    stage.surface(on);
}

/// A bottle with a letter in it. It is for whoever holds the device.
fn letter_comes(on: &mut Picture, time: f32) {
    const MOUTH: i32 = 40;
    let stage = Stage::new(time, 18.0);
    let keys = [
        (2.4, HOME),
        (3.4, Dolphin { eye: Eye::Down, nod: -58.0, ..HOME }),
        (4.3, Dolphin { eye: Eye::Down, nod: -50.0, ..HOME }.by(-2.0, 0.0)),
        (4.6, Dolphin { eye: Eye::Shut, nod: -66.0, ..HOME }.by(0.0, 1.0)),
        (4.9, Dolphin { eye: Eye::Wide, nod: -40.0, ..HOME }.by(-4.0, 0.0)),
        (5.8, Dolphin { eye: Eye::Up, nod: -34.0, ..HOME }.by(-4.0, 2.0)),
        (7.4, Dolphin { eye: Eye::Glad, nod: -34.0, ..HOME }.by(-4.0, 2.0)),
        (10.6, Dolphin { eye: Eye::Glad, nod: -40.0, ..HOME }.by(-4.0, 2.0)),
        (11.8, HOME.by(-4.0, 0.0)),
        (12.3, Dolphin { nod: -60.0, ..HOME }.by(1.0, 0.0)),
        (13.0, HOME.with(Eye::Glad)),
        (15.2, HOME),
    ];
    let x = curve(&[(0.8, 78.0), (3.8, 53.0), (12.2, 53.0), (13.0, 58.0), (15.4, 82.0)], time);
    let state = if (4.75..11.5).contains(&time) { Bottle::Empty } else { Bottle::Closed };
    let lean = 95.0 + (time * 2.0).sin() * 4.0 - 8.0 * bump(time, 4.75, 0.3);
    stage.sea(on, DAY);
    stage.show(on, stage.treads(poses(&keys, time)).blinks(time, &[1.8, 16.4]));
    // The cork flies.
    let cork = part(4.75, 6.2, time);
    if cork > 0.0 && cork < 1.0 {
        let (x, y) = thrown((52.0, 38.0), (59.0, 57.0), 32.0, cork);
        on.fill(x as i32, y as i32, 4, 3, DARK);
    }
    stage.splash(on, 59.0, time - 6.15, 0.5, DARK);
    let up = eased(5.2, 6.1, time) - eased(10.6, 11.4, time);
    if up > 0.0 {
        let wide = 24.0 * (eased(6.1, 6.8, time) - eased(9.9, 10.6, time));
        let beat = 1.6 * (bump(time, 7.8, 0.25) + bump(time, 8.5, 0.25) + bump(time, 9.2, 0.25));
        // What is still in the neck of the bottle is not seen.
        within(on, 0..MOUTH, |on| letter(on, (52.0 - 17.0 * up, 50.0 - 25.0 * up), wide, beat));
    }
    bottle(on, (x, stage.holds(x, 5.0) - 3.0), lean, state);
    stage.surface(on);
}

fn hearts(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 4.0);
    let eye = if (0.2..3.4).contains(&time) { Eye::Glad } else { Eye::Open };
    let force = eased(0.2, 0.6, time) * (1.0 - eased(2.6, 3.2, time));
    let bob = (time * 6.0).sin() * force;
    stage.sea(on, DAY);
    stage.show(on, Dolphin { eye, nod: HOME.nod + 6.0 * bob, tail: HOME.tail - 10.0 * bob, ..HOME });
    for (one, (x, size)) in [(46.0, 4.0), (54.0, 6.0), (40.0, 3.4), (50.0, 4.6)].into_iter().enumerate() {
        let age = time - 0.3 - 0.45 * one as f32;
        if (0.0..2.0).contains(&age) {
            let grows = eased(0.0, 0.4, age) * (1.0 - eased(1.6, 2.0, age));
            heart(on, (x + (age * 4.0).sin() * 3.0 - 5.0 * age, 42.0 - 14.0 * age), size * grows, DARK);
        }
    }
    stage.surface(on);
}

/// The wave of the day. It goes up as high as the sky has room.
fn surfs(on: &mut Picture, time: f32) {
    let middle = curve(&[(0.6, -70.0), (3.6, 14.0), (5.4, 22.0), (7.6, 14.0), (8.8, 24.0), (12.0, 140.0)], time);
    let high = curve(&[(0.6, 14.0), (3.6, 27.0), (8.8, 27.0), (12.0, 12.0)], time);
    let mut stage = Stage::new(time, 15.0);
    // While it rides, the sea runs under it: four times as far as it would.
    stage.water = stage.water.runs(6.0 * eased(2.0, 10.5, time)).with_swell(middle, high, 66.0);
    let rides = |eye: Eye| Dolphin { eye, fin: 74.0, heading: 68.0, nod: -44.0, ..HOME };
    let keys = [
        (0.8, HOME),
        (1.4, HOME.with(Eye::Back)),
        (2.2, HOME.with(Eye::Wide)),
        (3.4, rides(Eye::Open).by(4.0, 0.0)),
        (5.0, rides(Eye::Glad).by(6.0, 0.0)),
        (9.0, rides(Eye::Glad).by(4.0, 0.0)),
        (11.0, HOME.with(Eye::Glad)),
        (13.0, HOME),
    ];
    let mut dolphin = rises(stage.treads(poses(&keys, time)), &stage.water).blinks(time, &[13.8]);
    // In the middle of it, a hop over its own wave.
    let trick = part(6.0, 7.2, time);
    if trick > 0.0 && trick < 1.0 {
        dolphin.at.1 -= 36.0 * trick * (1.0 - trick);
        dolphin.heading += 24.0 * (PI * trick).cos() * (PI * trick).sin();
        dolphin.tail -= 20.0 * (PI * trick).sin();
    }
    stage.sea(on, DAY);
    stage.show(on, dolphin);
    // The crest of it breaks.
    let foam = eased(2.0, 3.2, time) * (1.0 - eased(8.8, 9.6, time));
    if foam > 0.0 {
        for one in 0..8 {
            let age = (time * 1.7 + one as f32 * 0.21).fract();
            let x = middle + 20.0 + 24.0 * age + (one % 3) as f32 * 3.0;
            let y = stage.water.surface(x as i32) as f32 - 3.0 - 9.0 * age * (1.0 - age) * 4.0 * foam;
            on.fill(x as i32, y as i32, 1 + one % 2, 1 + one % 2, DARK);
        }
    }
    let crest = stage.water.surface(30);
    splash(on, 28.0, crest, time - 6.05, 0.8, DARK);
    splash(on, 30.0, crest, time - 7.1, 1.0, DARK);
    stage.surface(on);
}

/// A small one, on the back of which it jumps.
fn hops(on: &mut Picture, time: f32) {
    let mut stage = Stage::new(time, 4.0);
    stage.water = stage.water.with_swell(-50.0 + 52.0 * time, 14.0, 32.0);
    let hop = part(1.5, 2.4, time);
    let mut dolphin = rises(stage.treads(HOME), &stage.water);
    dolphin.at.1 -= 84.0 * hop * (1.0 - hop);
    dolphin.nod += 60.0 * hop * (1.0 - hop);
    dolphin.eye = if (0.8..3.4).contains(&time) { Eye::Glad } else { Eye::Open };
    stage.sea(on, DAY);
    stage.show(on, dolphin);
    stage.splash(on, 27.0, time - 1.7, 0.9, DARK);
    stage.splash(on, 27.0, time - 2.35, 1.1, DARK);
    stage.surface(on);
}

/// It goes straight up, for there is more room there than at the side.
fn note(on: &mut Picture, (x, y): Point, age: f32, is_pair: bool) {
    if (0.0..2.3).contains(&age) {
        let place = (x + 2.0 * age + (age * 4.0).sin() * 4.0, y - 16.0 * age);
        put(on, if is_pair { NOTES } else { NOTE }, place);
    }
}

/// It sings with all its heart, until one note goes wrong. That one is so heavy that it falls to the ground of the sea.
fn sings(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 17.0);
    let is_singing = (0.9..6.3).contains(&time) || (10.2..14.4).contains(&time);
    let loud = if time > 9.0 { 1.4 } else { 1.0 };
    let beat = (time * TAU / 0.9).sin() * loud;
    let force = eased(0.9, 1.5, time) * (1.0 - eased(5.9, 6.3, time))
        + eased(10.2, 10.8, time) * (1.0 - eased(13.6, 14.4, time));
    let eye = match time {
        0.8..6.4 | 10.0..12.0 => Eye::Shut,
        6.4..7.3 => Eye::Wide,
        7.3..9.0 => Eye::Down,
        9.0..9.6 => Eye::Back,
        12.0..15.0 => Eye::Glad,
        _ => Eye::Open,
    };
    let mouth = if is_singing { 10.0 + 9.0 * beat } else { 0.0 };
    let nod = curve(&[(6.3, 0.0), (6.6, -8.0), (8.8, -14.0), (9.6, 0.0)], time);
    stage.sea(on, DAY);
    let dolphin = Dolphin {
        eye,
        nod: HOME.nod + (24.0 + 7.0 * beat) * force + nod,
        tail: HOME.tail - 11.0 * beat * force,
        mouth: mouth * force,
        ..HOME
    };
    stage.show(on, dolphin.blinks(time, &[16.0]));
    for one in 0..5 {
        note(on, (42.0, 42.0), time - 1.2 - 0.9 * one as f32, one % 2 == 1);
    }
    for one in 0..6 {
        note(on, (36.0 + 6.0 * (one % 2) as f32, 42.0), time - 10.5 - 0.78 * one as f32, one % 2 == 0);
    }
    let sour = part(5.7, 6.5, time);
    if sour > 0.0 && time < 10.4 {
        // It hangs in the air for a moment, tips over, falls, and sinks more slowly than it fell.
        let fall = 62.0 * (time - 6.5).max(0.0).powi(2);
        let sinks = curve(&[(7.28, 58.0), (7.6, 68.0), (9.0, 109.0), (9.8, 109.0), (10.4, 121.0)], time);
        let y = if time < 7.28 { (42.0 - 18.0 * sour + fall).min(58.0) } else { sinks };
        let place = (47.0 + 7.0 * sour + if time > 7.4 { (time * 4.0).sin() * 2.0 } else { 0.0 }, y);
        if fall > 0.0 {
            let falls: Vec<&str> = NOTE.iter().rev().copied().collect();
            within(on, 0..GROUND, |on| {
                for (row, line) in (0..).zip(&falls) {
                    for (column, _) in (0..).zip(line.bytes()).filter(|(_, letter)| *letter == b'#') {
                        on.dot(place.0 as i32 + column, place.1 as i32 + row, DARK);
                    }
                }
            });
        } else {
            put(on, NOTE, place);
        }
    }
    stage.splash(on, 57.0, time - 7.2, 1.0, DARK);
    breathes(on, (57.0, 80.0), time - 7.5);
    stage.surface(on);
}

fn dances(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let force = eased(0.1, 0.5, time) * (1.0 - eased(3.8, 4.4, time));
    let (sin, cos) = (time * TAU / 0.8).sin_cos();
    stage.sea(on, DAY);
    stage.show(
        on,
        Dolphin {
            heading: HOME.heading + 9.0 * sin * force,
            bend: HOME.bend - 12.0 * sin * force,
            tail: HOME.tail - 22.0 * sin * force,
            nod: HOME.nod + (14.0 + 12.0 * cos) * force,
            fin: 40.0 + 34.0 * sin.abs() * force,
            mouth: 14.0 * cos.abs() * force,
            eye: if force > 0.0 { Eye::Glad } else { Eye::Open },
            ..HOME
        }
        .by(3.0 * sin * force, -5.0 * cos.abs() * force),
    );
    for one in 0..6 {
        let x = [44.0, 6.0, 48.0, 2.0, 40.0, 10.0][one];
        note(on, (x, 44.0), time - 0.3 - 0.44 * one as f32, one % 2 == 0);
    }
    stage.surface(on);
}

/// Something large comes up under it, and lifts it out of the sea and into the sky.
fn whale_comes(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 18.0);
    let x = curve(&[(0.8, -62.0), (3.2, 15.0), (12.0, 15.0), (14.8, 152.0)], time);
    let top = curve(&[(2.6, 106.0), (5.0, 51.0), (5.5, 53.0), (10.2, 53.0), (12.4, 104.0)], time);
    let high = 26.0 * (eased(6.8, 7.4, time) - eased(9.3, 10.0, time));
    // It stands in the water, and lies on what comes up under it.
    let down = eased(3.2, 4.8, time) - eased(10.6, 12.2, time);
    let keys = [
        (1.0, HOME),
        (1.6, Dolphin { eye: Eye::Down, nod: -66.0, ..HOME }),
        (3.0, HOME.with(Eye::Wide)),
        (4.8, Dolphin { fin: 60.0, ..lies(34.0, 66.0, 4.0).with(Eye::Wide) }),
        (5.6, Dolphin { fin: 60.0, nod: -8.0, ..lies(34.0, 66.0, 4.0).with(Eye::Down) }),
        (6.8, Dolphin { fin: 60.0, ..lies(34.0, 66.0, 4.0).with(Eye::Wide) }),
        (7.6, Dolphin { fin: 60.0, ..lies(34.0, 66.0, 4.0).with(Eye::Glad) }),
        (10.6, lies(34.0, 66.0, 4.0).with(Eye::Glad)),
        (12.2, HOME.with(Eye::Glad)),
        (16.0, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[17.2]);
    dolphin.at.1 = dolphin.at.1.min(top - 37.0 + 29.0 * down) - high;
    if high > 3.0 {
        // It dances on the water.
        dolphin.at.1 += (time * 9.0).sin() * 2.0;
        dolphin.heading += (time * 7.0).sin() * 7.0;
    }
    let eyes = match time {
        5.7..5.9 | 6.4..6.8 => Eyes::Shut,
        7.4..13.8 => Eyes::Glad,
        _ => Eyes::Open,
    };
    stage.sea(on, DAY);
    whale(on, (x, top), eyes);
    spout(on, (34.0, top), high + 4.0 * eased(6.7, 7.0, time) * (1.0 - eased(9.4, 9.9, time)), time);
    stage.show(on, if down > 0.0 { dolphin } else { stage.treads(dolphin) });
    // The water runs off its back.
    for (from, x) in [(4.2, 6.0), (4.4, 58.0), (4.8, 20.0), (10.9, 8.0), (11.0, 56.0)] {
        stage.splash(on, x, time - from, 0.8, DARK);
    }
    breathes(on, (56.0, 112.0), time - 2.4);
    breathes(on, (54.0, 104.0), time - 13.0);
    stage.surface(on);
}

/// It only comes by, and says hello.
fn whale_passes(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let x = -62.0 + 216.0 * eased(-0.6, 5.0, time);
    let lift = bump(time, 2.1, 1.3);
    let keys =
        [(0.4, HOME), (1.0, Dolphin { eye: Eye::Down, nod: -66.0, ..HOME }), (2.2, HOME.with(Eye::Glad)), (4.5, HOME)];
    let dolphin = poses(&keys, time).by(0.0, -7.0 * lift);
    let fin = if (2.2..3.8).contains(&time) { greeting(time) } else { dolphin.fin };
    stage.sea(on, DAY);
    whale(on, (x, 102.0 - 7.0 * lift), if time > 1.8 { Eyes::Glad } else { Eyes::Open });
    stage.show(on, stage.treads(Dolphin { fin, ..dolphin }));
    breathes(on, (52.0, 100.0), time - 1.6);
    stage.surface(on);
}

/// Its body, with somebody who looks out of the window, and what drives it. It goes to the left.
fn hull(on: &mut Picture, (x, y): Point, time: f32, blinks: bool) {
    let (x, y) = (x.round(), y.round());
    let screw = ((time * 14.0).sin() * 5.0).round();
    on.line((x + 27.0, y - screw), (x + 27.0, y + screw), 2.0, DARK);
    let far = |place: Point| {
        let (dx, dy) = ((place.0 - x) / 25.0, (place.1 - y) / 11.0);
        let tower = (8.0 - (place.0 - x).abs()).min(y - place.1).min(place.1 - y + 17.0);
        ((1.0 - dx.hypot(dy)) * 11.0).max(tower)
    };
    on.shape_in_front(DARK, false, |place| far(place) >= 0.0);
    on.shape(Ink::Light, |place| far(place) >= 1.1);
    on.line((x - 7.0, y - 10.0), (x + 7.0, y - 10.0), 1.0, DARK);
    on.ring((x - 11.0, y - 1.0), 4.6, DARK);
    if blinks {
        on.fill(x as i32 - 13, y as i32 - 1, 4, 1, DARK);
    } else {
        on.disc((x - 12.0, y - 1.0), 1.7, DARK);
    }
    for window in [2.0, 11.0] {
        on.ring((x + window, y - 1.0), 2.4, DARK);
    }
}

/// Held upright, one sees who that is.
fn vessel(on: &mut Picture, x: f32, (top, looks, lid): (f32, f32, f32), time: f32) {
    let y = 102.0;
    within(on, 0..y as i32 - 10, |on| periscope(on, x, top, looks, lid));
    hull(on, (x, y), time, lid > 0.9);
}

/// Somebody looks at it, and it looks back.
fn submarine(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 18.0);
    let x = curve(&[(0.4, 96.0), (3.0, 53.0), (13.0, 53.0), (15.8, 100.0)], time);
    let top = curve(&[(3.0, 100.0), (4.4, 28.0), (4.7, 30.0), (11.8, 30.0), (13.0, 100.0)], time);
    let looks = curve(
        &[
            (4.6, 1.0),
            (5.1, 1.0),
            (5.6, 0.0),
            (5.9, 0.0),
            (6.4, -1.0),
            (8.9, -1.0),
            (9.1, -0.5),
            (9.3, -1.0),
            (9.5, -0.5),
            (9.7, -1.0),
        ],
        time,
    );
    let lid = match time {
        6.9..7.1 | 8.6..9.6 => 1.0,
        9.6..11.8 => 0.45,
        _ => 0.0,
    };
    let there = HOME.by(-6.0, 0.0);
    let keys = [
        (1.0, HOME),
        (1.6, Dolphin { eye: Eye::Down, nod: -64.0, ..HOME }),
        (3.4, there.with(Eye::Down)),
        (3.9, there.with(Eye::Wide)),
        (6.6, there),
        (7.2, Dolphin { nod: -46.0, ..there }.by(3.0, 0.0)),
        (7.8, Dolphin { nod: -46.0, ..there }.by(3.0, 0.0)),
        (8.1, Dolphin { eye: Eye::Shut, nod: -34.0, ..there }.by(-2.0, 0.0)),
        (8.3, Dolphin { eye: Eye::Cross, nod: -40.0, mouth: 12.0, ..there }.by(2.0, 0.0)),
        (9.0, Dolphin { eye: Eye::Glad, mouth: 0.0, ..there }),
        (9.7, Dolphin { eye: Eye::Up, nod: -30.0, ..there }),
        (11.6, Dolphin { eye: Eye::Up, nod: -30.0, ..there }),
        (12.4, HOME.with(Eye::Glad)),
        (15.0, HOME),
    ];
    let dolphin = stage.treads(poses(&keys, time)).blinks(time, &[4.9, 16.4]);
    stage.sea(on, DAY);
    stage.splash(on, 53.0, time - 3.6, 1.0, DARK);
    vessel(on, x, (top, looks, lid), time);
    stage.show(on, dolphin);
    // A little water, right into the glass.
    let from = beak(Dolphin { nod: -40.0, ..there }.by(2.0, 0.0));
    for drop in 0..7 {
        let way = part(8.25, 8.6, time - 0.05 * drop as f32);
        if way > 0.0 && way < 1.0 {
            let (dx, dy) = thrown(from, (46.0, 38.0), 5.0, way);
            on.fill(dx as i32, dy as i32, 2, 1 + drop % 2, DARK);
        }
    }
    for drop in 0..5 {
        let age = time - 8.6 - 0.12 * drop as f32;
        let y = 44.0 + 40.0 * age * age;
        if age > 0.0 && y < SEA as f32 {
            on.fill(42 + 5 * drop, y as i32, 1 + drop % 2, 2, DARK);
        }
    }
    // Nobody has seen anything.
    note(on, (16.0, 36.0), time - 9.9, false);
    breathes(on, (60.0, 90.0), time - 13.6);
    stage.surface(on);
}

/// It comes back for one more look.
fn submarine_again(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let x = curve(&[(0.0, 96.0), (0.9, 53.0), (3.4, 53.0), (4.4, 100.0)], time);
    let top = curve(&[(0.7, 100.0), (1.3, 28.0), (3.0, 28.0), (3.5, 100.0)], time);
    let lid = if (2.1..2.4).contains(&time) { 1.0 } else { 0.0 };
    let eye = match time {
        0.8..1.8 => Eye::Wide,
        2.5..2.8 => Eye::Shut,
        1.8..4.4 => Eye::Glad,
        _ => Eye::Open,
    };
    let aside = -6.0 * (eased(0.6, 1.0, time) - eased(3.6, 4.4, time));
    stage.sea(on, DAY);
    vessel(on, x, (top, -1.0, lid), time);
    stage.show(on, stage.treads(HOME.with(eye)).by(aside, 0.0));
    stage.splash(on, 53.0, time - 1.0, 1.0, DARK);
    stage.splash(on, 53.0, time - 3.2, 0.8, DARK);
    stage.surface(on);
}

/// It asks if it may, and it may. It wants to see how high that is.
fn penguin_rides(on: &mut Picture, time: f32) {
    const THROWS: [(f32, f32, f32); 3] = [(7.9, 1.0, 12.0), (9.1, 1.3, 26.0), (10.6, 0.9, 10.0)];
    let stage = Stage::new(time, 18.0);
    let ice = curve(&[(0.8, 88.0), (4.0, 57.0), (13.0, 57.0), (15.8, 90.0)], time);
    let top = stage.holds(ice, 18.0) - 6.0;
    let there = HOME.by(-8.0, 0.0);
    let keys = [
        (2.6, HOME),
        (4.0, there.with(Eye::Wide)),
        (4.8, there.with(Eye::Glad)),
        (6.0, there.with(Eye::Up)),
        (6.9, there.with(Eye::Shut).by(0.0, 6.0)),
        (7.4, there.with(Eye::Glad)),
        (11.6, there.with(Eye::Glad)),
        (13.4, HOME.with(Eye::Glad)),
        (15.4, HOME),
    ];
    let mut dolphin = stage.treads(poses(&keys, time)).blinks(time, &[1.8, 16.6]);
    for (from, long, over) in THROWS {
        dolphin.at.1 += (2.6 + over * 0.06) * (bump(time, from - 0.15, 0.2) + bump(time, from + long + 0.1, 0.2));
        dolphin.at.1 -= 3.0 * bump(time, from + 0.1, 0.2);
        if (from..from + long).contains(&time) && over > 20.0 {
            (dolphin.eye, dolphin.nod) = (Eye::Up, HOME.nod + 18.0 * bump(time, from + long / 2.0, long / 2.0));
        }
    }
    let crown = head(dolphin);
    let (on_ice, on_head) = ((ice - 9.0, top - 11.0), (crown.0 - 6.0, crown.1 - 12.0));
    let air = THROWS.iter().find(|(from, long, _)| (*from..from + long).contains(&time));
    let place = match (time, air) {
        (_, Some((from, long, over))) => thrown(on_head, on_head, *over, part(*from, from + long, time)),
        (6.3..6.9, _) => thrown(on_ice, on_head, 8.0, part(6.3, 6.9, time)),
        (6.9..11.9, _) => on_head,
        (11.9..12.6, _) => thrown(on_head, on_ice, 9.0, part(11.9, 12.6, time)),
        _ => on_ice,
    };
    let greets = (4.8..6.2).contains(&time) || (13.2..15.4).contains(&time);
    let is_up = greets && (time * 5.0) as i32 % 2 == 0
        || air.is_some()
        || (6.3..6.9).contains(&time)
        || (11.9..12.6).contains(&time);
    stage.sea(on, DAY);
    floe(on, ice, top + 2.0 * bump(time, 12.65, 0.35));
    stage.show(on, Dolphin { fin: if (13.4..15.2).contains(&time) { greeting(time) } else { dolphin.fin }, ..dolphin });
    put(on, PENGUIN[usize::from(is_up)], place);
    stage.surface(on);
}

/// It comes by on its own, out of the deep and as high as the clock.
fn penguin_leaps(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let eye = match time {
        0.5..2.3 => Eye::Wide,
        2.3..4.2 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(0.5, -52.0), (0.9, -30.0), (2.2, -30.0), (2.8, -52.0)], time);
    stage.sea(on, DAY);
    // Behind it first, and then in front of it.
    let leap = |on: &mut Picture, from: f32, x: f32, to: f32| {
        let way = part(from, from + 1.4, time);
        if way > 0.0 && way < 1.0 {
            let place = thrown((x, 118.0), (to, 118.0), 104.0, way);
            within(on, 0..GROUND, |on| put(on, PENGUIN[usize::from((0.3..0.8).contains(&way))], place));
        }
        stage.splash(on, x + 6.0, time - from - 0.2, 1.0, DARK);
        stage.splash(on, to + 6.0, time - from - 1.2, 1.1, DARK);
    };
    leap(on, 0.3, 2.0, 10.0);
    stage.show(on, stage.treads(Dolphin { eye, nod, ..HOME }));
    leap(on, 1.7, 42.0, 50.0);
    stage.surface(on);
}
