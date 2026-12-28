// SPDX-License-Identifier: GPL-3.0-only

//! What happens at the bottom of the sea. In these, time is counted from when it left the surface.

use crate::{
    dolphin::{Dolphin, Eye},
    motion::{curve, eased, part, path, poses, thrown},
    picture::{Ink, Picture, Point},
    props::{BOOT, FISH, PUFFED, put, put_mirrored},
    stage::{
        BED, HOME, Light, SEA, Water, arrives, bubble, deep, deep_ends, ground, leaps, leaves, night, pop, show, sky,
        splash, trail, waves,
    },
    theme::{HEIGHT, WIDTH},
    things::{Eyes, SCREEN, Shows, arms, card, chest, clam, hook, jellyfish, octopus, plug, television, worm},
};

use super::{DARK, HAPPY, Part, Story, at, beak, below, bump, drops, greeting};

pub const ALL: [Story; 8] = [
    Story {
        name: "Bubble",
        anger: HAPPY,
        level: [1, 30],
        weight: 4,
        per_second: 8,
        passive: Part { seconds: 17, draw: bubbles },
        active: Part { seconds: 5, draw: bubbles_over_water },
    },
    Story {
        name: "Fish",
        anger: HAPPY,
        level: [1, 30],
        weight: 4,
        per_second: 8,
        passive: Part { seconds: 18, draw: fish },
        active: Part { seconds: 5, draw: fish_leaps },
    },
    Story {
        name: "Hook",
        anger: [0, 12],
        level: [2, 30],
        weight: 4,
        per_second: 8,
        passive: Part { seconds: 19, draw: fished },
        active: Part { seconds: 5, draw: fished_over_water },
    },
    Story {
        name: "Clam",
        anger: HAPPY,
        level: [5, 30],
        weight: 3,
        per_second: 8,
        passive: Part { seconds: 19, draw: clam_opens },
        active: Part { seconds: 4, draw: shows_card },
    },
    Story {
        name: "Television",
        anger: HAPPY,
        level: [8, 30],
        weight: 3,
        per_second: 8,
        passive: Part { seconds: 20, draw: watches },
        active: Part { seconds: 5, draw: turns_off },
    },
    Story {
        name: "Plug",
        anger: HAPPY,
        level: [10, 30],
        weight: 3,
        per_second: 8,
        passive: Part { seconds: 19, draw: plugs_in },
        active: Part { seconds: 5, draw: plug_looks },
    },
    Story {
        name: "Chest",
        anger: HAPPY,
        level: [13, 30],
        weight: 3,
        per_second: 8,
        passive: Part { seconds: 19, draw: chest_opens },
        active: Part { seconds: 5, draw: octopus_greets },
    },
    Story {
        name: "Jellyfish",
        anger: [0, 6],
        level: [15, 30],
        weight: 3,
        per_second: 8,
        passive: Part { seconds: 18, draw: lights },
        active: Part { seconds: 6, draw: sea_shines },
    },
];

/// Comes in, does all this, and leaves from where it is at the end.
fn acts(keys: &[(f32, Dolphin)], end: f32, time: f32) -> Dolphin {
    let (first, last) = (keys[0].1, keys[keys.len() - 1].1);
    let all = [&arrives(first)[..], &keys[1..], &leaves(last, end)[..]].concat();
    let dolphin = poses(&all, time);
    // It has to do something for its way in and out.
    let hurries = 1.0 - eased(1.4, 2.3, time) + eased(end, end + 0.3, time);
    dolphin.swims(time, 2.2, 14.0 * hurries)
}

/// The first one is nothing. For the second it takes its time.
fn bubbles(on: &mut Picture, time: f32) {
    const END: f32 = deep_ends(17.0);
    const SPOT: Dolphin = below(42.0, 32.0, 0.0);
    deep(on, time, 17.0, |on, time| {
        ground(on, time, &[(12, 14), (113, 18)]);
        let keys = [
            (2.2, SPOT),
            (2.6, Dolphin { eye: Eye::Shut, nod: 4.0, ..below(40.0, 32.0, 0.0) }),
            (2.9, Dolphin { eye: Eye::Open, nod: -2.0, mouth: 8.0, ..below(43.0, 32.0, 0.0) }),
            (3.5, Dolphin { eye: Eye::Wide, ..SPOT }),
            (4.0, Dolphin { eye: Eye::Cross, ..SPOT }),
            (4.5, Dolphin { eye: Eye::Shut, nod: 8.0, bend: 4.0, fin: 60.0, ..below(38.0, 31.0, 4.0) }),
            (4.9, Dolphin { eye: Eye::Shut, nod: -2.0, mouth: 10.0, ..below(41.0, 32.0, 0.0) }),
            (6.6, Dolphin { eye: Eye::Shut, nod: -2.0, mouth: 10.0, ..below(36.0, 32.0, 0.0) }),
            (6.8, Dolphin { eye: Eye::Open, ..below(36.0, 32.0, 0.0) }),
            (7.4, Dolphin { eye: Eye::Up, nod: 4.0, ..below(37.0, 32.0, 2.0) }),
            (9.2, Dolphin { eye: Eye::Up, nod: 12.0, ..below(39.0, 32.0, 6.0) }),
            (9.4, Dolphin { eye: Eye::Shut, nod: 4.0, ..below(40.0, 33.0, 2.0) }),
            (9.7, Dolphin { eye: Eye::Glad, nod: 4.0, ..SPOT }),
            (END, Dolphin { eye: Eye::Glad, ..SPOT }),
        ];
        let dolphin = acts(&keys, END, time);
        show(on, dolphin);
        trail(on, time, END);
        let (x, y) = beak(dolphin);
        let first = 3.0 * eased(2.8, 3.1, time);
        if (2.8..3.4).contains(&time) {
            bubble(on, (x + 2.0 + first, y), first);
        }
        pop(on, (x + 5.0, y), 3.0, time - 3.4, DARK);
        // It trembles while it grows, and then it is free.
        let radius = 10.5 * eased(4.8, 6.6, time) + 0.6 * (time * 11.0).sin() * bump(time, 6.8, 0.9);
        let up = part(6.8, 9.3, time);
        let place = (67.0 + 26.0 * up + (up * 9.0).sin() * 3.0, y - 21.0 * up * up);
        match time {
            4.8..6.8 => bubble(on, (x + 1.5 + radius, y), radius),
            6.8..9.3 => bubble(on, place, radius),
            _ => {}
        }
        pop(on, (93.0, y - 21.0), 10.0, time - 9.3, DARK);
        for one in 0..6 {
            let age = time - 9.35 - 0.07 * one as f32;
            if (0.0..1.0).contains(&age) {
                let aside = [-9.0, -5.0, -1.0, 3.0, 7.0, 11.0][one] * (0.6 + 0.6 * age);
                bubble(on, (93.0 + aside, 13.0 + 4.0 * (one % 3) as f32 - 16.0 * age), 1.0 + (one % 3) as f32 * 0.7);
            }
        }
    });
}

fn bubbles_over_water(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let keys = [
        (0.0, HOME),
        (0.4, Dolphin { eye: Eye::Shut, nod: 14.0, ..at(71.0, 44.0, 9.0) }),
        (0.7, Dolphin { eye: Eye::Shut, nod: 2.0, mouth: 12.0, ..at(73.0, 45.5, 5.0) }),
        (2.4, Dolphin { eye: Eye::Glad, nod: 8.0, mouth: 12.0, ..HOME }),
        (2.7, Dolphin { eye: Eye::Glad, nod: 10.0, ..HOME }),
        (4.3, HOME),
    ];
    water.show(on, poses(&keys, time));
    for (one, radius) in [2.0, 3.6, 1.6, 4.4, 2.6, 3.2, 2.0].into_iter().enumerate() {
        let age = time - 0.7 - 0.28 * one as f32;
        let place = |age: f32| {
            let spread = [4.0, 14.0, 8.0, 22.0, 2.0, 17.0, 11.0][one];
            (98.0 + spread * (1.0 - (-1.6 * age).exp()) + (age * 3.0 + one as f32).sin() * 2.0, 38.0 - 13.0 * age)
        };
        let gone = 1.2 + 0.23 * one as f32 % 0.9;
        if (0.0..gone).contains(&age) {
            bubble(on, place(age), radius * eased(0.0, 0.25, age));
        }
        pop(on, place(gone), radius, age - gone, DARK);
    }
    water.draw(on, Light::Day);
}

/// A small fish wants to know who that is, from all sides.
fn fish(on: &mut Picture, time: f32) {
    const END: f32 = deep_ends(18.0);
    const SPOT: Dolphin = below(46.0, 32.0, 0.0);
    deep(on, time, 18.0, |on, time| {
        ground(on, time, &[(118, 15)]);
        let keys = [
            (2.2, SPOT),
            (3.2, Dolphin { eye: Eye::Wide, ..SPOT }),
            (4.6, Dolphin { eye: Eye::Open, ..SPOT }),
            (6.0, Dolphin { eye: Eye::Up, nod: 8.0, ..SPOT }),
            (7.1, Dolphin { eye: Eye::Back, nod: 4.0, ..below(45.0, 32.0, 2.0) }),
            (8.9, Dolphin { eye: Eye::Down, nod: -4.0, ..below(45.0, 31.0, 0.0) }),
            (10.4, Dolphin { eye: Eye::Glad, ..SPOT }),
            (END, Dolphin { eye: Eye::Glad, ..SPOT }),
        ];
        let way = [
            (2.0, (134.0, 24.0)),
            (4.0, (71.0, 27.0)),
            (5.5, (71.0, 27.0)),
            (6.2, (62.0, 8.0)),
            (7.0, (34.0, 1.0)),
            (7.8, (4.0, 10.0)),
            (8.2, (-3.0, 26.0)),
            (8.8, (8.0, 43.0)),
            (9.6, (42.0, 46.0)),
            (10.4, (80.0, 32.0)),
            (11.4, (84.0, 27.0)),
            (END, (84.0, 27.0)),
            (END + 0.8, (112.0, -40.0)),
        ];
        let dolphin = acts(&keys, END, time).blinks(time, &[4.9]);
        show(on, dolphin);
        trail(on, time, END);
        let place = path(&way, time);
        // It comes with small steps of its tail, and hurries in the round.
        let is_slow = (4.0..5.5).contains(&time) || (10.6..END).contains(&time);
        let tail = (time * if is_slow { 3.0 } else { 8.0 }) as usize % 2;
        let place = (place.0, place.1 + if is_slow { (time * 3.0).sin() } else { 0.0 });
        if (8.2..11.0).contains(&time) || time > END {
            put_mirrored(on, FISH[tail], place);
        } else if time > 2.0 {
            put(on, FISH[tail], place);
        }
    });
}

/// It shows what it can, and is a little too excited.
fn fish_leaps(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let keys = [
        (0.2, HOME),
        (0.4, Dolphin { eye: Eye::Wide, ..HOME }),
        (0.9, Dolphin { eye: Eye::Up, nod: 12.0, ..HOME }),
        (1.5, Dolphin { eye: Eye::Down, ..HOME }),
        (2.0, Dolphin { eye: Eye::Up, nod: 14.0, ..HOME }),
        (3.1, Dolphin { eye: Eye::Shut, nod: 2.0, ..at(70.0, 46.5, 5.0) }),
        (3.5, Dolphin { eye: Eye::Glad, ..HOME }),
        (4.4, HOME),
    ];
    water.show(on, poses(&keys, time));
    let first = part(0.3, 1.3, time);
    if first > 0.0 && first < 1.0 {
        put(on, FISH[(time * 9.0) as usize % 2], thrown((112.0, 56.0), (94.0, 56.0), 40.0, first));
    }
    let up = part(1.7, 2.2, time);
    if (1.7..3.1).contains(&time) {
        // At the top it is afraid, and then it is heavy.
        let hangs = (99.0, 17.0);
        match time {
            1.7..2.2 => {
                put(on, FISH[(time * 9.0) as usize % 2], (94.0 + 5.0 * up, 56.0 - 39.0 * (1.0 - (1.0 - up).powi(2))))
            }
            2.2..2.7 => put(on, PUFFED, (hangs.0 + ((time * 20.0) as i32 % 2) as f32, hangs.1 - 3.0)),
            _ => put(on, PUFFED, (hangs.0, hangs.1 - 3.0 + 260.0 * (time - 2.7).powi(2))),
        }
    }
    for (x, from, force) in
        [(118.0, 0.35, 0.6), (102.0, 1.2, 0.6), (104.0, 1.75, 0.6), (108.0, 3.05, 1.3), (98.0, 3.12, 1.0)]
    {
        water.splash(on, x, time - from, force, DARK);
    }
    water.draw(on, Light::Day);
}

/// It has seen that one before.
fn fished(on: &mut Picture, time: f32) {
    const END: f32 = deep_ends(19.0);
    const SPOT: Dolphin = below(38.0, 30.0, 0.0);
    deep(on, time, 19.0, |on, time| {
        ground(on, time, &[(10, 13), (122, 11)]);
        let glad = Dolphin { eye: Eye::Glad, ..SPOT };
        let keys = [
            (2.2, SPOT),
            (3.0, Dolphin { eye: Eye::Wide, ..SPOT }),
            (4.4, Dolphin { eye: Eye::Open, ..below(44.0, 29.0, 0.0) }),
            (5.2, Dolphin { eye: Eye::Tired, ..below(42.0, 29.0, 0.0) }),
            (6.0, Dolphin { eye: Eye::Down, ..below(42.0, 29.0, 0.0) }),
            (6.9, Dolphin { eye: Eye::Down, ..below(42.0, 36.0, -34.0) }),
            (7.2, Dolphin { eye: Eye::Down, ..below(42.0, 36.0, -34.0) }),
            (8.3, Dolphin { eye: Eye::Open, nod: 6.0, ..below(66.0, 32.0, 6.0) }),
            (8.7, Dolphin { eye: Eye::Open, nod: 2.0, ..below(66.0, 34.0, 2.0) }),
            (9.6, Dolphin { eye: Eye::Back, ..below(40.0, 30.0, 0.0) }),
            (10.2, Dolphin { eye: Eye::Up, nod: 8.0, ..SPOT }),
            (11.4, glad),
            (END, glad),
        ];
        let mut dolphin = acts(&keys, END, time).blinks(time, &[4.0]);
        if (11.4..12.8).contains(&time) {
            dolphin.mouth = 18.0 * (time * 20.0).sin().abs();
            dolphin.at.1 += (time * 20.0).sin();
        }
        let down = curve(
            &[
                (2.4, -26.0),
                (3.8, 33.0),
                (4.2, 31.0),
                (8.6, 31.0),
                (8.9, 36.0),
                (9.7, 34.0),
                (9.85, 39.0),
                (10.1, 34.0),
                (10.25, 40.0),
                (10.5, 34.0),
                (11.3, -40.0),
            ],
            time,
        );
        let place = (100.0, down + if time < 8.6 { (time * 2.6).sin() } else { 0.0 });
        let boot = match time {
            ..7.1 => (60.0, 47.0),
            7.1..8.7 => {
                let (x, y) = beak(dolphin);
                (x - 1.0, y)
            }
            _ => (place.0 - 12.0, place.1 + 3.0),
        };
        if time < 7.0 {
            put(on, BOOT, boot);
        }
        show(on, dolphin);
        trail(on, time, END);
        hook(on, place);
        if time < 8.6 {
            worm(on, place, time);
        } else {
            // It is free, and does not stay to say thank you.
            let falls = part(8.6, 9.4, time);
            let x = 100.0 + 4.0 * falls + 44.0 * part(9.6, 12.4, time);
            if x < 140.0 {
                worm(on, (x + 8.0, 36.0 + 19.0 * falls * falls), time * 1.4);
            }
        }
        if time >= 7.0 && place.1 > -30.0 {
            put(on, BOOT, boot);
        }
    });
}

fn fished_over_water(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let keys = [
        (0.4, HOME),
        (0.8, Dolphin { eye: Eye::Up, ..HOME }),
        (1.3, Dolphin { eye: Eye::Tired, nod: 10.0, ..at(82.0, 40.0, 14.0) }),
        (1.55, Dolphin { eye: Eye::Shut, nod: -4.0, ..at(79.0, 48.0, -2.0) }),
        (1.9, Dolphin { eye: Eye::Up, nod: 12.0, ..HOME }),
        (2.9, Dolphin { eye: Eye::Glad, ..HOME }),
        (4.4, HOME),
    ];
    let line = curve(&[(0.2, -20.0), (0.9, 28.0), (1.3, 28.0), (1.55, 41.0), (1.8, 26.0), (2.2, -24.0)], time);
    if line > -20.0 {
        hook(on, (106.0, line));
    }
    water.show(on, poses(&keys, time));
    // Whoever held it did not think of that.
    let falls = part(2.1, 2.7, time);
    if falls > 0.0 {
        let x = 106.0 + 34.0 * eased(3.1, 4.8, time);
        let y = if falls < 1.0 { -10.0 + 58.0 * falls * falls } else { water.holds(x, 9.0) - 1.0 };
        let hat = |x: f32, y: f32| {
            [
                (x - 10.0, y),
                (x - 5.0, y - 1.0),
                (x - 4.0, y - 8.0),
                (x + 4.0, y - 8.0),
                (x + 5.0, y - 1.0),
                (x + 10.0, y),
            ]
        };
        let hat = hat(x.round(), y.round());
        on.polygon(&hat, Ink::Light);
        on.lines(&hat, 1.0, DARK);
        on.line(hat[0], hat[5], 1.0, DARK);
        on.fill(x.round() as i32 - 4, y.round() as i32 - 4, 9, 2, DARK);
    }
    water.splash(on, 106.0, time - 2.65, 0.7, DARK);
    water.splash(on, 97.0, time - 1.5, 0.5, DARK);
    water.draw(on, Light::Day);
}

/// Force does not open it. A card does.
fn clam_opens(on: &mut Picture, time: f32) {
    const END: f32 = deep_ends(19.0);
    const SPOT: Dolphin = below(38.0, 28.0, 0.0);
    deep(on, time, 19.0, |on, time| {
        ground(on, time, &[(10, 15)]);
        let holds = Dolphin { eye: Eye::Down, ..below(42.0, 33.0, -4.0) };
        let keys = [
            (2.2, SPOT),
            (3.0, Dolphin { eye: Eye::Down, ..below(44.0, 31.0, -8.0) }),
            (3.35, Dolphin { eye: Eye::Shut, nod: -12.0, ..below(58.0, 37.0, -12.0) }),
            (3.7, Dolphin { eye: Eye::Down, ..below(48.0, 32.0, -6.0) }),
            (4.05, Dolphin { eye: Eye::Shut, nod: -12.0, ..below(59.0, 37.0, -12.0) }),
            (4.5, Dolphin { eye: Eye::Cross, ..below(44.0, 31.0, 0.0) }),
            (5.3, Dolphin { eye: Eye::Back, ..below(42.0, 31.0, 0.0) }),
            (5.9, holds),
            (6.8, Dolphin { eye: Eye::Open, ..below(48.0, 34.0, -4.0) }),
            (8.1, Dolphin { eye: Eye::Wide, ..below(44.0, 32.0, -2.0) }),
            (9.4, Dolphin { eye: Eye::Glad, ..SPOT }),
            (END, Dolphin { eye: Eye::Glad, ..SPOT }),
        ];
        let dolphin = acts(&keys, END, time);
        let open = curve(&[(8.0, 0.0), (8.25, 0.2), (8.5, 0.15), (9.1, 1.0), (11.3, 1.0), (11.8, 0.0)], time);
        let shakes = 2.0 * (bump(time, 3.4, 0.2) + bump(time, 4.1, 0.2)) * (time * 40.0).sin().signum();
        let shines = (9.0..11.4).contains(&time).then_some(time);
        clam(on, 82.0 + shakes, open, shines);
        // It has it under its fin.
        let (x, y) = beak(dolphin);
        let out = eased(5.4, 6.2, time) * (1.0 - eased(9.5, 10.2, time));
        let from = dolphin.settles().place(0.42, -0.10);
        let hand = (x + 8.0, y + 1.0);
        let place = (
            from.0 + (hand.0 - from.0) * out,
            from.1 + (hand.1 - from.1) * out + 9.0 * (out * std::f32::consts::PI).sin(),
        );
        if out > 0.02 && out < 0.5 {
            card(on, place, 50.0 * (1.0 - out));
        }
        show(on, dolphin);
        if out >= 0.5 {
            card(on, place, 50.0 * (1.0 - out));
        }
        trail(on, time, END);
        let ages: Vec<f32> = (0..3).map(|line| (time - 6.9 - 0.3 * line as f32) / 0.6).collect();
        waves(on, (hand.0 + 2.0, hand.1), -6.0, 16.0, &ages, DARK);
    });
}

/// It has nothing to hide.
fn shows_card(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 4.0);
    let keys = [
        (0.0, HOME),
        (0.35, Dolphin { eye: Eye::Shut, nod: -4.0, ..at(74.0, 47.5, -4.0) }),
        (0.8, Dolphin { eye: Eye::Glad, nod: 12.0, ..at(68.0, 43.0, 16.0) }),
        (2.6, Dolphin { eye: Eye::Glad, nod: 12.0, ..at(68.0, 43.0, 16.0) }),
        (3.0, Dolphin { eye: Eye::Shut, nod: -4.0, ..at(74.0, 47.5, -4.0) }),
        (3.5, HOME),
    ];
    let dolphin = water.show(on, poses(&keys, time));
    let (x, y) = beak(dolphin);
    if (0.35..3.0).contains(&time) {
        card(on, (x + 7.0, y), 14.0);
        let ages: Vec<f32> = (0..6).map(|line| (time - 0.9 - 0.3 * line as f32) / 0.7).collect();
        waves(on, (x + 10.0, y), 6.0, 18.0, &ages, DARK);
    }
    water.splash(on, 92.0, time - 0.4, 0.6, DARK);
    water.splash(on, 92.0, time - 3.0, 0.5, DARK);
    water.draw(on, Light::Day);
}

/// Something old lies there, and it knows how to turn it on.
fn watches(on: &mut Picture, time: f32) {
    const END: f32 = deep_ends(20.0);
    const SPOT: Dolphin = below(32.0, 32.0, 0.0);
    const LEFT: f32 = 77.0;
    let film = |time: f32| {
        move |screen: &mut Picture| {
            // Somebody small, who can do it as well.
            let (width, height) = SCREEN;
            let mut far = Picture::new(WIDTH, HEIGHT);
            let flight = part(0.3, 1.3, time.rem_euclid(1.7));
            if flight > 0.0 && flight < 1.0 {
                show(&mut far, Dolphin { eye: Eye::Glad, ..leaps(23.0, 52.0, 77.0, 8.0, flight) });
            }
            splash(&mut far, 57.0, SEA, time.rem_euclid(1.7) - 0.4, 0.35, DARK);
            splash(&mut far, 73.0, SEA, time.rem_euclid(1.7) - 1.15, 0.4, DARK);
            Water::new(time.rem_euclid(8.0), 8.0).draw(&mut far, Light::Day);
            for (x, y) in screen.places().collect::<Vec<_>>() {
                if far.is_dark(x + 49, y + SEA - height + 5) {
                    screen.dot(x, y, DARK);
                }
            }
            debug_assert_eq!(width, screen.width);
        }
    };
    deep(on, time, 20.0, |on, time| {
        ground(on, time, &[(10, 14)]);
        let glad = Dolphin { eye: Eye::Glad, ..SPOT };
        let presses = |from: f32, eye: Eye| {
            [
                (from - 0.3, Dolphin { eye, nod: 5.0, ..below(30.0, 32.0, 2.0) }),
                (from, Dolphin { eye, nod: -3.0, mouth: 10.0, ..below(34.0, 32.0, 0.0) }),
                (from + 0.4, Dolphin { eye, ..SPOT }),
            ]
        };
        let mut keys = vec![(2.2, SPOT)];
        keys.extend(presses(3.3, Eye::Open));
        keys.push((4.0, Dolphin { eye: Eye::Wide, ..SPOT }));
        keys.extend(presses(5.6, Eye::Tired));
        keys.push((6.3, Dolphin { eye: Eye::Wide, ..below(35.0, 32.0, 0.0) }));
        keys.push((7.4, glad));
        keys.push((11.2, glad));
        keys.extend(presses(11.9, Eye::Open));
        keys.push((13.0, glad));
        keys.push((END, glad));
        let mut dolphin = acts(&keys, END, time).blinks(time, &[3.8]);
        if (7.6..11.2).contains(&time) {
            // It swims along, on the spot.
            dolphin = dolphin.swims(time - 7.6, 0.588, 10.0);
        }
        let draws = film(time - 6.1);
        let shows = match time {
            3.7..3.9 => Shows::Line(part(3.7, 3.9, time)),
            3.9..5.9 => Shows::Snow((time * 6.0) as u32),
            5.9..6.1 => Shows::Line(1.0),
            6.1..12.2 => Shows::Film(&draws),
            12.2..12.7 => Shows::Line(1.0 - part(12.3, 12.6, time)),
            _ => Shows::Nothing,
        };
        television(on, LEFT, &shows);
        show(on, dolphin);
        trail(on, time, END);
        let (x, y) = beak(SPOT);
        for from in [3.3, 5.6, 11.9] {
            infrared(on, (x + 4.0, y), LEFT - 2.0, time - from);
        }
    });
}

/// A few short flashes on their way.
fn infrared(on: &mut Picture, (from, y): Point, to: f32, age: f32) {
    for flash in 0..3 {
        let head = from + 60.0 * (age - 0.12 * flash as f32);
        if head > from && head < to + 5.0 && age < 0.8 {
            let tail = (head - 5.0).max(from);
            on.fill(tail as i32, y as i32, (head.min(to) - tail).max(0.0) as i32, 2, DARK);
        }
    }
}

/// It can do that with everything that has a display.
fn turns_off(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let keys = [
        (0.0, HOME),
        (0.4, Dolphin { eye: Eye::Back, ..HOME }),
        (0.8, Dolphin { eye: Eye::Open, nod: 12.0, ..at(71.0, 45.0, 9.0) }),
        (1.1, Dolphin { eye: Eye::Open, nod: 3.0, mouth: 10.0, ..at(75.0, 45.0, 7.0) }),
        (1.5, HOME),
        (2.9, Dolphin { eye: Eye::Glad, ..HOME }),
        (4.4, HOME),
    ];
    water.show(on, poses(&keys, time));
    infrared(on, (98.0, 38.0), 128.0, time - 1.1);
    water.draw(on, Light::Day);
    let shut = eased(1.7, 1.95, time) - eased(2.7, 2.95, time);
    if shut <= 0.0 {
        return;
    }
    // As the display does it when the device is turned off: to a line, and to a dot.
    let whole = on.clone();
    on.fill(0, 0, WIDTH, HEIGHT, Ink::Light);
    let tall = (1.0 - shut) * HEIGHT as f32;
    for (x, y) in whole.places() {
        let from = HEIGHT as f32 / 2.0 + (y as f32 + 0.5 - HEIGHT as f32 / 2.0) * HEIGHT as f32 / tall.max(0.1);
        if (0.0..HEIGHT as f32).contains(&from) && whole.is_dark(x, from as i32) {
            on.dot(x, y, DARK);
        }
    }
    let long = 60.0 * (1.0 - eased(1.95, 2.2, time) + eased(2.5, 2.7, time));
    if tall < 20.0 && (time < 2.35 || time > 2.5) {
        on.fill(64 - long as i32, 32, 2 * long as i32 + 1, 1, DARK);
    }
}

/// It does not fit. It does not fit the other way round. Then it fits.
fn plugs_in(on: &mut Picture, time: f32) {
    const END: f32 = deep_ends(19.0);
    const WALL: f32 = 101.0;
    const BACK: Dolphin = below(36.0, 30.0, 0.0);
    deep(on, time, 19.0, |on, time| {
        ground(on, time, &[(10, 12)]);
        let hits = Dolphin { eye: Eye::Shut, ..below(58.0, 30.0, 0.0) };
        let away = |eye: Eye| Dolphin { eye, ..below(46.0, 30.0, 0.0) };
        let keys = [
            (2.2, BACK),
            (3.1, Dolphin { eye: Eye::Open, tail: -8.0, ..below(42.0, 30.0, 0.0) }),
            (3.5, hits),
            (3.75, away(Eye::Wide)),
            (4.4, away(Eye::Down)),
            (5.2, away(Eye::Open)),
            (5.6, hits),
            (5.85, away(Eye::Wide)),
            (6.3, away(Eye::Cross)),
            (7.4, away(Eye::Tired)),
            (8.0, Dolphin { eye: Eye::Tired, ..below(56.0, 30.0, 0.0) }),
            (8.4, Dolphin { eye: Eye::Wide, ..below(63.0, 30.0, 0.0) }),
            (9.0, Dolphin { eye: Eye::Wide, ..below(56.0, 30.0, 0.0) }),
            (9.6, Dolphin { eye: Eye::Glad, ..BACK }),
            (END, Dolphin { eye: Eye::Glad, ..BACK }),
        ];
        let dolphin = acts(&keys, END, time);
        let is_in = time >= 8.4;
        // A rock with a place for it, and a lamp on top.
        let rock = [
            (101.0, 58.0),
            (99.0, 44.0),
            (101.0, 36.0),
            (101.0, 22.0),
            (106.0, 19.0),
            (120.0, 18.0),
            (127.0, 24.0),
            (129.0, 58.0),
        ];
        on.polygon(&rock, Ink::Light);
        on.lines(&rock, 1.4, DARK);
        on.lines(&[(112.0, 40.0), (116.0, 37.0), (119.0, 41.0)], 1.0, DARK);
        on.lines(&[(106.0, 50.0), (110.0, 48.0)], 1.0, DARK);
        let (x, y) = beak(dolphin);
        let place = if is_in { (WALL, 32.0) } else { (x + 14.0, y) };
        if !is_in {
            on.fill(WALL as i32, 28, 10, 9, DARK);
        }
        let turn = curve(&[(4.3, 0.0), (5.0, 1.0), (6.4, 1.0), (7.2, 0.0)], time);
        let end = place.0 - 14.0;
        let sag = if is_in { 58.0 - 4.0 * bump(time, 8.8, 0.4) } else { 52.0 };
        let cable: Vec<Point> = (0..=14)
            .map(|at| {
                let t = at as f32 / 14.0;
                let s = 1.0 - t;
                // From the plug, down under the dolphin, and away along the ground.
                let bow = |a: f32, b: f32, c: f32, d: f32| {
                    s * s * s * a + 3.0 * s * s * t * b + 3.0 * s * t * t * c + t * t * t * d
                };
                (bow(end, end - 16.0, 50.0, -4.0), bow(place.1, place.1 + 2.0, sag + 8.0, 56.0))
            })
            .collect();
        if time < 0.71 || time > 1.0 || is_in {
            let shift = if time < 1.0 { -200.0 } else { 0.0 };
            let cable: Vec<Point> = cable.iter().map(|(x, y)| (x + shift, *y)).collect();
            plug(on, (place.0 + shift, place.1), turn, &cable);
        }
        if is_in {
            // What is in the rock hides what goes into it.
            on.fill(WALL as i32, 26, 1, 13, DARK);
            on.fill(WALL as i32 + 1, 26, 12, 13, Ink::Light);
        }
        lamp(on, (113.0, 18.0), is_in && !(8.6..8.7).contains(&time) && !(8.8..8.9).contains(&time), time);
        show(on, dolphin);
        trail(on, time, END);
        for hit in [3.5, 5.6] {
            pop(on, (WALL - 2.0, 31.0), 4.0, time - hit, DARK);
        }
    });
}

pub fn lamp(on: &mut Picture, (x, y): Point, is_lit: bool, time: f32) {
    on.fill(x as i32 - 3, y as i32 - 3, 6, 4, DARK);
    on.disc((x, y - 7.0), 5.0, DARK);
    on.disc((x, y - 7.0), 3.9, Ink::Light);
    if is_lit {
        for ray in 0..7 {
            let long = 3.0 + (time * 6.0 + ray as f32 * 2.4).sin().round();
            let (sin, cos) = (-(ray as f32) * std::f32::consts::PI / 6.0).sin_cos();
            let far = |far: f32| (x + cos * far, y - 7.0 + sin * far);
            on.line(far(7.0), far(7.0 + long), 1.3, DARK);
        }
        on.disc((x, y - 7.0), 1.6, DARK);
    }
}

/// A snake? No.
fn plug_looks(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let up = curve(&[(0.2, 70.0), (0.9, 27.0), (1.2, 29.0), (3.0, 29.0), (3.5, 72.0)], time);
    let eye = match time {
        0.6..1.6 => Eye::Wide,
        1.6..2.3 => Eye::Open,
        2.3..3.2 => Eye::Tired,
        3.2..4.4 => Eye::Glad,
        _ => Eye::Open,
    };
    // It looks at the dolphin, so it goes into nothing on its left.
    let turn = curve(&[(1.4, 0.0), (1.9, 1.0), (2.2, 1.0), (2.7, 0.0)], time);
    if up < 66.0 {
        let mut other = Picture::new(WIDTH, HEIGHT);
        let place = (20.0, up);
        let neck = [(-13.0, 0.0), (-16.0, 1.0), (-17.5, 4.0), (-16.5, 11.0), (-14.0, 20.0), (-13.0, 50.0)];
        let neck = neck.map(|(dx, dy)| (place.0 + dx, up + dy));
        plug(&mut other, place, turn, &neck);
        let other = other.mirrored();
        for (x, y) in other.places().filter(|(x, y)| other.is_dark(*x, *y)) {
            on.dot(x, y, DARK);
        }
    }
    water.show(on, Dolphin { eye, ..HOME });
    water.splash(on, 116.0, time - 0.5, 0.7, DARK);
    water.splash(on, 116.0, time - 3.35, 0.7, DARK);
    water.draw(on, Light::Day);
}

/// It knocks, and somebody lives there.
fn chest_opens(on: &mut Picture, time: f32) {
    const END: f32 = deep_ends(19.0);
    const SPOT: Dolphin = below(38.0, 28.0, 0.0);
    deep(on, time, 19.0, |on, time| {
        ground(on, time, &[(122, 12), (8, 9)]);
        let near = Dolphin { eye: Eye::Down, ..below(60.0, 30.0, -10.0) };
        let knock = Dolphin { eye: Eye::Shut, nod: -14.0, ..below(62.0, 31.0, -12.0) };
        let glad = Dolphin { eye: Eye::Glad, ..SPOT };
        let keys = [
            (2.2, SPOT),
            (2.8, Dolphin { eye: Eye::Down, ..SPOT }),
            (3.8, near),
            (4.0, knock),
            (4.2, near),
            (4.4, knock),
            (4.6, near),
            (4.8, knock),
            (5.2, near),
            (6.2, Dolphin { eye: Eye::Wide, ..below(40.0, 28.0, -2.0) }),
            (8.0, Dolphin { eye: Eye::Wide, ..SPOT }),
            (8.4, glad),
            (END, glad),
        ];
        let dolphin = acts(&keys, END, time);
        let open = curve(
            &[(5.9, 0.0), (6.1, 0.25), (6.3, 0.05), (6.5, 0.25), (6.8, 0.2), (7.3, 1.0), (11.5, 1.0), (12.0, 0.0)],
            time,
        );
        let up = eased(7.2, 7.9, time) - eased(10.9, 11.4, time);
        let eyes = match time {
            8.2..8.4 | 10.7..11.5 => Eyes::Shut,
            8.8..10.7 => Eyes::Glad,
            _ => Eyes::Open,
        };
        let greets = (8.8..10.5).contains(&time).then_some(time);
        // Bubbles come out before anybody does.
        chest(on, 86.0, open, |on| {
            if up > 0.0 {
                octopus(on, (100.0, 58.0 - 21.0 * up), eyes, greets);
            }
        });
        if up > 0.8 {
            arms(on, 100.0, BED as f32 - 11.0);
        }
        for (one, x) in [92.0, 106.0, 98.0, 103.0].into_iter().enumerate() {
            let age = (time - 6.9 - 0.15 * one as f32) * 0.9;
            if (0.0..1.0).contains(&age) {
                bubble(on, (x + (age * 9.0).sin() * 2.0, 40.0 - 36.0 * age), 1.4 + (one % 3) as f32 * 0.6);
            }
        }
        show(on, Dolphin { fin: if greets.is_some() { greeting(time) } else { dolphin.fin }, ..dolphin });
        trail(on, time, END);
    });
}

fn octopus_greets(on: &mut Picture, time: f32) {
    let mut water = Water::new(time, 5.0);
    let up = curve(&[(0.2, 74.0), (0.9, 37.0), (1.2, 39.0), (3.2, 39.0), (3.8, 74.0)], time);
    let eyes = match time {
        1.4..1.6 => Eyes::Shut,
        1.6..4.0 => Eyes::Glad,
        _ => Eyes::Open,
    };
    if up < 72.0 {
        octopus(on, (106.0, up), eyes, (1.4..3.4).contains(&time).then_some(time));
    }
    let eye = match time {
        0.5..1.5 => Eye::Wide,
        1.5..4.4 => Eye::Glad,
        _ => Eye::Open,
    };
    water.show(on, Dolphin { eye, fin: if (1.8..3.6).contains(&time) { greeting(time) } else { HOME.fin }, ..HOME });
    water.splash(on, 106.0, time - 0.5, 0.8, DARK);
    water.splash(on, 106.0, time - 3.6, 0.7, DARK);
    drops(on, (106.0, 30.0), time - 0.9, DARK);
    water.draw(on, Light::Day);
}

/// So deep that there is no light but theirs.
fn lights(on: &mut Picture, time: f32) {
    const END: f32 = deep_ends(18.0);
    const SPOT: Dolphin = Dolphin { is_moonlit: true, ..below(40.0, 32.0, 0.0) };
    deep(on, time, 18.0, |on, time| {
        for (x, y) in on.places().collect::<Vec<_>>() {
            // It gets dark on the way.
            let is_dark = match y {
                0 => (x % 4) == 0,
                1 => (x % 4) == 2,
                2..5 => (x + y * 2) % 4 < 2 && (x + y) % 2 == 0,
                5..8 => (x + y) % 2 == 0,
                8..10 => (x + y) % 2 == 0 || x % 3 == 0,
                _ => true,
            };
            if is_dark || time > 1.0 && time < END + 0.9 {
                on.dot(x, y, DARK);
            }
        }
        for (one, (x, y)) in
            [(9, 50), (30, 58), (62, 54), (88, 60), (120, 52), (50, 6), (20, 14)].into_iter().enumerate()
        {
            if ((time * 0.6 + one as f32 * 0.31).fract()) < 0.6 {
                on.dot(x, y - (time * 2.0) as i32 % 6, Ink::Light);
            }
        }
        let beat = |time: f32| ((time * std::f32::consts::TAU / 1.6).sin() * 0.5 + 0.5).powi(2);
        let follows = eased(6.0, 6.8, time) * (1.0 - eased(9.6, 10.2, time));
        let mut dolphin = acts(
            &[
                (2.2, SPOT),
                (3.6, Dolphin { eye: Eye::Wide, ..SPOT }),
                (5.4, Dolphin { eye: Eye::Open, ..SPOT }),
                (6.2, Dolphin { eye: Eye::Glad, ..SPOT }),
                (9.8, Dolphin { eye: Eye::Up, nod: 10.0, ..below(41.0, 33.0, 6.0) }),
                (END, Dolphin { eye: Eye::Up, nod: 10.0, ..below(41.0, 33.0, 6.0) }),
            ],
            END,
            time,
        );
        // It tries to do as they do.
        dolphin.at.1 -= 4.0 * follows * beat(time);
        dolphin.fin += 44.0 * follows * beat(time);
        dolphin.tail -= 16.0 * follows * beat(time);
        let all = [
            (96.0, 34.0, 11.0, 2.6, 0.0),
            (116.0, 22.0, 6.5, 3.6, 0.35),
            (78.0, 14.0, 5.5, 4.4, 0.7),
            (118.0, 50.0, 5.0, 5.2, 1.1),
            (76.0, 54.0, 6.0, 4.8, 1.5),
        ];
        for (x, y, size, from, late) in all {
            // They come from below, hang there, and go on their way together.
            let comes = 50.0 * (1.0 - eased(from - 1.6, from + 1.0, time));
            let goes = 90.0 * eased(9.9 + late * 0.4, 12.6 + late * 0.4, time);
            let beat = beat(time - late * (1.0 - follows));
            let y = y + comes - goes - 3.0 * beat;
            if (-20.0..80.0).contains(&y) {
                jellyfish(on, (x, y), size, beat, time);
            }
        }
        show(on, dolphin);
    });
}

/// In some nights the sea has a light of its own, and each touch wakes it.
fn sea_shines(on: &mut Picture, time: f32) {
    let water = Water::new(time, 6.0);
    night(on, time, [0.1, 0.9, 4.6, 5.5], |on, light| {
        let mut water = water;
        sky(on, light, time);
        let force = eased(1.0, 1.5, time) * (1.0 - eased(3.6, 4.2, time));
        let eye = if (1.2..4.8).contains(&time) { Eye::Glad } else { Eye::Open };
        let dolphin = Dolphin { eye, is_moonlit: true, ..HOME }.swims(time, 1.25, 16.0 * force);
        water.show(on, dolphin);
        water.draw(on, light);
        if light == Light::Night {
            for one in 0..26 {
                let since = time - 1.2 - (one % 9) as f32 * 0.32;
                if (0.0..0.75).contains(&since) {
                    let x = 38 + (one * 17) % 66 - (since * 14.0) as i32;
                    let y = SEA + 3 + (one * 7) % 10;
                    let large = i32::from((0.15..0.45).contains(&since));
                    on.fill(x - large, y, 1 + 2 * large, 1, Ink::Light);
                    on.fill(x, y - large, 1, 1 + 2 * large, Ink::Light);
                }
            }
        }
    });
}
