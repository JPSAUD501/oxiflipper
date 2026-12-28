// SPDX-License-Identifier: GPL-3.0-only

//! What happens under the water. The dolphin goes down there, and what lies at the bottom comes up out of the sand.

use std::f32::consts::TAU;

use super::{
    Story,
    stage::{GROUND, HOME, LIT, SEA, Stage, beak, breath, breathes, dug, forehead, head, lies, night, sky, upended},
};
use crate::{
    dolphin::{Dolphin, Eye},
    motion::{curve, eased, part, path, poses},
    picture::{Ink, Picture, Point},
    props::{BOOT, FISH, PUFFED, Thing, put, put_mirrored},
    stage::{BED, Light, bubble, pop, waves},
    stories::{bump, call, deep::lamp, greeting},
    things::{Eyes, SCREEN, Shows, card, chest, clam, heart, hook, jellyfish, octopus, plug, television, worm},
};

pub const ALL: [Story; 8] = [
    Story { name: "Bubble", per_second: 10, passive: (16, bubbles), active: (5, bubbles_into_sky) },
    Story { name: "Fish", per_second: 10, passive: (16, fish), active: (5, fish_leaps) },
    Story { name: "Hook", per_second: 10, passive: (17, fished), active: (5, wears_hat) },
    Story { name: "Clam", per_second: 10, passive: (17, clam_opens), active: (4, shows_card) },
    Story { name: "Television", per_second: 10, passive: (19, watches), active: (5, turns_off) },
    Story { name: "Plug", per_second: 10, passive: (18, plugs_in), active: (5, plug_looks) },
    Story { name: "Chest", per_second: 10, passive: (17, chest_opens), active: (5, octopus_greets) },
    Story { name: "Jellyfish", per_second: 8, passive: (18, lights), active: (6, sea_shines) },
];

const DARK: Ink = Ink::Dark;
const DAY: Light = Light::Day;

/// On its way down, and on its way up.
const LEANS: Dolphin = Dolphin { heading: 44.0, bend: 24.0, nod: -26.0, ..HOME };

/// The first one is nothing. For the second it takes its time, and sees it all the way up into the sky.
fn bubbles(on: &mut Picture, time: f32) {
    const FREE: f32 = 6.4;
    const GONE: f32 = 11.8;
    let stage = Stage::new(time, 16.0);
    let there = lies(27.0, 92.0, 4.0);
    let keys = [
        (0.7, HOME),
        (1.2, LEANS.by(3.0, 6.0)),
        (2.0, there),
        (2.5, Dolphin { eye: Eye::Shut, nod: -6.0, ..there }),
        (2.9, Dolphin { eye: Eye::Open, nod: 4.0, ..there }),
        (3.4, there.with(Eye::Tired)),
        (4.1, Dolphin { eye: Eye::Shut, nod: 8.0, bend: 4.0, ..there }.by(-3.0, 0.0)),
        (4.5, Dolphin { eye: Eye::Shut, nod: -4.0, ..there }),
        (6.3, Dolphin { eye: Eye::Shut, nod: -4.0, bend: 20.0, ..there }),
        (6.8, Dolphin { eye: Eye::Up, nod: 14.0, ..there }),
        (7.8, Dolphin { eye: Eye::Up, heading: 40.0, nod: 6.0, ..there }.by(-1.0, -8.0)),
        (9.6, Dolphin { eye: Eye::Up, nod: -20.0, ..HOME }),
        (GONE, Dolphin { eye: Eye::Wide, nod: -14.0, ..HOME }),
        (12.8, HOME.with(Eye::Glad)),
        (14.6, HOME),
    ];
    let dolphin = poses(&keys, time);
    stage.sea(on, DAY);
    breathes(on, (34.0, 100.0), time - 1.7);
    stage.show(on, if time > 9.6 { stage.treads(dolphin) } else { dolphin });
    let (x, y) = beak(there);
    // That one was not much.
    let small = time - 2.9;
    if small < 0.7 {
        breath(on, (x + 3.0, y - 1.0), small, 1.6);
    }
    pop(on, (x + 4.0, y - 18.0), 1.0, small - 0.7, DARK);
    let radius = curve(&[(4.5, 1.0), (6.3, 8.5)], time);
    let from = (x + 5.0, y - 2.0);
    let place = path(
        &[
            (FREE, from),
            (7.4, (49.0, 76.0)),
            (8.4, (53.0, 60.0)),
            (9.4, (48.0, 44.0)),
            (10.6, (42.0, 31.0)),
            (GONE, (46.0, 24.0)),
        ],
        time,
    );
    if (4.5..GONE).contains(&time) {
        // It trembles while it grows, and then it is free.
        let trembles = if time < FREE { (time * 14.0).sin() * 0.4 } else { 0.0 };
        bubble(on, (place.0, place.1), radius + trembles);
    }
    pop(on, place, 8.5, time - GONE, DARK);
    stage.splash(on, 53.0, time - 8.5, 0.6, DARK);
    stage.surface(on);
}

fn bubbles_into_sky(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let force = eased(0.1, 0.6, time) * (1.0 - eased(3.6, 4.4, time));
    let eye = if (0.4..4.4).contains(&time) { Eye::Glad } else { Eye::Open };
    let dolphin = stage.treads(Dolphin { eye, nod: HOME.nod + 26.0 * force, mouth: 12.0 * force, ..HOME });
    stage.sea(on, DAY);
    stage.show(on, dolphin);
    let (x, y) = (45.0, 42.0);
    for (one, radius) in [2.0, 3.6, 1.4, 5.0, 2.6, 3.0, 1.6, 4.2].into_iter().enumerate() {
        let age = time - 0.4 - 0.36 * one as f32;
        let up = 19.0 * age;
        let lasts = 1.1 + 0.13 * (one * 5 % 4) as f32;
        let aside = (age * 5.0 + one as f32).sin() * 2.5 + (one as f32 * 2.4).sin() * 9.0 * (age / 1.2).min(1.0);
        let place = (x + aside, y - up);
        if (0.0..lasts).contains(&age) {
            bubble(on, place, radius * (age / 0.2).min(1.0));
        }
        pop(on, place, radius, age - lasts, DARK);
    }
    stage.surface(on);
}

/// The place is its middle.
fn swims(on: &mut Picture, thing: Thing, (x, y): Point, goes_right: bool) {
    let place = (x - 8.0, y - 5.0);
    if goes_right { put_mirrored(on, thing, place) } else { put(on, thing, place) }
}

/// A small fish wants to know who that is, from all sides and from the bottom to the top.
fn fish(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 16.0);
    let tail = FISH[(time * 6.0) as usize % 2];
    let round = part(4.0, 9.4, time);
    let (sin, cos) = (round * 3.0 * TAU).sin_cos();
    let is_round = round > 0.0 && round < 1.0;
    let place = if is_round {
        (28.0 + 27.0 * cos, 84.0 + 18.0 * (round * TAU).sin() * (1.0 - 0.9 * round) - 14.0 * round)
    } else if time <= 4.0 {
        path(&[(1.0, (76.0, 96.0)), (2.6, (54.0, 82.0)), (3.2, (52.0, 83.0)), (4.0, (55.0, 84.0))], time)
    } else {
        path(&[(9.4, (55.0, 70.0)), (10.2, (53.0, 69.0)), (12.2, (53.0, 69.0)), (14.2, (80.0, 104.0))], time)
    };
    let keys = [
        (1.6, HOME),
        (2.4, Dolphin { eye: Eye::Down, nod: -64.0, ..HOME }),
        (4.2, Dolphin { eye: Eye::Wide, nod: -60.0, ..HOME }),
        (5.0, HOME.with(Eye::Back)),
        (9.4, Dolphin { eye: Eye::Down, nod: -64.0, ..HOME }),
        (10.4, Dolphin { eye: Eye::Glad, nod: -64.0, ..HOME }),
        (12.6, HOME.with(Eye::Glad)),
        (14.4, HOME),
    ];
    let mut dolphin = stage.treads(poses(&keys, time)).blinks(time, &[3.0, 3.5]);
    if (5.0..9.4).contains(&time) {
        // It looks after it, once here and once there.
        dolphin.eye = if sin > 0.0 { Eye::Back } else { Eye::Down };
        dolphin.nod += 10.0 * sin;
    }
    stage.sea(on, DAY);
    // Behind its back the fish goes to the left, and in front of its belly to the right.
    let is_behind = is_round && sin > 0.0;
    let goes_right = is_round && sin <= 0.0 || time > 12.2;
    if is_behind {
        swims(on, tail, place, false);
    }
    stage.show(on, dolphin);
    if !is_behind {
        swims(on, tail, place, goes_right);
    }
    let grows = curve(&[(10.4, 0.0), (10.8, 5.0), (11.8, 5.0), (12.2, 0.0)], time);
    if grows > 1.0 {
        heart(on, (52.0, 34.0 - 8.0 * eased(10.4, 12.2, time)), grows, DARK);
    }
    stage.surface(on);
}

/// It shows how high it can leap, and is a little too excited.
fn fish_leaps(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let eye = match time {
        0.7..1.2 => Eye::Up,
        1.2..2.5 => Eye::Wide,
        2.5..3.0 => Eye::Down,
        3.0..4.4 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(0.5, -52.0), (1.0, -26.0), (2.0, -26.0), (2.6, -64.0), (3.2, -64.0), (4.0, -52.0)], time);
    let keys = [
        (0.1, (53.0, 132.0)),
        (1.1, (53.0, 22.0)),
        (1.9, (53.0, 20.0)),
        (2.45, (53.0, 60.0)),
        (3.1, (53.0, 104.0)),
        (3.5, (53.0, 100.0)),
        (4.4, (80.0, 92.0)),
    ];
    let place = path(&keys, time);
    // At the top it is afraid, and then it is heavy.
    let thing = if (1.2..3.2).contains(&time) { PUFFED } else { FISH[(time * 8.0) as usize % 2] };
    stage.sea(on, DAY);
    stage.show(on, stage.treads(Dolphin { eye, nod, ..HOME }));
    swims(on, thing, (place.0, place.1 - if thing == PUFFED { 3.0 } else { 0.0 }), time > 3.2);
    stage.splash(on, 53.0, time - 0.7, 0.9, DARK);
    stage.splash(on, 53.0, time - 2.4, 1.3, DARK);
    breathes(on, (54.0, 96.0), time - 2.7);
    stage.surface(on);
}

/// It has seen that one before.
fn fished(on: &mut Picture, time: f32) {
    const LINE: f32 = 57.0;
    let stage = Stage::new(time, 17.0);
    let there = lies(17.0, 86.0, 0.0);
    let keys = [
        (1.4, HOME),
        (2.2, Dolphin { eye: Eye::Up, nod: -30.0, ..HOME }),
        (3.0, HOME.with(Eye::Down)),
        (3.6, LEANS.with(Eye::Wide).by(0.0, 8.0)),
        (4.4, there.with(Eye::Wide)),
        (5.4, there.with(Eye::Tired)),
        (6.0, there.with(Eye::Down)),
        (6.8, lies(19.0, 97.0, -28.0).with(Eye::Down)),
        (7.1, lies(19.0, 97.0, -28.0).with(Eye::Down)),
        (8.2, lies(20.0, 88.0, 6.0)),
        (8.6, lies(24.0, 88.0, 2.0)),
        (9.4, there.with(Eye::Back)),
        (10.2, Dolphin { eye: Eye::Up, nod: 14.0, ..there }),
        (12.4, HOME.with(Eye::Glad)),
        (15.0, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[5.0, 15.6]);
    if (12.5..14.0).contains(&time) {
        dolphin.mouth = 18.0 * (time * 20.0).sin().abs();
        dolphin.at.1 += (time * 20.0).sin();
    }
    let down = curve(
        &[
            (1.6, -26.0),
            (4.0, 88.0),
            (4.4, 86.0),
            (8.6, 86.0),
            (8.9, 91.0),
            (9.5, 88.0),
            (9.65, 94.0),
            (9.9, 88.0),
            (10.05, 95.0),
            (10.3, 88.0),
            (11.8, -40.0),
        ],
        time,
    );
    let place = (LINE, down + if (4.4..8.6).contains(&time) { (time * 2.6).sin() } else { 0.0 });
    let lifted = time >= 7.0;
    let boot = match time {
        7.0..8.6 => {
            let (x, y) = beak(dolphin);
            (x - 2.0, y - 1.0)
        }
        _ => (LINE - 12.0, place.1 + 3.0),
    };
    stage.deep(on, DAY);
    if !lifted {
        // It lies there for a long time.
        dug(on, 13.0, eased(0.6, 1.8, time), |on| put(on, BOOT, (40.0, BED as f32 - 10.0)));
    }
    stage.bed(on, DAY);
    breathes(on, (30.0, 98.0), time - 4.2);
    stage.show(on, if time > 12.4 { stage.treads(dolphin) } else { dolphin });
    hook(on, place);
    // As the boot comes it is free, and does not stay to say thank you.
    let falls = part(7.2, 8.1, time);
    let x = LINE + 7.0 * falls + 22.0 * part(9.8, 11.8, time);
    worm(on, (x, place.1.min(88.0) * (1.0 - falls) + (88.0 + 26.0 * falls * falls) * falls), time);
    if lifted && place.1 > -30.0 {
        put(on, BOOT, boot);
    }
    stage.splash(on, LINE, time - 3.1, 0.6, DARK);
    stage.splash(on, LINE - 6.0, time - 11.0, 1.2, DARK);
    stage.surface(on);
}

fn hat(on: &mut Picture, (x, y): Point) {
    let (x, y) = (x.round(), y.round());
    let shape = [(-10.0, 0.0), (-5.0, -1.0), (-4.0, -8.0), (4.0, -8.0), (5.0, -1.0), (10.0, 0.0)];
    let shape = shape.map(|(dx, dy)| (x + dx, y + dy));
    on.polygon(&shape, Ink::Light);
    on.lines(&shape, 1.0, DARK);
    on.line(shape[0], shape[5], 1.0, DARK);
    on.fill(x as i32 - 4, y as i32 - 4, 9, 2, DARK);
}

/// It pulls, and whoever held the line loses something.
fn wears_hat(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let keys = [
        (0.4, HOME),
        (0.8, Dolphin { eye: Eye::Up, nod: -34.0, ..HOME }),
        (1.2, Dolphin { eye: Eye::Tired, nod: -40.0, ..HOME }.by(4.0, -4.0)),
        (1.5, Dolphin { eye: Eye::Shut, nod: -60.0, ..HOME }.by(3.0, 9.0)),
        (1.9, Dolphin { eye: Eye::Up, nod: -40.0, ..HOME }),
        (2.55, HOME.with(Eye::Shut).by(0.0, 3.0)),
        (2.9, HOME.with(Eye::Glad)),
        (3.8, HOME.with(Eye::Glad)),
        (4.05, HOME.with(Eye::Shut).by(-2.0, 7.0)),
        (4.5, HOME),
    ];
    let line = curve(&[(0.1, -20.0), (0.9, 42.0), (1.2, 42.0), (1.5, 54.0), (1.75, 34.0), (2.1, -24.0)], time);
    stage.sea(on, DAY);
    if line > -20.0 {
        hook(on, (56.0, line));
    }
    let dolphin = stage.treads(poses(&keys, time));
    stage.show(on, dolphin);
    let (x, y) = head(dolphin);
    let falls = part(1.9, 2.5, time);
    if falls > 0.0 && time < 4.8 {
        let off = part(3.9, 4.8, time);
        let place = if falls < 1.0 {
            (x + 1.0, y * falls * falls + 2.0)
        } else {
            (x + 1.0 + 52.0 * off, (y + 2.0).min(y + 2.0 - 30.0 * off * (1.0 - 2.0 * off)))
        };
        hat(on, place);
    }
    stage.splash(on, 50.0, time - 1.45, 0.7, DARK);
    stage.surface(on);
}

/// Force does not open it. A card does.
fn clam_opens(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 17.0);
    let there = lies(21.0, 88.0, -26.0);
    let hits = lies(24.0, 95.0, -32.0).with(Eye::Shut);
    let keys = [
        (1.0, HOME),
        (1.6, HOME.with(Eye::Down)),
        (2.2, LEANS.with(Eye::Down).by(0.0, 8.0)),
        (3.0, there.with(Eye::Down)),
        (3.3, hits),
        (3.6, there.with(Eye::Wide)),
        (4.3, there.with(Eye::Cross)),
        (4.6, hits),
        (4.9, there.with(Eye::Cross)),
        (5.6, Dolphin { eye: Eye::Up, nod: 14.0, ..there }),
        (6.4, Dolphin { eye: Eye::Glad, fin: 80.0, ..there }),
        (7.0, there.with(Eye::Glad)),
        (9.4, there.with(Eye::Wide)),
        (10.4, there.with(Eye::Glad)),
        (13.2, there.with(Eye::Glad)),
        (15.0, HOME.with(Eye::Glad)),
        (16.0, HOME),
    ];
    let mut dolphin = poses(&keys, time);
    dolphin.at.1 += 1.5 * (time * 2.0).sin() * eased(9.4, 10.0, time) * (1.0 - eased(12.8, 13.4, time));
    let there_is = eased(0.6, 1.8, time) - eased(14.6, 15.8, time);
    let open = eased(8.4, 9.3, time) - eased(12.6, 13.2, time);
    stage.deep(on, DAY);
    dug(on, 20.0, there_is, |on| clam(on, 31.0, open, (9.3..12.8).contains(&time).then_some(time)));
    stage.bed(on, DAY);
    breathes(on, (32.0, 98.0), time - 2.4);
    stage.show(on, dolphin);
    // It has it under its fin.
    if (6.4..9.2).contains(&time) {
        let from = (22.0, 98.0);
        let out = eased(6.4, 7.0, time) - eased(8.7, 9.2, time);
        let place = (from.0 + 24.0 * out, from.1 - 14.0 * out);
        if out > 0.15 {
            card(on, place, 20.0 - 30.0 * out);
        }
        waves(on, (48.0, 86.0), 280.0, 12.0, &call(time, 7.3, 3), DARK);
    }
    for hit in [3.3, 4.6] {
        pop(on, (44.0, 104.0), 3.0, time - hit, DARK);
    }
    stage.surface(on);
}

/// It has nothing to hide.
fn shows_card(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 4.0);
    let up = curve(&[(0.2, 0.0), (0.8, 1.0), (2.8, 1.0), (3.4, 0.0)], time);
    let eye = if (0.3..3.4).contains(&time) { Eye::Glad } else { Eye::Open };
    stage.sea(on, DAY);
    stage.show(on, stage.treads(Dolphin { eye, nod: HOME.nod + 10.0 * up, fin: 40.0 + 40.0 * up, ..HOME }));
    if up > 0.05 {
        // Out of the water, and over its beak.
        card(on, (50.0, 74.0 - 42.0 * up), 90.0 - 82.0 * up);
    }
    waves(on, (50.0, 26.0), 90.0, 12.0, &call(time, 1.0, 5), DARK);
    stage.surface(on);
}

/// What is on: somebody that it knows.
fn film(on: &mut Picture, time: f32) {
    let (width, height) = SCREEN;
    for x in 0..width {
        on.dot(x, 16 + i32::from((x + (time * 5.0) as i32) % 8 < 4), DARK);
    }
    let way = (time / 1.6).fract();
    let rise = 4.0 * way * (1.0 - way);
    let leap = Dolphin {
        at: (4.0 + 26.0 * way, 21.0 - 14.0 * rise),
        heading: 56.0 - 112.0 * way,
        bend: 40.0,
        nod: 0.0,
        tail: 0.0,
        size: 17.0,
        ..HOME
    };
    leap.draw_over(on, 16.0);
    on.disc((width as f32 - 6.0, 5.0), 2.6, DARK);
    on.fill(0, height - 1, width, 1, Ink::Light);
}

/// And on the other program something to eat.
fn other_film(on: &mut Picture, time: f32) {
    let (width, height) = SCREEN;
    put(on, FISH[(time * 6.0) as usize % 2], (width as f32 / 2.0 - 8.0 + (time * 2.0).sin() * 5.0, 7.0));
    for one in 0..3 {
        let up = (time * 9.0 + one as f32 * 8.0) % height as f32;
        on.ring((4.0 + (one * 11 % 25) as f32, height as f32 - up), 1.2, DARK);
    }
}

/// Something old lies there, and it knows how to turn it on.
fn watches(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 19.0);
    let there = lies(30.0, 70.0, -8.0);
    let looks = |eye: Eye| Dolphin { eye, nod: -14.0, ..there };
    let keys = [
        (0.8, HOME),
        (1.3, HOME.with(Eye::Down)),
        (1.8, LEANS.with(Eye::Wide)),
        (2.6, looks(Eye::Down)),
        (3.2, Dolphin { nod: -2.0, ..looks(Eye::Shut) }),
        (3.5, looks(Eye::Down)),
        (5.2, looks(Eye::Tired)),
        (5.5, Dolphin { nod: -2.0, ..looks(Eye::Shut) }),
        (5.8, looks(Eye::Glad)),
        (9.8, looks(Eye::Glad)),
        (10.1, Dolphin { nod: -2.0, ..looks(Eye::Shut) }),
        (10.4, looks(Eye::Wide)),
        (13.8, looks(Eye::Wide)),
        (14.1, Dolphin { nod: -2.0, ..looks(Eye::Shut) }),
        (14.5, looks(Eye::Down)),
        (15.4, looks(Eye::Down)),
        (16.8, HOME.with(Eye::Glad)),
        (18.0, HOME),
    ];
    let mut dolphin = poses(&keys, time).blinks(time, &[12.2]);
    // It swims along, on the spot.
    let along = eased(6.2, 6.8, time) * (1.0 - eased(9.2, 9.7, time));
    let way = ((time / 1.6).fract() * TAU).sin();
    (dolphin.heading, dolphin.tail) = (dolphin.heading + 12.0 * way * along, dolphin.tail - 16.0 * way * along);
    dolphin.at.1 += 3.0 * ((time / 1.6).fract() * TAU).cos() * along;
    let there_is = eased(0.8, 2.4, time) - eased(15.6, 17.0, time);
    let shows = match time {
        3.9..4.1 | 14.7..15.0 => Shows::Line(1.0 - part(14.7, 15.0, time)),
        4.1..5.9 | 10.4..10.7 => Shows::Snow((time * 10.0) as u32),
        5.9..10.4 => Shows::Film(&|on: &mut Picture| film(on, time)),
        10.7..14.7 => Shows::Film(&|on: &mut Picture| other_film(on, time)),
        _ => Shows::Nothing,
    };
    stage.deep(on, DAY);
    dug(on, 46.0, there_is, |on| television(on, 16.0, &shows));
    stage.bed(on, DAY);
    stage.show(on, if time > 17.0 { stage.treads(dolphin) } else { dolphin });
    for from in [3.4, 5.6, 10.2, 14.2] {
        waves(on, (53.0, 70.0), 262.0, 10.0, &call(time, from, 2), DARK);
    }
    stage.surface(on);
}

/// It can do that with everything that has a display.
fn turns_off(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let keys = [
        (0.2, HOME),
        (0.5, HOME.with(Eye::Shut).by(0.0, 4.0)),
        (0.8, Dolphin { nod: -36.0, ..HOME }.by(0.0, -2.0)),
        (1.4, HOME),
        (3.0, HOME.with(Eye::Wide)),
        (3.5, HOME.with(Eye::Glad)),
        (4.5, HOME),
    ];
    stage.sea(on, DAY);
    stage.show(on, stage.treads(poses(&keys, time)));
    waves(on, forehead(HOME), 50.0, 24.0, &call(time, 0.7, 3), DARK);
    stage.surface(on);
    // As the display does it when the device is turned off: to a line, and to a dot.
    let open = 1.0 - eased(1.6, 1.85, time) + eased(2.7, 2.95, time);
    if open >= 1.0 {
        return;
    }
    let (before, middle) = (on.clone(), on.height / 2);
    on.fill(0, 0, on.width, on.height, Ink::Light);
    for y in 0..on.height {
        let from = middle as f32 + (y - middle) as f32 / open.max(0.01);
        for x in (0..on.width).filter(|x| before.is_dark(*x, from.round() as i32)) {
            on.dot(x, y, DARK);
        }
    }
    let half = (30.0 * (1.0 - eased(1.85, 2.1, time) + eased(2.5, 2.7, time))) as i32;
    if !(2.15..2.45).contains(&time) {
        on.fill(on.width / 2 - half - 1, middle, 2 * half + 2, 2, DARK);
    }
}

/// It does not fit. It does not fit the other way round. Then it fits.
fn plugs_in(on: &mut Picture, time: f32) {
    const TOP: f32 = 107.0;
    /// Where the plug has its shoulder when it is in there.
    const IN: f32 = TOP - 1.0;
    let stage = Stage::new(time, 18.0);
    let there = |up: f32| Dolphin { heading: -86.0, bend: 10.0, ..lies(31.0, 66.0 - up, 0.0) };
    let keys = [
        (0.7, HOME),
        (1.3, LEANS),
        (1.8, lies(34.0, 66.0, -30.0)),
        (2.4, there(4.0)),
        (3.0, there(8.0)),
        (3.3, there(2.0).with(Eye::Shut)),
        (3.55, there(8.0).with(Eye::Wide)),
        (4.4, there(8.0).with(Eye::Down)),
        (5.2, there(8.0)),
        (5.5, there(2.0).with(Eye::Shut)),
        (5.75, there(8.0).with(Eye::Wide)),
        (6.2, there(8.0).with(Eye::Cross)),
        (7.4, there(8.0).with(Eye::Tired)),
        (8.0, there(3.0).with(Eye::Tired)),
        (8.4, there(-8.0).with(Eye::Wide)),
        (9.2, there(-4.0).with(Eye::Wide)),
        (10.0, lies(30.0, 76.0, 0.0).with(Eye::Glad)),
        (11.0, HOME.with(Eye::Glad)),
        (12.0, Dolphin { eye: Eye::Down, nod: -64.0, ..HOME }),
        (13.4, HOME.with(Eye::Glad)),
        (15.6, HOME),
    ];
    let dolphin = poses(&keys, time);
    let is_in = time >= 8.4;
    let there_is = eased(0.6, 1.8, time) - eased(14.6, 16.0, time);
    let sunk = (1.0 - there_is) * 30.0;
    let (x, y) = beak(dolphin);
    let place = match time {
        ..2.4 => {
            // It comes along on its cable.
            let way = eased(1.2, 2.4, time);
            (-16.0 + 47.0 * way, 66.0 + 26.0 * way)
        }
        2.4..8.4 => (x, y + 13.0),
        _ => (31.0, IN + sunk),
    };
    let turn = curve(&[(4.2, 0.0), (4.9, 1.0), (6.4, 1.0), (7.2, 0.0)], time);
    stage.deep(on, DAY);
    if time > 1.2 && sunk < 29.0 {
        upended(on, place, false, |on, (along, aside)| {
            // From the plug it goes around its head, and away to the left.
            let far = if is_in { 10.0 } else { 0.0 };
            let cable = [
                (along - 14.0, aside),
                (along - 18.0, aside - 2.0),
                (along - 20.0, aside - 7.0),
                (along - 18.0 + far * 0.4, aside - 13.0),
                (along - 13.0 + far, aside - 20.0),
                (along - 10.0 + far, aside - 38.0),
            ];
            plug(on, (along, aside), turn, &cable);
        });
    }
    if there_is > 0.0 {
        // A stone with a place for it, and a lamp.
        let row = (TOP + sunk).round();
        let stone = [(17.0, 22.0), (18.0, 2.0), (22.0, 0.0), (57.0, 0.0), (60.0, 3.0), (61.0, 22.0)];
        let stone = stone.map(|(x, down)| (x, row + down));
        on.polygon(&stone, Ink::Light);
        on.lines(&stone, 1.4, DARK);
        on.lines(&[(42.0, row + 6.0), (46.0, row + 4.0), (49.0, row + 7.0)], 1.0, DARK);
        if !is_in {
            on.fill(26, row as i32, 10, 4, DARK);
        }
        let flickers = (8.6..8.7).contains(&time) || (8.8..8.9).contains(&time);
        lamp(on, (52.0, row), (8.5..14.4).contains(&time) && !flickers, time);
    }
    stage.bed(on, DAY);
    stage.show(on, if time > 11.0 { stage.treads(dolphin) } else { dolphin });
    for hit in [3.3, 5.5] {
        pop(on, (31.0, TOP - 2.0), 5.0, time - hit, DARK);
    }
    stage.splash(on, 24.0, time - 2.2, 0.6, DARK);
    stage.surface(on);
}

/// A snake? No.
fn plug_looks(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let up = curve(&[(0.2, 140.0), (1.0, 38.0), (1.3, 41.0), (3.1, 41.0), (3.8, 144.0)], time);
    let eye = match time {
        0.6..1.6 => Eye::Wide,
        1.6..2.3 => Eye::Open,
        2.3..3.2 => Eye::Tired,
        3.2..4.4 => Eye::Glad,
        _ => Eye::Open,
    };
    let back = 5.0 * (eased(0.6, 0.9, time) - eased(1.7, 2.3, time));
    let turn = curve(&[(1.4, 0.0), (1.9, 1.0), (2.2, 1.0), (2.7, 0.0)], time);
    stage.sea(on, DAY);
    stage.show(on, stage.treads(HOME.with(eye).by(-back, 0.0)));
    if up < 138.0 {
        let sways = (time * 5.0).sin() * 2.0;
        upended(on, (54.0 + sways, up), true, |on, (along, aside)| {
            let cable: Vec<Point> = (0..=10)
                .map(|at| {
                    let far = at as f32;
                    (along - 14.0 - 10.0 * far, aside - (far * 0.9 + time * 5.0).sin() * 3.0 * (far / 3.0).min(1.0))
                })
                .collect();
            plug(on, (along, aside), turn, &cable);
        });
    }
    stage.splash(on, 54.0, time - 0.7, 0.8, DARK);
    stage.splash(on, 54.0, time - 3.4, 0.8, DARK);
    stage.surface(on);
}

/// It knocks, and somebody lives there.
fn chest_opens(on: &mut Picture, time: f32) {
    const KNOCKS: [f32; 3] = [3.0, 3.4, 3.8];
    let stage = Stage::new(time, 17.0);
    let there = lies(20.0, 82.0, -26.0);
    let keys = [
        (0.9, HOME),
        (1.4, HOME.with(Eye::Down)),
        (2.0, LEANS.with(Eye::Down).by(0.0, 6.0)),
        (2.8, there.with(Eye::Down)),
        (4.0, there),
        (4.6, Dolphin { eye: Eye::Open, nod: 6.0, ..there }.by(-3.0, -2.0)),
        (6.4, there.with(Eye::Wide).by(-4.0, -4.0)),
        (7.8, there.with(Eye::Glad).by(-3.0, -4.0)),
        (12.6, there.with(Eye::Glad).by(-3.0, -4.0)),
        (14.6, HOME.with(Eye::Glad)),
        (15.8, HOME),
    ];
    let mut dolphin = poses(&keys, time);
    for knock in KNOCKS {
        let push = bump(time, knock, 0.18);
        (dolphin.at.0, dolphin.at.1) = (dolphin.at.0 + 3.0 * push, dolphin.at.1 + 7.0 * push);
    }
    if (8.0..11.6).contains(&time) {
        dolphin.fin = greeting(time);
    }
    let there_is = eased(0.6, 1.8, time) - eased(14.2, 15.6, time);
    let open = eased(5.2, 5.9, time) - eased(12.4, 13.0, time) + 0.12 * bump(time, 4.7, 0.2);
    let up = curve(&[(5.6, 70.0), (6.6, 34.0), (7.0, 36.0), (11.6, 36.0), (12.4, 72.0)], time);
    let eyes = match time {
        7.4..7.6 => Eyes::Shut,
        8.0..11.6 => Eyes::Glad,
        _ => Eyes::Open,
    };
    stage.deep(on, DAY);
    dug(on, 32.0, there_is, |on| {
        chest(on, 34.0, open, |on| {
            if up < 69.0 {
                octopus(on, (48.0, up), eyes, (8.0..11.6).contains(&time).then_some(time));
            }
        });
    });
    stage.bed(on, DAY);
    stage.show(on, dolphin);
    for knock in KNOCKS {
        pop(on, (41.0, 98.0), 2.0, time - knock, DARK);
    }
    // Bubbles come out before anybody does.
    for one in 0..6 {
        breath(on, (42.0 + 6.0 * (one % 3) as f32, 100.0), time - 4.7 - 0.2 * one as f32, [1.4, 2.6, 0.0][one % 3]);
    }
    stage.surface(on);
}

fn octopus_greets(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let up = curve(&[(0.1, 144.0), (1.2, 48.0), (1.5, 52.0), (3.1, 52.0), (4.2, 146.0)], time);
    let is_greeting = (1.4..3.1).contains(&time);
    let eye = match time {
        0.6..1.3 => Eye::Wide,
        1.3..4.3 => Eye::Glad,
        _ => Eye::Open,
    };
    let aside = -6.0 * (eased(0.4, 0.9, time) - eased(3.4, 4.2, time));
    let fin = if is_greeting { greeting(time) } else { HOME.fin };
    stage.sea(on, DAY);
    stage.show(on, stage.treads(Dolphin { eye, fin, ..HOME }.by(aside, 0.0)));
    if up < 142.0 {
        let eyes = if is_greeting { Eyes::Glad } else { Eyes::Open };
        octopus(on, (50.0, up), eyes, is_greeting.then_some(time));
    }
    stage.splash(on, 50.0, time - 0.9, 1.0, DARK);
    stage.splash(on, 50.0, time - 3.6, 0.8, DARK);
    stage.surface(on);
}

/// In the dark they come up from below, and each of them is a light.
fn lights(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 18.0);
    let keys = [
        (2.6, HOME),
        (3.4, Dolphin { eye: Eye::Down, nod: -64.0, ..HOME }),
        (5.2, HOME.with(Eye::Wide)),
        (7.4, HOME.with(Eye::Down)),
        // It tries to do as they do.
        (8.2, HOME.with(Eye::Glad)),
        (12.6, HOME.with(Eye::Glad)),
        (14.0, HOME.with(Eye::Down)),
        (15.8, HOME),
    ];
    let beat = |shift: f32| ((time * 0.7 + shift).fract() * TAU).sin().max(0.0);
    let does = eased(8.2, 8.8, time) * (1.0 - eased(12.0, 12.6, time));
    let mut dolphin = Dolphin { is_moonlit: true, ..poses(&keys, time) }.blinks(time, &[6.4, 17.0]);
    dolphin.at.1 += does * (6.0 - 12.0 * beat(0.12));
    dolphin.fin += does * 40.0 * beat(0.0);
    dolphin.tail -= does * 16.0 * beat(0.0);
    let swarm = [(54.0, 76.0, 8.0, 0.0), (52.0, 103.0, 6.0, 0.45), (8.0, 97.0, 5.0, 0.7), (6.0, 73.0, 3.6, 0.2)];
    night(on, time, [0.8, 2.6, 14.4, 16.4], |on, light| {
        sky(on, light, time);
        stage.sea(on, light);
        if light == Light::Night {
            for (one, (x, y, size, shift)) in swarm.into_iter().enumerate() {
                // They come from below, hang there, and go down again one after the other.
                let late = 0.5 * one as f32;
                let far = 1.0 - eased(2.4 + late, 6.0 + late, time) + eased(12.0 + late, 14.8 + late, time);
                let beat = beat(shift);
                if far < 1.0 {
                    let aside = (time * 0.6 + shift * 9.0).sin() * 1.5;
                    jellyfish(on, (x + aside, y + 60.0 * far - 4.0 * beat), size, beat, time);
                }
            }
        }
        stage.show(on, stage.treads(dolphin));
        stage.surface(on);
    });
}

/// In some nights the sea has a light of its own, and each touch wakes it.
fn sea_shines(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 6.0);
    let force = eased(0.9, 1.4, time) * (1.0 - eased(3.8, 4.4, time));
    let beat = (time * TAU / 1.2).sin();
    let eye = match time {
        1.0..1.8 => Eye::Wide,
        1.8..4.8 => Eye::Glad,
        _ => Eye::Open,
    };
    let dolphin = Dolphin { eye, tail: HOME.tail + 26.0 * beat * force, heading: 82.0 + 5.0 * beat * force, ..LIT };
    night(on, time, [0.0, 0.8, 4.8, 5.8], |on, light| {
        sky(on, light, time);
        stage.sea(on, light);
        if light == Light::Night {
            for one in 0..70 {
                // Each of them is there for a moment after the tail or a fin went by, and drifts away from it.
                let seed = one as f32 * 2.399;
                let born = 1.0 + 3.0 * (one as f32 * 0.618).fract();
                let age = (time - born) / 1.1;
                if (0.0..1.0).contains(&age) {
                    let from = if one % 3 == 0 { (44.0, 72.0) } else { (28.0, 104.0) };
                    let far = 6.0 + 20.0 * age * (0.4 + (one as f32 * 0.37).fract());
                    let (x, y) = (from.0 + seed.cos() * far, from.1 + seed.sin() * far * 0.8);
                    if y > SEA as f32 + 3.0 && y < GROUND as f32 - 1.0 {
                        let size = 1 + i32::from(age < 0.45 && one % 2 == 0);
                        on.fill(x as i32, y as i32, size, size, Ink::Light);
                    }
                }
            }
        }
        stage.show(on, dolphin);
        stage.surface(on);
    });
}
