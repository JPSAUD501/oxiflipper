// SPDX-License-Identifier: GPL-3.0-only

//! What happens when it gets dark. The night comes and goes within each of them, so that they meet the others by day.

use std::f32::consts::TAU;

use super::{
    Story,
    stage::{FLIES, GROUND, HOME, LEAPS, LIT, RUNS, SEA, Stage, flies, from_row, leaps, lies, night, sky, within},
};
use crate::{
    dolphin::{Dolphin, Eye},
    motion::{curve, eased, part, path, poses},
    picture::{Ink, Picture, Point},
    stage::{Light, bubble, snores},
    stories::{
        bump, greeting,
        night::{figure, shooting_star, turning},
    },
    things::{burst, crescent, lighthouse},
};

pub const ALL: [Story; 5] = [
    Story { name: "Nap", per_second: 8, passive: (20, sleeps), active: (5, dozes) },
    Story { name: "Lighthouse", per_second: 10, passive: (18, passes_tower), active: (5, light_goes_round) },
    Story { name: "Moonlight", per_second: 10, passive: (17, moon_rises), active: (6, two_leap) },
    Story { name: "Stars", per_second: 10, passive: (17, stars_live), active: (5, stars_fall) },
    Story { name: "Fireworks", per_second: 8, passive: (18, fireworks), active: (5, three_more) },
];

const DARK: Ink = Ink::Dark;
const BRIGHT: Ink = Ink::Light;

/// It tries to stay awake, and sinks a little with each breath.
fn sleeps(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 20.0);
    let rests = |eye: Eye, deep: f32| Dolphin { eye, nod: -66.0, fin: 26.0, ..LIT }.by(0.0, deep);
    let keys = [
        (0.8, LIT),
        (1.3, LIT.with(Eye::Tired)),
        (2.0, rests(Eye::Shut, 2.0)),
        (2.3, Dolphin { nod: -42.0, ..LIT }),
        (3.1, LIT.with(Eye::Tired)),
        (4.0, rests(Eye::Shut, 3.0)),
        (9.4, rests(Eye::Shut, 6.0)),
        (9.8, Dolphin { nod: -44.0, ..rests(Eye::Up, 2.0) }),
        (11.2, Dolphin { nod: -48.0, ..rests(Eye::Tired, 2.0) }),
        (11.8, rests(Eye::Shut, 3.0)),
        (16.0, rests(Eye::Shut, 6.0)),
        (16.4, rests(Eye::Tired, 3.0)),
        // It stretches, and yawns.
        (17.3, Dolphin { eye: Eye::Shut, nod: -6.0, bend: 2.0, tail: -20.0, mouth: 26.0, ..LIT }.by(0.0, -7.0)),
        (17.8, Dolphin { eye: Eye::Shut, nod: -6.0, bend: 2.0, tail: -20.0, mouth: 26.0, ..LIT }.by(0.0, -7.0)),
        (18.5, LIT),
    ];
    let mut dolphin = poses(&keys, time);
    if (4.0..16.0).contains(&time) {
        // As long as it sleeps, it breathes.
        dolphin.at.1 += ((time - 4.0) * TAU / 3.0).sin() * 1.4;
    }
    night(on, time, [1.4, 4.2, 14.4, 16.6], |on, light| {
        sky(on, light, time);
        if light == Light::Night {
            crescent(on, (14.0, 24.0), 9.0, BRIGHT);
            shooting_star(on, (60.0, 14.0), (22.0, 36.0), time - 9.3);
        }
        stage.sea(on, light);
        stage.show(on, dolphin);
        for from in [4.6, 6.1, 7.6, 12.0, 13.5] {
            snores(on, (42.0, 40.0), time - from, light.ink());
        }
        stage.surface(on);
    });
}

/// By day one should not do that.
fn dozes(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let sunk = Dolphin { eye: Eye::Shut, nod: -40.0, heading: 66.0, size: 54.0, ..HOME }.by(1.0, 17.0);
    let keys = [
        (0.0, HOME),
        (0.3, HOME.with(Eye::Tired)),
        (0.8, Dolphin { eye: Eye::Shut, nod: -66.0, ..HOME }.by(0.0, 3.0)),
        (1.9, sunk),
        (2.6, sunk),
        (2.9, Dolphin { eye: Eye::Wide, nod: -24.0, tail: -30.0, ..HOME }.by(0.0, -12.0)),
        (3.3, HOME.with(Eye::Back)),
        (3.8, HOME),
        (4.1, HOME.with(Eye::Glad)),
        (4.7, HOME),
    ];
    stage.sea(on, Light::Day);
    stage.show(on, stage.treads(poses(&keys, time)));
    if time < 1.8 {
        snores(on, (42.0, 40.0), time - 0.8, DARK);
    }
    // Some water got in.
    for (one, x) in [46.0, 51.0, 44.0, 49.0].into_iter().enumerate() {
        let age = (time - 1.7 - 0.2 * one as f32) * 1.6;
        if (0.0..1.0).contains(&age) {
            bubble(on, (x, 72.0 - 12.0 * age), 1.2 + 1.4 * age);
        }
    }
    stage.splash(on, 30.0, time - 2.7, 1.2, DARK);
    stage.surface(on);
}

/// The tower with its light, high over the sea, and the rock on which it stands down to the ground.
fn tower(on: &mut Picture, x: f32, light: Light, beam: Option<(f32, f32)>) {
    // Where the surface is in a wide picture.
    let down = SEA - crate::stage::SEA;
    within(on, 0..SEA + 2, |on| {
        from_row(on, down, |on| lighthouse(on, x, light, beam.filter(|_| light == Light::Night)));
    });
    for side in [
        [(-22.0, 59.0), (-25.0, 72.0), (-22.0, 84.0), (-28.0, 100.0), (-27.0, 119.0)],
        [(20.0, 59.0), (24.0, 74.0), (22.0, 90.0), (29.0, 106.0), (30.0, 119.0)],
        [(-8.0, 70.0), (-4.0, 76.0), (-9.0, 84.0), (-6.0, 90.0), (-7.0, 92.0)],
    ] {
        on.lines(&side.map(|(dx, y)| (x + dx, y)), 1.0, light.ink());
    }
}

/// A light that shows the way finds somebody who knows it.
fn passes_tower(on: &mut Picture, time: f32) {
    const LEAVES: f32 = 6.6;
    const HERE: f32 = 58.0;
    let stage = Stage::new(time, 18.0);
    let x = curve(&[(1.2, 94.0), (4.0, HERE), (13.4, HERE), (16.4, 96.0)], time);
    let aside = LIT.by(-8.0, 0.0);
    let greets = LEAVES + LEAPS;
    let dolphin = if (LEAVES..greets).contains(&time) {
        Dolphin { is_moonlit: true, ..leaps(time - LEAVES, 34.0) }
    } else {
        let keys = [
            (2.2, LIT),
            (2.6, LIT.with(Eye::Wide)),
            (4.0, aside.with(Eye::Wide)),
            (4.7, aside.with(Eye::Shut)),
            (5.3, aside.with(Eye::Glad)),
            (LEAVES, LIT.with(Eye::Glad)),
            (greets, LIT.with(Eye::Glad)),
            (greets + 0.6, aside.with(Eye::Glad)),
            (13.8, aside.with(Eye::Glad)),
            (16.0, LIT),
        ];
        let fin = if (11.0..13.0).contains(&time) { greeting(time) } else { HOME.fin };
        Dolphin { fin, ..stage.treads(poses(&keys, time)) }
    };
    // Twice it goes round. The second time it stops, and in the end it winks.
    let beam = match time {
        4.2..5.9 => turning(0.5 * part(4.2, 5.9, time)),
        7.0..7.5 => Some((68.0 - 40.0 * eased(7.0, 7.5, time), 9.0 + 25.0 * part(7.0, 7.5, time))),
        7.5..8.9 => Some((28.0, 34.0)),
        8.9..9.6 => Some((28.0 - 80.0 * eased(8.9, 9.6, time), 34.0 - 26.0 * part(8.9, 9.6, time))),
        11.2..11.45 | 11.8..12.05 | 12.4..12.65 => Some((26.0, 14.0)),
        _ => None,
    };
    night(on, time, [0.8, 2.8, 14.4, 16.6], |on, light| {
        sky(on, light, time);
        stage.deep(on, light);
        if x < 92.0 {
            tower(on, x, light, beam);
        }
        stage.bed(on, light);
        stage.show(on, dolphin);
        stage.sprays(on, time - LEAVES - RUNS, light);
        stage.surface(on);
    });
}

fn light_goes_round(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let eye = match time {
        1.0..1.6 => Eye::Shut,
        1.6..2.5 => Eye::Wide,
        2.5..4.6 => Eye::Glad,
        _ => Eye::Open,
    };
    let beam = match time {
        0.7..2.0 => turning(0.5 * part(0.7, 2.0, time)),
        2.6..2.85 | 3.2..3.45 => Some((26.0, 14.0)),
        _ => None,
    };
    let fin = if (2.8..4.0).contains(&time) { greeting(time) } else { HOME.fin };
    let aside = -8.0 * (eased(0.1, 0.6, time) - eased(4.0, 4.7, time));
    night(on, time, [0.0, 0.8, 4.0, 4.8], |on, light| {
        sky(on, light, time);
        stage.deep(on, light);
        if light == Light::Night {
            tower(on, 58.0, light, beam);
        }
        stage.bed(on, light);
        stage.show(on, stage.treads(Dolphin { eye, fin, ..LIT }).by(aside, 0.0));
        stage.surface(on);
    });
}

/// A moon as large as in a tale. Its middle is at this row.
fn large_moon(on: &mut Picture, row: f32) {
    let middle = (32.0, row.round());
    within(on, 0..SEA, |on| {
        on.disc(middle, 21.0, BRIGHT);
        for (x, y, radius) in [(-10.0, -8.0, 3.0), (9.0, 7.0, 4.0), (6.0, -12.0, 2.0), (-7.0, 10.0, 1.6)] {
            on.ring((middle.0 + x, middle.1 + y), radius, DARK);
        }
    });
}

/// What it leaves on the water, almost down to the ground.
fn moonshine(on: &mut Picture, row: f32, stage: &Stage) {
    let much = ((80.0 - row) / 46.0).clamp(0.0, 1.0);
    for (line, wide) in (0..).zip([36.0, 30.0, 32.0, 24.0, 26.0, 18.0, 20.0, 12.0, 14.0, 7.0, 8.0, 3.0]) {
        let wide = (wide * much) as i32;
        let shift = (stage.water.surface(line * 5) - SEA) * if line % 2 == 0 { 2 } else { -2 };
        on.fill(32 - wide / 2 + shift, SEA + 4 + 5 * line, wide, 1, BRIGHT);
    }
}

/// Twice it leaps, right through the light.
fn moon_rises(on: &mut Picture, time: f32) {
    const FIRST: f32 = 6.0;
    const AGAIN: f32 = FIRST + LEAPS + 0.4;
    let stage = Stage::new(time, 17.0);
    let row = curve(&[(2.4, 84.0), (5.4, 33.0), (12.4, 33.0), (14.6, 84.0)], time);
    let keys = [
        (2.6, LIT),
        (3.4, LIT.with(Eye::Back)),
        (4.6, Dolphin { eye: Eye::Wide, nod: -30.0, ..LIT }),
        (5.8, LIT.with(Eye::Glad)),
        (14.6, LIT),
    ];
    let dolphin = match time {
        FIRST..AGAIN if time < FIRST + LEAPS => leaps(time - FIRST, 34.0),
        AGAIN.. if time < AGAIN + LEAPS => {
            // And once around itself.
            let mut dolphin = leaps(time - AGAIN, 32.0);
            dolphin.heading += 360.0 * eased(0.2, 0.8, (time - AGAIN - RUNS) / FLIES)
                - if time > AGAIN + RUNS + FLIES { 360.0 } else { 0.0 };
            dolphin
        }
        _ => stage.treads(poses(&keys, time)),
    };
    let dolphin = Dolphin { is_moonlit: true, ..dolphin };
    night(on, time, [0.8, 2.6, 14.0, 16.0], |on, light| {
        sky(on, light, time);
        if light == Light::Night && row < 82.0 {
            large_moon(on, row);
        }
        stage.deep(on, light);
        if light == Light::Night {
            moonshine(on, row, &stage);
        }
        stage.bed(on, light);
        stage.show(on, dolphin);
        stage.sprays(on, time - FIRST - RUNS, light);
        stage.sprays(on, time - AGAIN - RUNS, light);
        stage.surface(on);
    });
}

/// It is not alone.
fn two_leap(on: &mut Picture, time: f32) {
    const FROM: f32 = 0.9;
    let stage = Stage::new(time, 6.0);
    let large = Dolphin { is_moonlit: true, ..leaps(time - FROM, 32.0) };
    let dolphin = if time < FROM + LEAPS { large } else { stage.treads(LIT.with(Eye::Glad)) };
    let dolphin = if time > 5.4 { dolphin.with(Eye::Open) } else { dolphin };
    let way = part(1.9, 3.3, time);
    let small = flies(way, 40.0);
    let small = Dolphin { size: 28.0, is_moonlit: true, at: (small.at.0 - 6.0, small.at.1), ..small };
    night(on, time, [0.0, 0.9, 4.8, 5.8], |on, light| {
        sky(on, light, time);
        if light == Light::Night {
            large_moon(on, 33.0);
        }
        stage.deep(on, light);
        if light == Light::Night {
            moonshine(on, 33.0, &stage);
        }
        stage.bed(on, light);
        stage.show(on, dolphin);
        if way > 0.0 && way < 1.0 {
            // It comes up from below the picture, and goes there again.
            let under = 60.0 * ((way - 0.5).abs() - 0.36).max(0.0) / 0.14;
            stage.show(on, small.by(0.0, under));
        }
        stage.sprays(on, time - FROM - RUNS, light);
        stage.splash(on, 16.0, time - 2.15, 0.8, light.ink());
        stage.splash(on, 36.0, time - 3.05, 0.9, light.ink());
        stage.surface(on);
    });
}

/// There is somebody it knows among them, and for once that one comes down: from the sky to the ground of the sea.
fn stars_live(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 17.0);
    let far = |x: f32, y: f32, heading: f32| Dolphin { bend: 18.0, size: 40.0, ..lies(x, y, heading) };
    let keys = [
        (8.0, far(32.0, 28.0, 8.0)),
        (8.8, far(30.0, 30.0, 0.0)),
        (9.6, far(33.0, 24.0, 20.0)),
        (10.4, far(40.0, 26.0, -8.0)),
        (11.2, Dolphin { bend: 34.0, ..far(50.0, 44.0, -62.0) }),
        (12.0, Dolphin { bend: 16.0, ..far(54.0, 78.0, -84.0) }),
        (12.8, Dolphin { bend: 10.0, ..far(54.0, 108.0, -88.0) }),
    ];
    let star = poses(&keys, time).swims(time, 1.25, 14.0 * eased(8.0, 8.6, time) * (1.0 - eased(10.6, 11.2, time)));
    let eye = match time {
        2.6..8.2 => Eye::Up,
        8.2..9.2 => Eye::Wide,
        9.2..11.0 => Eye::Up,
        11.0..11.6 => Eye::Open,
        11.6..13.0 => Eye::Down,
        13.0..15.8 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(2.4, -52.0), (3.2, -30.0), (10.6, -30.0), (11.8, -64.0), (12.8, -64.0), (13.6, -52.0)], time);
    night(on, time, [0.8, 2.6, 14.0, 16.0], |on, light| {
        if light == Light::Night {
            on.fill(0, 0, on.width, on.height, DARK);
            for (x, y) in [(3, 16), (60, 14), (5, 50), (58, 50), (46, 12), (14, 13), (61, 34), (2, 33)] {
                on.dot(x, y, BRIGHT);
            }
        }
        stage.sea(on, light);
        if light == Light::Night {
            // It still shines where it went, and that goes out from there.
            for one in 0..16 {
                let age = time - 11.6 - 0.06 * one as f32;
                if (0.0..1.8).contains(&age) {
                    let side = (one % 2 * 2 - 1) as f32;
                    let x = 54.0 + side * age * (5.0 + 4.0 * (one % 4) as f32);
                    let size = 1 + i32::from(age < 0.8);
                    on.fill(x as i32, SEA + 5 + one * 11 % 55, size, 1, BRIGHT);
                }
            }
            // The last thing it does before it comes is wink.
            if time < 12.8 {
                let lines = if (7.7..7.9).contains(&time) { 0.0 } else { (time - 5.9) * 5.6 };
                within(on, 0..GROUND, |on| figure(on, star, (time - 2.8) * 4.2, lines, time > 7.9));
            }
        }
        stage.show(on, stage.treads(Dolphin { eye, nod, ..LIT }));
        stage.splash(on, 54.0, time - 11.3, 1.2, light.ink());
        stage.splash(on, 52.0, time - 11.7, 0.9, light.ink());
        stage.surface(on);
    });
}

fn stars_fall(on: &mut Picture, time: f32) {
    let stage = Stage::new(time, 5.0);
    let eye = match time {
        0.7..3.0 => Eye::Up,
        3.0..3.4 => Eye::Shut,
        3.4..4.6 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(0.4, -52.0), (0.9, -26.0), (2.8, -26.0), (3.4, -52.0)], time);
    const FALLS: [(f32, Point, Point); 5] = [
        (0.8, (46.0, 11.0), (10.0, 38.0)),
        (1.4, (63.0, 14.0), (48.0, 44.0)),
        (1.7, (30.0, 10.0), (3.0, 30.0)),
        (2.2, (62.0, 26.0), (52.0, 55.0)),
        (2.5, (52.0, 11.0), (14.0, 40.0)),
    ];
    night(on, time, [0.0, 0.8, 4.0, 4.8], |on, light| {
        sky(on, light, time);
        stage.sea(on, light);
        if light == Light::Night {
            for (from, one, other) in FALLS {
                shooting_star(on, one, other, time - from);
            }
        }
        stage.show(on, stage.treads(Dolphin { eye, nod, ..LIT }));
        stage.surface(on);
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

const GOES_UP: f32 = 1.0;

impl Rocket {
    fn draw(&self, on: &mut Picture, time: f32) {
        let up = part(self.starts, self.starts + GOES_UP, time);
        if up > 0.0 && up < 1.0 {
            let place = |up: f32| {
                let slows = 1.0 - (1.0 - up).powi(2);
                (self.from + (self.top.0 - self.from) * up, SEA as f32 + (self.top.1 - SEA as f32) * slows)
            };
            on.line(place((up - 0.14).max(0.0)), place(up), 1.0, BRIGHT);
        }
        let age = time - self.starts - GOES_UP;
        within(on, 0..SEA, |on| burst(on, self.top, age, self.size, self.rays, BRIGHT));
        // The sea sees it as well, a long way down.
        if (0.0..0.8).contains(&age) {
            for line in 0..9 {
                let wide = (self.size * (1.0 - age) * (1.5 - 0.15 * line as f32)) as i32;
                on.fill(self.top.0 as i32 - wide / 2, SEA + 4 + 5 * line, wide, 1, BRIGHT);
            }
        }
    }
}

/// Somewhere over there they have a feast. One of the rockets has not learned it yet.
fn fireworks(on: &mut Picture, time: f32) {
    const ALL: [Rocket; 8] = [
        Rocket { from: 52.0, starts: 2.8, top: (44.0, 24.0), size: 16.0, rays: 10 },
        Rocket { from: 8.0, starts: 5.0, top: (15.0, 26.0), size: 12.0, rays: 8 },
        Rocket { from: 56.0, starts: 6.3, top: (52.0, 34.0), size: 11.0, rays: 8 },
        Rocket { from: 24.0, starts: 6.8, top: (30.0, 21.0), size: 14.0, rays: 10 },
        Rocket { from: 60.0, starts: 7.5, top: (54.0, 20.0), size: 11.0, rays: 9 },
        // The one after which all of them wait.
        Rocket { from: 40.0, starts: 12.2, top: (33.0, 28.0), size: 26.0, rays: 14 },
        Rocket { from: 58.0, starts: 12.6, top: (54.0, 18.0), size: 11.0, rays: 9 },
        Rocket { from: 6.0, starts: 12.9, top: (10.0, 20.0), size: 11.0, rays: 8 },
    ];
    let stage = Stage::new(time, 18.0);
    let dud = path(&[(9.9, (54.0, 58.0)), (10.7, (52.0, 20.0)), (11.1, (51.0, 21.0)), (11.8, (49.0, 60.0))], time);
    let eye = match time {
        3.0..3.8 => Eye::Up,
        3.8..4.8 => Eye::Wide,
        4.8..6.0 => Eye::Up,
        6.0..9.6 => Eye::Glad,
        9.6..11.1 => Eye::Up,
        11.1..11.9 => Eye::Tired,
        11.9..13.2 => Eye::Up,
        13.2..13.7 => Eye::Wide,
        13.7..16.6 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(
        &[(2.6, -52.0), (3.2, -28.0), (11.0, -28.0), (11.6, -60.0), (12.2, -28.0), (14.6, -28.0), (15.4, -52.0)],
        time,
    );
    let back = bump(time, 13.3, 0.4) * 4.0;
    let fin = if (14.0..15.4).contains(&time) { greeting(time) } else { HOME.fin };
    night(on, time, [0.8, 2.6, 15.0, 17.0], |on, light| {
        sky(on, light, time);
        stage.sea(on, light);
        if light == Light::Night {
            ALL.iter().for_each(|rocket| rocket.draw(on, time));
            if (9.9..11.8).contains(&time) {
                // It turns over, and that was all.
                on.line(dud, (dud.0, dud.1 + 3.0), 1.0, BRIGHT);
                if (10.7..11.0).contains(&time) {
                    burst(on, dud, time - 10.7, 3.0, 5, BRIGHT);
                }
            }
        }
        stage.show(on, stage.treads(Dolphin { eye, nod, fin, ..LIT }).by(-back, back));
        stage.splash(on, 49.0, time - 11.75, 0.4, light.ink());
        stage.surface(on);
    });
}

fn three_more(on: &mut Picture, time: f32) {
    const ALL: [Rocket; 4] = [
        Rocket { from: 20.0, starts: 0.4, top: (15.0, 24.0), size: 12.0, rays: 10 },
        Rocket { from: 54.0, starts: 0.8, top: (50.0, 30.0), size: 12.0, rays: 9 },
        Rocket { from: 34.0, starts: 1.3, top: (32.0, 18.0), size: 11.0, rays: 9 },
        Rocket { from: 46.0, starts: 1.9, top: (36.0, 28.0), size: 22.0, rays: 12 },
    ];
    let stage = Stage::new(time, 5.0);
    let eye = match time {
        0.6..1.5 => Eye::Up,
        1.5..4.5 => Eye::Glad,
        _ => Eye::Open,
    };
    let nod = curve(&[(0.4, -52.0), (0.9, -28.0), (3.4, -28.0), (4.0, -52.0)], time);
    night(on, time, [0.0, 0.7, 4.0, 4.8], |on, light| {
        sky(on, light, time);
        stage.sea(on, light);
        if light == Light::Night {
            ALL.iter().for_each(|rocket| rocket.draw(on, time));
        }
        stage.show(on, stage.treads(Dolphin { eye, nod, ..LIT }));
        stage.surface(on);
    });
}
