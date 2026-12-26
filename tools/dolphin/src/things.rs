// SPDX-License-Identifier: GPL-3.0-only

//! Things that turn, open or move by themselves. They are made of shapes, so each has as many pictures as it needs.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::{
    picture::{Ink, Picture, Point, distance, distance_to_line, is_inside},
    stage::{BED, Light},
};

/// Where a place is for something that has its middle there and is turned, in degrees against the clock: how far along it,
/// and how far to its upper side.
fn turned(place: Point, middle: Point, angle: f32) -> Point {
    let (sin, cos) = angle.to_radians().sin_cos();
    let (dx, dy) = (place.0 - middle.0, middle.1 - place.1);
    (dx * cos + dy * sin, dy * cos - dx * sin)
}

/// A light shape with a dark edge as wide as a dot. `far` is how far a place is inside of it, and less than 0 outside.
fn solid(on: &mut Picture, far: impl Fn(Point) -> f32) {
    on.shape(Ink::Dark, |place| far(place) >= 0.0);
    on.shape(Ink::Light, |place| far(place) >= 1.1);
}

/// The same places, moved to the side.
fn aside(x: f32, points: &[Point]) -> Vec<Point> {
    points.iter().map(|(dx, y)| (x + dx, *y)).collect()
}

pub fn ball(on: &mut Picture, middle: Point, turns: f32) {
    let middle = (middle.0.round() + 0.5, middle.1.round() + 0.5);
    solid(on, |place| 5.6 - distance(place, middle));
    on.shape(Ink::Dark, |place| {
        let way = (place.1 - middle.1).atan2(place.0 - middle.0) / TAU + turns;
        distance(place, middle) <= 5.6 && (way * 2.0).rem_euclid(1.0) < 0.5
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bottle {
    /// With a letter in it.
    Closed,
    Empty,
}

/// Its neck points along the angle.
pub fn bottle(on: &mut Picture, middle: Point, angle: f32, state: Bottle) {
    let local = |place| turned(place, middle, angle);
    solid(on, |place| {
        let (along, aside) = local(place);
        // Its body, its shoulder, its neck, and the lip around its mouth.
        let half = match along {
            ..6.0 => 6.4,
            6.0..9.0 => 6.4 - (along - 6.0) * 1.2,
            _ if along > 14.4 => 3.8,
            _ => 2.8,
        };
        (half - aside.abs()).min(along + 13.0).min(16.6 - along)
    });
    if state == Bottle::Empty {
        return;
    }
    for (from, to, half, ink) in [
        (15.5, 20.0, 1.9, Ink::Dark),
        (-9.0, 4.0, 2.8, Ink::Dark),
        (-8.0, 3.0, 1.7, Ink::Light),
        (-7.0, 2.0, 0.5, Ink::Dark),
    ] {
        on.shape(ink, |place| {
            let (along, aside) = local(place);
            (from..to).contains(&along) && aside.abs() <= half
        });
    }
}

/// A sheet of paper that is rolled up at both ends. `wide` is how much of it one sees, and `beat` moves what is on it.
pub fn letter(on: &mut Picture, (x, y): Point, wide: f32, beat: f32) {
    if wide > 2.0 {
        solid(on, |place| (wide / 2.0 - (place.0 - x).abs()).min(11.0 - (place.1 - y).abs()));
        if wide > 20.0 {
            heart(on, (x, y), 6.4 + beat, Ink::Dark);
        }
    }
    for side in [-1.0, 1.0] {
        let roll = x + side * wide / 2.0;
        solid(on, |place| (2.6 - (place.0 - roll).abs()).min(13.0 - (place.1 - y).abs()));
    }
}

pub fn heart(on: &mut Picture, (x, y): Point, size: f32, ink: Ink) {
    // On a whole dot, or it loses the notch between its halves.
    let (x, y) = (x.floor() + 0.5, y.round());
    on.shape(ink, |place| {
        let (dx, dy) = ((place.0 - x) / size, (y - place.1) / size + 0.12);
        (dx * dx + dy * dy - 0.72).powi(3) - dx * dx * dy.powi(3) <= 0.0
    });
}

/// Folded out of paper, with somebody small in it who may greet. `lean` is in degrees.
pub fn boat(on: &mut Picture, middle: Point, lean: f32, greets: bool) {
    let (sin, cos) = lean.to_radians().sin_cos();
    let at = |(across, up): Point| (middle.0 + across * cos - up * sin, middle.1 - up * cos - across * sin);
    let sail = [(-9.0, 5.0), (-1.0, 17.0), (6.0, 5.0)].map(at);
    let hull = [(-16.0, 9.0), (-9.0, 4.5), (8.0, 4.5), (15.0, 9.0), (9.0, -2.0), (-10.0, -2.0), (-16.0, 9.0)].map(at);
    on.polygon(&sail, Ink::Light);
    on.lines(&sail, 1.0, Ink::Dark);
    on.line(sail[1], at((-1.0, 5.0)), 1.0, Ink::Dark);
    let head = at((8.5, 10.0));
    on.disc(head, 3.2, Ink::Dark);
    on.dot((head.0 - 1.5) as i32, (head.1 - 1.0) as i32, Ink::Light);
    on.dot((head.0 + 1.5) as i32, (head.1 - 1.0) as i32, Ink::Light);
    if greets {
        on.line(at((11.5, 10.0)), at((14.0, 15.0)), 1.6, Ink::Dark);
    }
    on.polygon(&hull, Ink::Light);
    on.lines(&hull, 1.0, Ink::Dark);
}

/// It stands on the ground, with its left side here. `open` goes from 0 to 1, and `lives` draws who is in it.
pub fn chest(on: &mut Picture, x: f32, open: f32, lives: impl FnOnce(&mut Picture)) {
    let floor = BED as f32;
    let side = |place: Point| (place.0 - x).min(x + 28.0 - place.0);
    let lid = floor - 11.0 - open * 9.0;
    solid(on, |place| {
        let round = (lid - place.1 - 3.0).max(0.0);
        side(place).min(lid - place.1).min(place.1 - lid + 8.0) - round * round * 0.12
    });
    if open > 0.05 {
        on.shape(Ink::Dark, |place| side(place) >= 1.0 && (lid..floor - 10.0).contains(&place.1));
    }
    let before = on.clone();
    lives(on);
    for (x, y) in before.places().filter(|(_, y)| *y >= BED - 1) {
        // Whoever is in it is not in the ground.
        on.dot(x, y, if before.is_dark(x, y) { Ink::Dark } else { Ink::Light });
    }
    solid(on, |place| side(place).min(place.1 - floor + 11.0).min(floor + 1.0 - place.1));
    let lock = (x + 14.0, floor - 8.5);
    on.shape(Ink::Dark, |place| (place.0 - lock.0).abs() <= 3.0 && (place.1 - lock.1).abs() <= 2.6);
    on.fill(lock.0 as i32 - 1, lock.1 as i32, 2, 2, Ink::Light);
    for edge in [x + 5.0, x + 22.0] {
        on.fill(edge as i32, floor as i32 - 10, 1, 10, Ink::Dark);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Eyes {
    Open,
    Shut,
    Glad,
}

/// The place is the middle of its head. `greets` is the time, while it does that with one arm.
pub fn octopus(on: &mut Picture, (x, y): Point, eyes: Eyes, greets: Option<f32>) {
    if let Some(time) = greets {
        let wave = (time * 9.0).sin() * 3.0;
        let bend = (x + 13.0 + wave * 0.5, y - 5.0);
        arm(on, &[(x + 6.0, y + 7.0), (x + 12.0, y + 2.0), bend, (x + 15.0 + wave, y - 10.0)]);
    }
    for side in [-1.0, 1.0] {
        arm(on, &[(x + side * 5.0, y + 8.0), (x + side * 11.0, y + 11.0), (x + side * 14.0, y + 7.0)]);
    }
    solid(on, |place| {
        let (dx, dy) = ((place.0 - x) / 9.0, (place.1 - y) / if place.1 < y { 9.0 } else { 14.0 });
        (1.0 - dx.hypot(dy)) * 9.0
    });
    for (dx, dy) in [(-3, -6), (-5, -4), (-2, -4)] {
        on.dot(x as i32 + dx, y as i32 + dy, Ink::Dark);
    }
    for side in [-1.0, 1.0] {
        let (ex, ey) = (x + side * 3.6, y + 0.5);
        match eyes {
            Eyes::Open => on.disc((ex, ey), 1.9, Ink::Dark),
            Eyes::Shut => on.fill(ex as i32 - 1, ey as i32, 3, 1, Ink::Dark),
            Eyes::Glad => {
                on.lines(&[(ex - 1.6, ey + 1.0), (ex, ey - 0.8), (ex + 1.6, ey + 1.0)], 1.3, Ink::Dark);
            }
        }
    }
}

fn arm(on: &mut Picture, points: &[Point]) {
    on.lines(points, 4.4, Ink::Dark);
    on.lines(points, 2.2, Ink::Light);
}

/// Two arms of it over an edge, in front of what that belongs to.
pub fn arms(on: &mut Picture, x: f32, edge: f32) {
    for side in [-1.0, 1.0] {
        arm(on, &[(x + side * 8.0, edge - 1.0), (x + side * 9.5, edge + 4.5)]);
    }
}

/// A tower with a light, on a rock. `beam` says how far up or down that shines, and how wide it is far away.
pub fn lighthouse(on: &mut Picture, x: f32, light: Light, beam: Option<(f32, f32)>) {
    let lamp = (x, 21.0);
    let (ink, back) = (light.ink(), light.sky());
    if let Some((tilt, half)) = beam {
        let far = x - 150.0;
        on.polygon(&[lamp, (far, lamp.1 + tilt - half), (far, lamp.1 + tilt + half)], ink);
    }
    on.polygon(&aside(x, &[(-6.5, 27.0), (6.5, 27.0), (10.0, 54.0), (-10.0, 54.0)]), back);
    on.polygon(&aside(x, &[(-5.0, 28.0), (5.0, 28.0), (8.0, 54.0), (-8.0, 54.0)]), ink);
    on.polygon(&aside(x, &[(-4.8, 34.0), (4.8, 34.0), (5.8, 40.0), (-5.8, 40.0)]), back);
    on.polygon(&aside(x, &[(-5.6, 46.0), (5.6, 46.0), (6.6, 51.0), (-6.6, 51.0)]), back);
    let left = x.round() as i32;
    on.fill(left - 7, 26, 14, 2, ink);
    on.fill(left - 4, 18, 8, 8, ink);
    on.fill(left - 2, 19, 4, 6, back);
    on.fill(left - 1, 20, 2, 3, ink);
    on.polygon(&aside(x, &[(-6.0, 18.0), (0.0, 12.0), (6.0, 18.0)]), ink);
    let rock = [(-23.0, 64.0), (-20.0, 52.0), (-13.0, 47.0), (-3.0, 45.0), (9.0, 46.0), (17.0, 50.0), (22.0, 64.0)];
    on.polygon(&aside(x, &rock), ink);
    on.lines(&aside(x, &[(-14.0, 51.0), (-10.0, 49.0), (-6.0, 51.0)]), 1.0, back);
    on.lines(&aside(x, &[(3.0, 50.0), (7.0, 48.0), (11.0, 50.0)]), 1.0, back);
}

/// A thin moon.
pub fn crescent(on: &mut Picture, middle: Point, radius: f32, ink: Ink) {
    let shade = (middle.0 - radius * 0.5, middle.1 - radius * 0.28);
    on.shape(ink, |place| distance(place, middle) <= radius && distance(place, shade) > radius * 0.95);
}

/// A sun with rays that turn.
pub fn sun(on: &mut Picture, middle: Point, radius: f32, turn: f32) {
    on.disc(middle, radius, Ink::Light);
    on.ring(middle, radius, Ink::Dark);
    for ray in 0..8 {
        let (sin, cos) = ((ray as f32 + turn) * PI / 4.0).sin_cos();
        let far = |far: f32| (middle.0 + cos * far, middle.1 + sin * far);
        on.line(far(radius + 2.5), far(radius + 5.0), 1.3, Ink::Dark);
    }
}

/// It swims at the surface and leans with the waves, with a lamp and an aerial. The place is where it goes into the water.
/// Gives the tip of the aerial.
pub fn buoy(on: &mut Picture, (x, y): Point, lean: f32, is_lit: bool) -> Point {
    let (sin, cos) = lean.to_radians().sin_cos();
    let at = |(across, up): Point| (x + across * cos + up * sin, y - up * cos + across * sin);
    let body = [(-9.0, 4.0), (9.0, 4.0), (10.0, -3.0), (-10.0, -3.0)].map(at);
    let cage = [(-6.0, 4.0), (-2.5, 17.0), (2.5, 17.0), (6.0, 4.0)].map(at);
    on.polygon(&cage, Ink::Light);
    on.lines(&cage, 1.6, Ink::Dark);
    on.line(at((-5.0, 8.0)), at((3.6, 13.0)), 1.0, Ink::Dark);
    on.line(at((5.0, 8.0)), at((-3.6, 13.0)), 1.0, Ink::Dark);
    on.polygon(&body, Ink::Dark);
    on.line(at((0.0, 17.0)), at((0.0, 31.0)), 1.6, Ink::Dark);
    let lamp = at((0.0, 20.0));
    on.disc(lamp, 3.4, Ink::Dark);
    if !is_lit {
        on.disc(lamp, 2.2, Ink::Light);
    }
    at((0.0, 31.0))
}

/// It lies on the ground, with its left side here. `open` goes from 0 to 1, and `shines` is the time while its pearl does.
pub fn clam(on: &mut Picture, x: f32, open: f32, shines: Option<f32>) {
    let floor = BED as f32 - 1.0;
    shell(on, (x + 32.0, floor - 5.0), open * 46.0, false);
    if open > 0.25 {
        let pearl = (x + 14.0, floor - 9.0);
        solid(on, |place| 4.4 - distance(place, pearl));
        on.dot(pearl.0 as i32 - 2, pearl.1 as i32 - 2, Ink::Dark);
        if let Some(time) = shines {
            for ray in 0..7 {
                let long = 3.0 + ((time * 5.0 + ray as f32 * 2.0).sin() * 1.6).round();
                let (sin, cos) = (PI * 0.92 + ray as f32 * PI / 7.5).sin_cos();
                let far = |far: f32| (pearl.0 + cos * far, pearl.1 + sin * far);
                on.line(far(6.5), far(6.5 + long), 1.0, Ink::Dark);
            }
        }
    }
    shell(on, (x + 32.0, floor - 5.0), 0.0, true);
}

/// One half of it, which lies to the left of its hinge or is turned up from there.
fn shell(on: &mut Picture, hinge: Point, tilt: f32, is_lower: bool) {
    // How far from the hinge, from 0 to 1, and how far from the edge where both halves meet.
    let local = |place: Point| {
        let (back, up) = turned(place, hinge, -tilt);
        (-back / 32.0, if is_lower { -up } else { up })
    };
    let high = if is_lower { 6.0 } else { 9.5 };
    let far = |place: Point| {
        let (along, up) = local(place);
        if !(0.0..1.0).contains(&along) {
            return -1.0;
        }
        let round = 1.0 - (along * 2.0 - 1.0).powi(2);
        let round = high * round.max(0.0).powf(0.6);
        // Its outer edge has a round bow between each two ribs.
        let bows = (along * PI * 6.0).sin().abs() * 1.2;
        (up + 0.4).min(round + bows - up)
    };
    solid(on, far);
    for rib in 1..6 {
        let to = rib as f32 / 6.0;
        on.shape(Ink::Dark, |place| {
            let (along, up) = local(place);
            far(place) > 0.0 && up > 1.5 && (along - 0.5 - (to - 0.5) * (0.35 + up / high * 0.65)).abs() * 32.0 < 0.5
        });
    }
}

/// A card, as one carries it in a pocket.
pub fn card(on: &mut Picture, middle: Point, angle: f32) {
    let local = |place| turned(place, middle, angle);
    solid(on, |place| {
        let (along, aside) = local(place);
        (8.5 - along.abs()).min(5.6 - aside.abs())
    });
    on.shape(Ink::Dark, |place| {
        let (along, aside) = local(place);
        let is_chip = (-6.0..-2.0).contains(&along) && (-1.0..2.4).contains(&aside);
        is_chip || (0.0..6.0).contains(&along) && (-3.4..-2.2).contains(&aside)
    });
}

/// What is on the screen of the television.
pub enum Shows<'a> {
    Nothing,
    /// A line, from 1 on shorter.
    Line(f32),
    Snow(u32),
    Film(&'a dyn Fn(&mut Picture)),
}

/// How large that screen is.
pub const SCREEN: (i32, i32) = (32, 24);

/// An old one that somebody threw into the sea, with its left side here.
pub fn television(on: &mut Picture, x: f32, shows: &Shows<'_>) {
    let (left, top) = (x.round() as i32, BED - 34);
    let far = |place: Point| {
        let (dx, dy) = (place.0 - left as f32, place.1 - top as f32);
        dx.min(46.0 - dx).min(dy).min(32.0 - dy)
    };
    on.lines(&[(x + 12.0, top as f32 - 9.0), (x + 21.0, top as f32), (x + 32.0, top as f32 - 11.0)], 1.3, Ink::Dark);
    on.fill(left + 6, BED - 2, 4, 3, Ink::Dark);
    on.fill(left + 36, BED - 2, 4, 3, Ink::Dark);
    solid(on, far);
    let (width, height) = SCREEN;
    let mut screen = Picture::new(width, height);
    match shows {
        Shows::Nothing => screen.fill(0, 0, width, height, Ink::Dark),
        Shows::Line(long) => {
            screen.fill(0, 0, width, height, Ink::Dark);
            let long = (long * 14.0) as i32;
            screen.fill(width / 2 - long - 1, height / 2, 2 * long + 2, 1, Ink::Light);
        }
        Shows::Snow(seed) => {
            for (x, y) in screen.places() {
                let mut mixed = (x as u32 * 73 + y as u32 * 7919 + seed * 977).wrapping_mul(2_654_435_761);
                mixed = (mixed ^ mixed >> 15).wrapping_mul(0x2c1b_3c6d);
                if (mixed ^ mixed >> 12) % 5 < 2 {
                    screen.dot(x, y, Ink::Dark);
                }
            }
        }
        Shows::Film(draw) => draw(&mut screen),
    }
    on.fill(left + 3, top + 3, width + 2, height + 2, Ink::Dark);
    for (x, y) in screen.places() {
        let is_corner = (x == 0 || x == width - 1) && (y == 0 || y == height - 1);
        if !is_corner {
            on.dot(left + 4 + x, top + 4 + y, if screen.is_dark(x, y) { Ink::Dark } else { Ink::Light });
        }
    }
    on.disc((left as f32 + 41.5, top as f32 + 7.5), 1.9, Ink::Dark);
    on.disc((left as f32 + 41.5, top as f32 + 13.5), 1.9, Ink::Dark);
    for row in [20, 22, 24, 26] {
        on.fill(left + 40, top + row, 4, 1, Ink::Dark);
    }
}

/// One that flies to the left. `flap` goes from -1, with its wings down, to 1.
pub fn flying_gull(on: &mut Picture, (x, y): Point, flap: f32) {
    let at = |(across, up): Point| (x + across, y - up);
    let wing = |on: &mut Picture, from: f32, aside: f32| {
        let (tip, elbow) = (flap * 11.0 + 2.0, flap * 5.0 + 4.0);
        let points = [
            (from - 2.0, 2.0),
            (from + aside * 0.5, elbow),
            (from + aside, tip),
            (from + aside * 0.55, elbow - 4.0),
            (from + 3.0, 0.0),
        ]
        .map(at);
        on.polygon(&points, Ink::Light);
        on.lines(&points, 1.0, Ink::Dark);
        on.line(at((from + aside * 0.8, elbow + (tip - elbow) * 0.6)), points[2], 1.8, Ink::Dark);
    };
    wing(on, 1.0, 13.0);
    solid(on, |place| {
        let (dx, dy) = ((place.0 - x) / 8.5, (place.1 - y) / 3.8);
        ((1.0 - dx.hypot(dy)) * 4.0).max(3.4 - distance(place, at((-7.0, 2.0))))
    });
    on.line(at((-10.0, 1.6)), at((-13.0, 0.6)), 1.6, Ink::Dark);
    let eye = at((-7.5, 2.6));
    on.dot(eye.0 as i32, eye.1 as i32, Ink::Dark);
    on.line(at((8.0, 0.0)), at((11.0, 1.0)), 2.0, Ink::Dark);
    wing(on, -1.0, -9.0);
}

/// The eye of a submarine. It looks to one side, from -1 to 1, and `lid` is how far it is shut.
pub fn periscope(on: &mut Picture, x: f32, top: f32, looks: f32, lid: f32) {
    let (left, row) = (x.round() as i32, top.round() as i32);
    on.fill(left - 4, row + 10, 8, 60, Ink::Dark);
    on.fill(left - 3, row + 10, 6, 60, Ink::Light);
    on.fill(left + 1, row + 10, 1, 60, Ink::Dark);
    let middle = (left as f32 + looks * 3.0, row as f32 + 7.0);
    solid(on, |place| (10.0 - (place.0 - middle.0).abs()).min(7.0 - (place.1 - middle.1).abs()));
    // Seen from the side its glass is narrow, and round from the front.
    let (glass, narrow) = (middle.0 + looks * 5.0, 1.0 - 0.35 * looks.abs());
    let is_in = |place: Point, aside: f32, radius: f32| {
        ((place.0 - glass - aside) / narrow).hypot(place.1 - middle.1) <= radius
    };
    on.shape(Ink::Dark, |place| is_in(place, 0.0, 5.2));
    on.shape(Ink::Light, |place| is_in(place, 0.0, 4.1) && place.1 > middle.1 - 4.1 + 8.2 * lid);
    if lid < 0.6 {
        on.shape(Ink::Dark, |place| is_in(place, looks, 2.0));
    }
}

/// Ice that swims, with its upper side at this row.
pub fn floe(on: &mut Picture, x: f32, top: f32) {
    let shape =
        [(-20.0, 2.0), (-13.0, 0.0), (15.0, 0.0), (21.0, 3.0), (17.0, 9.0), (10.0, 12.0), (-14.0, 12.0), (-20.0, 2.0)];
    let at = |points: &[Point]| points.iter().map(|(dx, dy)| (x + dx, top + dy)).collect::<Vec<_>>();
    on.polygon(&at(&shape), Ink::Light);
    on.lines(&at(&shape), 1.0, Ink::Dark);
    on.lines(&at(&[(-13.0, 3.0), (-3.0, 4.0), (2.0, 7.0)]), 1.0, Ink::Dark);
    on.line(at(&[(9.0, 3.0)])[0], at(&[(15.0, 5.0)])[0], 1.0, Ink::Dark);
}

/// A rocket that bursts here. `age` is in seconds since then.
pub fn burst(on: &mut Picture, (x, y): Point, age: f32, size: f32, rays: i32, ink: Ink) {
    if !(0.0..1.5).contains(&age) {
        return;
    }
    let far = size * (1.0 - (-3.2 * age).exp());
    let long = (size * 0.55 * (1.0 - age / 0.9)).max(0.0);
    let fall = 7.0 * age * age;
    for (ray, (part, turn)) in (0..rays).flat_map(|ray| [(1.0, 0.0), (0.55, 0.5)].map(|ring| (ray, ring))) {
        let (sin, cos) = ((ray as f32 + turn) * TAU / rays as f32).sin_cos();
        let at = |far: f32| (x + cos * far, y + sin * far * 0.9 + fall);
        if age < 0.9 {
            on.line(at(((far - long) * part).max(1.0)), at(far * part), 1.0, ink);
        }
        // In the end they are sparks, and go out one after the other.
        if (ray * 7 % 5) as f32 * 0.1 + 1.0 > age {
            let ((x, y), large) = (at(far * part), 1 + i32::from(age < 0.7 && turn == 0.0));
            on.fill(x as i32, y as i32, large, large, ink);
        }
    }
}

/// Light in the dark. `beat` goes from 0, when it is wide, to 1, when it closes and swims up.
pub fn jellyfish(on: &mut Picture, (x, y): Point, size: f32, beat: f32, time: f32) {
    let (wide, high) = (size * (1.0 - 0.28 * beat), size * (0.8 + 0.25 * beat));
    for arm in 0..5 {
        let from = x + wide * 0.8 * (arm as f32 - 2.0) / 2.2;
        for down in 0..(size * (1.3 + 0.4 * (arm % 2) as f32)) as i32 {
            let sway = (down as f32 * 0.45 - time * 5.0 + arm as f32).sin() * (0.4 + down as f32 * 0.09);
            on.dot((from + sway) as i32, (y + 1.0) as i32 + down, Ink::Light);
        }
    }
    let bell = |place: Point| {
        let (dx, dy) = ((place.0 - x) / wide, (place.1 - y) / high);
        if dy > 0.08 { -9.0 } else { (1.0 - dx.hypot(dy)) * size }
    };
    on.shape(Ink::Dark, |place| bell(place) >= -1.6);
    on.shape(Ink::Light, |place| bell(place) >= 0.0);
    if size > 6.0 {
        on.disc((x - wide * 0.32, y - high * 0.42), size * 0.17, Ink::Dark);
        on.disc((x + wide * 0.34, y - high * 0.36), size * 0.13, Ink::Dark);
    }
}

/// A hook on a line from above. The place is the end of its stem.
pub fn hook(on: &mut Picture, (x, y): Point) {
    on.line((x, -2.0), (x, y - 12.0), 1.0, Ink::Dark);
    let x = x + 0.5;
    on.shape(Ink::Dark, |place| {
        let is_round = (distance(place, (x - 4.0, y)) - 4.0).abs() <= 0.9 && place.1 >= y;
        let is_line = |from, to, half| distance_to_line(place, from, to) <= half;
        is_round
            || (distance(place, (x, y - 10.5)) - 1.8).abs() <= 0.6
            || is_line((x, y - 8.5), (x, y), 0.9)
            || is_line((x - 8.0, y), (x - 8.0, y - 3.5), 0.9)
            || is_line((x - 8.0, y - 3.5), (x - 5.8, y - 1.0), 0.6)
    });
}

/// It hangs on the hook and does not like it there.
pub fn worm(on: &mut Picture, (x, y): Point, time: f32) {
    let place = |at: i32| {
        let along = at as f32;
        (x - 8.0 - along * 0.9, y - 1.0 - (along * 0.75 + time * 8.0).sin() * 2.2 - along * 0.15)
    };
    (0..12).for_each(|at| on.disc(place(at), 2.1, Ink::Dark));
    (1..12).for_each(|at| on.disc(place(at), 1.0, Ink::Light));
    let head = place(12);
    on.disc(head, 2.4, Ink::Dark);
    on.dot(head.0 as i32 - 1, head.1 as i32 - 1, Ink::Light);
}

/// The end of a cable, which goes in to the right. `turn` is how far it is turned over, from 0 to 1: the side with the mark
/// on it, its edge, and the side without.
pub fn plug(on: &mut Picture, (x, y): Point, turn: f32, cable: &[Point]) {
    let (x, y) = (x.round(), y.round());
    let half = 6.5 * (turn * PI).cos().abs().max(0.45);
    on.lines(cable, 2.4, Ink::Dark);
    solid(on, |place| (place.0 - x + 1.0).min(x + 10.0 - place.0).min(half * 0.72 - (place.1 - y).abs()));
    solid(on, |place| (place.0 - x + 14.0).min(x - place.0).min(half - (place.1 - y).abs()));
    if turn < 0.3 {
        // Three branches, as on every one of them.
        on.line((x - 11.0, y), (x - 3.0, y), 1.0, Ink::Dark);
        on.lines(&[(x - 9.0, y), (x - 7.0, y - 3.0), (x - 5.0, y - 3.0)], 1.0, Ink::Dark);
        on.lines(&[(x - 8.0, y), (x - 6.0, y + 3.0), (x - 4.0, y + 3.0)], 1.0, Ink::Dark);
    }
    if half > 5.0 {
        on.fill(x as i32 + 4, y as i32 - 2, 2, 1, Ink::Dark);
        on.fill(x as i32 + 4, y as i32 + 1, 2, 1, Ink::Dark);
    }
}

/// A back as large as an island. The place is the middle of its upper side, and it looks to the right.
pub fn whale(on: &mut Picture, (x, top): Point, eyes: Eyes) {
    let is_whale = |place: Point| {
        let dx = (place.0 - x) / if place.0 < x { 74.0 } else { 56.0 };
        dx.abs() < 1.0 && place.1 > top + 40.0 * (1.0 - (1.0 - dx * dx).powf(0.3))
    };
    on.shape_in_front(Ink::Dark, false, is_whale);
    let (ex, ey) = ((x + 35.0) as i32, (top + 11.0) as i32);
    match eyes {
        Eyes::Open => {
            on.fill(ex - 1, ey - 1, 3, 4, Ink::Light);
            on.fill(ex - 2, ey, 5, 2, Ink::Light);
            on.fill(ex, ey, 2, 2, Ink::Dark);
        }
        Eyes::Shut => on.fill(ex - 1, ey + 1, 4, 1, Ink::Light),
        Eyes::Glad => {
            on.fill(ex, ey, 2, 1, Ink::Light);
            on.dot(ex - 1, ey + 1, Ink::Light);
            on.dot(ex + 2, ey + 1, Ink::Light);
        }
    }
}

/// The tail of the same one. The place is where both of its halves meet, and `lean` is in degrees.
pub fn fluke(on: &mut Picture, (x, y): Point, lean: f32) {
    let shape = [
        (0.0, 1.0),
        (6.0, 7.0),
        (15.0, 11.0),
        (25.0, 11.0),
        (20.0, 4.0),
        (12.0, -2.0),
        (5.0, -7.0),
        (4.0, -16.0),
        (8.0, -60.0),
    ];
    let (sin, cos) = lean.to_radians().sin_cos();
    let at = |(across, up): Point| (x + across * cos + up * sin, y - up * cos + across * sin);
    let left = shape.iter().rev().map(|(across, up)| (-across, *up));
    let points: Vec<Point> = shape.iter().copied().chain(left).map(at).collect();
    on.shape_in_front(Ink::Dark, false, |place| is_inside(&points, place));
}

/// With its middle here, and as long to each side as its size.
pub fn cloud(on: &mut Picture, (x, y): Point, size: f32) {
    let puffs = [(-0.68, 0.14, 0.26), (-0.28, -0.10, 0.36), (0.18, -0.16, 0.40), (0.62, 0.10, 0.30)];
    let (x, y, floor) = (x.round(), y.round(), (size * 0.40).max(2.0));
    solid(on, |place| {
        let (dx, dy) = (place.0 - x, place.1 - y);
        let puff = |(px, py, radius): (f32, f32, f32)| radius * size - (dx - px * size).hypot(dy - py * size);
        let round = puffs.into_iter().map(puff).fold(f32::MIN, f32::max);
        let base = 0.2 * size.max(12.0) - (dx.abs() - 0.72 * size).max(0.0).hypot(dy - 0.2 * size);
        round.max(base).min(floor - dy)
    });
}

/// Water that goes straight up and falls to both sides. `high` is in dots.
pub fn spout(on: &mut Picture, (x, y): Point, high: f32, time: f32) {
    if high < 2.0 {
        return;
    }
    for (side, stream) in [-1.0, 1.0].into_iter().flat_map(|side| (0..3).map(move |stream| (side, stream))) {
        let wide = 3.0 + 4.0 * stream as f32;
        let place = |at: i32| {
            let part = at as f32 / 8.0;
            let up = (part * FRAC_PI_2 * 1.55).sin();
            (x + side * wide * part * part, y - high * up * (1.0 - 0.1 * stream as f32))
        };
        // It has gaps, which go up.
        for at in (0..8).filter(|at| (at - (time * 10.0) as i32 + stream).rem_euclid(4) != 0) {
            on.line(place(at), place(at + 1), 1.0, Ink::Dark);
        }
    }
}
