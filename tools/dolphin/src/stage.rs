// SPDX-License-Identifier: GPL-3.0-only

//! Where the stories play. Each begins and ends with the same picture: the dolphin as it rests when the firmware draws it,
//! at the same place in the same water. So one goes over into the next, and none of them begins with a jump. From there a
//! story goes down to the bottom of the sea, or into the night, and comes back.

use std::f32::consts::FRAC_PI_4;

use oxiflipper_design::{
    Canvas, Frame, Ink as Dot, Moment, Turn,
    dolphin::{
        sine,
        water::{Large, Mark, Sea, Splash, Tide, Wading},
    },
};

use crate::{
    dolphin::{Dolphin, Eye},
    motion::{eased, poses},
    picture::{Ink, Picture, Point, distance},
    theme::{HEIGHT, WIDTH},
};

/// As `Ours::Rests` in crates/animations is drawn on its side: the first picture of each story, once it is in the
/// [`Water`]. That covers its belly and its tail.
pub const HOME: Dolphin = Dolphin { heading: 7.0, bend: 20.0, nod: 6.0, ..Dolphin::new(73.0, 45.0, 48.0) };
/// The row of the surface, there too.
pub const SEA: i32 = 46;
/// The row of the ground when one sees it.
pub const BED: i32 = 57;

/// Over the sea by day, and by night everything the other way round.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Light {
    Day,
    Night,
}

impl Light {
    /// What lines are drawn with.
    pub const fn ink(self) -> Ink {
        match self {
            Self::Day => Ink::Dark,
            Self::Night => Ink::Light,
        }
    }

    pub const fn sky(self) -> Ink {
        match self {
            Self::Day => Ink::Light,
            Self::Night => Ink::Dark,
        }
    }
}

/// The sea of the firmware, for as long as a story takes: all of it is at the end as it was at the beginning. Whoever is in
/// it is drawn with [`show`](Self::show), and the water last, around all of them.
#[derive(Clone, Copy)]
pub struct Water {
    pub row: i32,
    /// In seconds: how much of the story is over, and all of it.
    time: f32,
    seconds: f32,
    tide: Tide,
    large: Large,
    wading: [Option<Wading>; 4],
    splashes: [Splash; 8],
}

/// How long one roll of a dolphin that swims takes, as in the firmware, in milliseconds.
const ROLLS: u32 = 3_400;
/// What the clock of the water says as a story begins, in milliseconds. So there is a time before that.
const NOON: f32 = 100_000.0;

impl Water {
    pub fn new(time: f32, seconds: f32) -> Self {
        let mut water = Self {
            row: SEA,
            time,
            seconds,
            tide: Tide::default(),
            large: Large::NONE,
            wading: [None; 4],
            splashes: [Splash::NONE; 8],
        };
        let small = Tide::WAVES * WAVE;
        water.tide = Tide {
            swell: water.turns(Tide::SWELL).fract(),
            across: water.turns(Tide::ACROSS).fract(),
            wakes: water.turns(Tide::WAKES).fract(),
            waves: (water.turns(small) * WAVE as f32) as i32,
            marks: Mark::ALL.map(|mark| {
                let each = Tide::WAVES * (mark.slower * mark.apart) as u32;
                (water.turns(each) * mark.apart as f32) as i32
            }),
        };
        water
    }

    pub const fn on_row(self, row: i32) -> Self {
        Self { row, ..self }
    }

    /// How often something that takes so many milliseconds went by. In all of the story that is a whole number.
    pub fn turns(&self, each: u32) -> f32 {
        (self.seconds * 1000.0 / each as f32).round() * self.time / self.seconds
    }

    /// The water runs along under whoever is at the same place, so many times the length of the small waves.
    pub const fn runs(self, times: f32) -> Self {
        let waves = self.tide.waves + (times * WAVE as f32) as i32;
        Self { tide: Tide { waves, ..self.tide }, ..self }
    }

    pub const fn with_swell(self, middle: f32, high: f32, wide: f32) -> Self {
        Self { large: Large { middle, high, wide }, ..self }
    }

    fn sea(&self) -> Sea<'_> {
        let clock = (NOON + self.time * 1000.0) as u32;
        Sea { tide: self.tide, large: self.large, wading: &self.wading, ..Sea::new(self.row, clock, &self.splashes) }
    }

    /// How much higher a large wave makes it here.
    pub fn lift(&self, x: f32) -> f32 {
        self.large.lifts(x)
    }

    /// The row of the surface here.
    pub fn surface(&self, x: i32) -> i32 {
        self.sea().surface(x)
    }

    /// The row on which something floats here. It goes up and down with the waves, and does not follow each of them.
    pub fn float(&self, x: f32) -> f32 {
        self.row as f32 + 1.0 + self.sea().sinks(x)
    }

    /// The same for something that goes so far to each side of its middle, and the water goes around it.
    pub fn holds(&mut self, x: f32, half: f32) -> f32 {
        self.parts(Some(Wading::floats(x, half)));
        self.float(x)
    }

    /// It goes around this body.
    pub fn parts(&mut self, body: Option<Wading>) {
        if let Some(place) = self.wading.iter_mut().find(|place| place.is_none()) {
            *place = body;
        }
    }

    /// How the water has one that swims in it. It goes up and down with the waves and leans with them, and rolls as it goes:
    /// its head comes up, its back follows, and it sinks a little. Whoever is in the air or deep down does nothing of that.
    pub fn carries(&self, dolphin: Dolphin) -> Dolphin {
        let (x, y) = dolphin.at;
        let sea = self.sea();
        let up = HOME.at.1 - SEA as f32 + self.row as f32 - self.large.lifts(x) - y;
        let floats = (1.0 - up.abs() / 14.0).max(0.0);
        let rolls = |late: f32| sine(self.turns(ROLLS) - late);
        let calm = Sea { large: Large::NONE, ..sea };
        let way = if dolphin.faces_left { -1.0 } else { 1.0 };
        let leans = way * calm.slope(x) + 3.5 * rolls(0.0) + 1.4 * up.clamp(0.0, 8.0);
        Dolphin {
            at: (x, y + (calm.sinks(x) - 1.5 * rolls(0.25)) * floats),
            heading: dolphin.heading + leans * floats,
            nod: dolphin.nod + 2.5 * rolls(-0.08) * floats,
            tail: dolphin.tail - 2.0 * rolls(0.1) * floats,
            ..dolphin
        }
        .settles()
    }

    /// Draws one that swims, as the water has it, and lets the water go around it. Gives how it is.
    pub fn show(&mut self, on: &mut Picture, dolphin: Dolphin) -> Dolphin {
        let dolphin = self.carries(dolphin);
        self.parts(dolphin.wades(self.float(dolphin.at.0)));
        show(on, dolphin);
        dolphin
    }

    /// Something goes through the surface here, or did so many seconds ago: drops fly up, and rings go out from there.
    pub fn splash(&mut self, on: &mut Picture, x: f32, age: f32, force: f32, ink: Ink) {
        splash(on, x, self.row, age, force, ink);
        if age < 0.0 {
            return;
        }
        let at = (NOON + (self.time - age) * 1000.0) as u32;
        let strength = (2.4 * force).round().clamp(1.0, 3.0) as u8;
        let splash = Splash { at, x: x.round() as i16, over: 0, strength };
        if splash.is_on(self.sea().clock)
            && let Some(place) = self.splashes.iter_mut().find(|splash| splash.strength == 0)
        {
            *place = splash;
        }
    }

    /// What is under the surface is not seen from here.
    pub fn draw(&self, on: &mut Picture, light: Light) {
        let turn = if on.width > on.height { Turn::Landscape } else { Turn::Portrait };
        let mut frame = Frame::new();
        let mut canvas = Canvas::new(&mut frame, turn, Moment::default());
        // By night the sea is drawn with light, so all of it goes round twice.
        let is_line = |is_dark: bool| is_dark == (light.ink() == Ink::Dark);
        for (x, y) in on.places().filter(|(x, y)| is_line(on.is_dark(*x, *y))) {
            canvas.dot(x, y, Dot::Dark);
        }
        self.sea().draw(&mut canvas);
        for (x, y) in on.places() {
            on.dot(x, y, if canvas.is_dark(x, y) { light.ink() } else { light.sky() });
        }
    }

    /// Only the surface, over what is there, for a picture in which one sees what is under it as well. It ends at who is in
    /// it, and is light on what is dark.
    pub fn cut(&self, on: &mut Picture) {
        let mut frame = Frame::new();
        let mut canvas = Canvas::new(&mut frame, Turn::Portrait, Moment::default());
        self.sea().draw_cut(&mut canvas);
        for (x, y) in on.places().filter(|(x, y)| canvas.is_dark(*x, *y)) {
            on.dot(x, y, if on.is_dark(x, y) { Ink::Light } else { Ink::Dark });
        }
    }

    /// Only its lines, over what is there.
    fn line(&self, on: &mut Picture) {
        let mut sea = Picture::new(on.width, on.height);
        self.draw(&mut sea, Light::Day);
        for (x, y) in on.places().filter(|(x, y)| sea.is_dark(*x, *y)) {
            on.dot(x, y, Ink::Dark);
        }
    }

    /// The drops of [`dives`] and [`comes_up`].
    pub fn dive_splash(&mut self, on: &mut Picture, time: f32, light: Light) {
        self.splash(on, 103.0, time - 0.9, 0.8, light.ink());
        self.splash(on, 93.0, time - 1.3, 0.6, light.ink());
    }

    pub fn rise_splash(&mut self, on: &mut Picture, time: f32, light: Light) {
        self.splash(on, 82.0, time - 0.3, 0.8, light.ink());
        self.splash(on, 66.0, time - 0.75, 0.5, light.ink());
    }
}

/// How many dots a small wave is long.
const WAVE: u32 = 12;

/// As it is, wherever that is: in the deep, or in the air.
pub fn show(on: &mut Picture, dolphin: Dolphin) {
    if (-60.0..130.0).contains(&dolphin.at.1) {
        dolphin.settles().draw(on);
    }
}

/// What runs off somebody who leaps: drops that stay behind, under its belly and its tail. `flight` is where it is at each
/// part of its way, which takes so many seconds.
pub fn drips(on: &mut Picture, flight: impl Fn(f32) -> Dolphin, part: f32, seconds: f32, ink: Ink) {
    for drop in 0..9 {
        let left = 0.2 + 0.075 * drop as f32;
        let age = (part - left) * seconds;
        if !(0.0..0.32).contains(&age) || part >= 1.0 {
            continue;
        }
        let from = flight(left);
        let (behind, under) = [(0.54, 0.08), (0.19, 0.19), (-0.12, 0.15)][drop % 3];
        let way = if from.faces_left { -1.0 } else { 1.0 };
        let (x, y) = (from.at.0 - way * behind * from.size, from.at.1 + under * from.size);
        if y < SEA as f32 {
            on.fill(x.round() as i32, (y + 95.0 * age * age).round() as i32, 1, if age > 0.12 { 2 } else { 1 }, ink);
        }
    }
}

/// A part of a leap, from 0 to 1. It goes in and comes out by its beak first, and `height` is how far over the sea.
pub fn leaps(size: f32, from: f32, to: f32, height: f32, part: f32) -> Dolphin {
    let deep = size * 0.42;
    let rise = height + deep;
    let slope = 4.0 * rise * (1.0 - 2.0 * part);
    let at = (from + (to - from) * part, SEA as f32 + deep - rise * 4.0 * part * (1.0 - part));
    let heading = slope.atan2(to - from).to_degrees();
    Dolphin { at, heading, bend: 48.0, fin: 26.0, ..Dolphin::new(0.0, 0.0, size) }
}

/// A large wave takes it along: it goes up with it, and lies as steep as the water does.
pub fn rises(dolphin: Dolphin, water: &Water) -> Dolphin {
    let (x, y) = dolphin.at;
    let slope = (water.lift(x + 6.0) - water.lift(x - 6.0)) / 12.0;
    // On the crest of it both ends would hang in the air, so it lies deeper there.
    let sinks = 0.8 * (water.lift(x) - (water.lift(x - 16.0) + water.lift(x + 16.0)) / 2.0).max(0.0);
    Dolphin { at: (x, y - water.lift(x) + sinks), heading: dolphin.heading + slope.atan().to_degrees(), ..dolphin }
}

/// How long it takes to get under water, and from there until the ground is in its place.
const DIVES: f32 = 1.6;
const PANS: f32 = 0.9;
/// How long it takes to come up at home.
const COMES_UP: f32 = 1.3;
/// Before a story leaves home, and after it came back.
const BEGINS: f32 = 0.6;
/// How much higher the picture is than that of the ground.
const WAY: f32 = 84.0;

/// Head first, and its tail last.
pub fn dives(time: f32) -> Dolphin {
    const DOWN: Dolphin = Dolphin { nod: 0.0, fin: 20.0, ..HOME };
    let keys = [
        (0.0, HOME),
        (0.3, Dolphin { at: (71.0, 46.0), heading: 11.0, tail: -14.0, ..HOME }),
        (0.6, Dolphin { at: (77.0, 40.0), heading: 6.0, bend: 36.0, tail: 10.0, fin: 24.0, ..HOME }),
        (0.95, Dolphin { at: (88.0, 43.0), heading: -34.0, bend: 56.0, tail: 16.0, ..DOWN }),
        (1.2, Dolphin { at: (96.0, 55.0), heading: -58.0, bend: 44.0, tail: 10.0, ..DOWN }),
        (1.45, Dolphin { at: (101.0, 79.0), heading: -72.0, bend: 14.0, ..DOWN }),
        (DIVES, Dolphin { at: (102.0, 99.0), heading: -74.0, bend: 14.0, ..DOWN }),
    ];
    poses(&keys, time)
}

/// Its beak first, a little too high, and then home.
pub fn comes_up(time: f32) -> Dolphin {
    let keys = [
        (0.0, Dolphin { at: (58.0, 86.0), heading: 44.0, nod: 0.0, ..HOME }),
        (0.4, Dolphin { at: (67.0, 51.0), heading: 34.0, bend: 24.0, nod: 0.0, ..HOME }),
        (0.65, Dolphin { at: (72.0, 40.0), heading: 16.0, bend: 24.0, ..HOME }),
        (0.95, Dolphin { at: (73.0, 47.0), heading: 3.0, tail: 6.0, ..HOME }),
        (COMES_UP, HOME),
    ];
    poses(&keys, time)
}

/// A story at the bottom of the sea. `scene` draws all that is there, by the time since one left the surface. The dolphin
/// comes in with [`arrives`], and leaves at [`deep_ends`].
pub fn deep(on: &mut Picture, time: f32, seconds: f32, scene: impl FnOnce(&mut Picture, f32)) {
    under(on, time, seconds, dives, true, scene);
}

/// The same for one that has a way of its own to get there. `goes` begins at home, and is under water after 1.6 seconds.
/// One that is quick has drops fly.
pub fn under(
    on: &mut Picture,
    time: f32,
    seconds: f32,
    goes: impl FnOnce(f32) -> Dolphin,
    is_quick: bool,
    scene: impl FnOnce(&mut Picture, f32),
) {
    let mut water = Water::new(time, seconds);
    let (down, up) = (BEGINS + DIVES, seconds - BEGINS - COMES_UP);
    if time < down {
        if is_quick {
            water.dive_splash(on, time - BEGINS, Light::Day);
        }
        water.show(on, goes(time - BEGINS));
        return water.draw(on, Light::Day);
    }
    if time >= up {
        let time = time - up;
        water.rise_splash(on, time, Light::Day);
        water.show(on, comes_up(time));
        return water.draw(on, Light::Day);
    }
    let gone = eased(down, down + PANS, time).min(1.0 - eased(up - PANS, up, time));
    let far = (WAY * (1.0 - gone)).round() as i32;
    let mut there = Picture::new(on.width, on.height);
    scene(&mut there, time - down);
    on.put(&there, far);
    if far > 0 {
        // Something has to pass by, or nobody sees that one goes down.
        let long = (gone * (1.0 - gone) * 26.0) as i32;
        for (x, y) in [(17, 34), (47, 12), (62, 46), (81, 24), (113, 40), (33, 60), (99, 66)] {
            on.fill(x, y - WAY as i32 + 40 + far, 1, long, Ink::Dark);
        }
        Water { row: SEA + far - WAY as i32, ..water }.line(on);
    }
}

/// When the dolphin has to leave the bottom in a story of so many seconds, as its scene counts them.
pub const fn deep_ends(seconds: f32) -> f32 {
    seconds - 2.0 * BEGINS - DIVES - COMES_UP - PANS - 0.8
}

const AWAY: Point = (0.0, -99.0);

/// From over the picture to its place, where it is after 2.2 seconds.
pub fn arrives(spot: Dolphin) -> [(f32, Dolphin); 5] {
    let from =
        |x: f32, y: f32, heading: f32| Dolphin { at: (spot.at.0 - x, spot.at.1 - y), heading, eye: Eye::Open, ..spot };
    let away = Dolphin { at: AWAY, ..from(0.0, 0.0, -56.0) };
    [(0.0, away), (0.7, away), (0.71, from(34.0, 66.0, -56.0)), (1.6, from(6.0, 0.0, -14.0)), (2.2, spot)]
}

/// From its place to over the picture. `end` is when it leaves.
pub fn leaves(spot: Dolphin, end: f32) -> [(f32, Dolphin); 4] {
    let to = |x: f32, y: f32, heading: f32| Dolphin { at: (spot.at.0 + x, spot.at.1 - y), heading, tail: 0.0, ..spot };
    let away = Dolphin { at: AWAY, ..to(0.0, 0.0, 62.0) };
    [(end, spot), (end + 0.3, to(-2.0, -1.0, 16.0)), (end + 0.8, to(26.0, 72.0, 62.0)), (end + 0.81, away)]
}

/// Small bubbles that it leaves behind on its way down and up.
pub fn trail(on: &mut Picture, time: f32, end: f32) {
    for one in 0..5 {
        for (from, x, y) in [(1.0, 12.0, 12.0), (end + 0.35, 58.0, 24.0)] {
            let age = time - from - one as f32 * 0.12;
            if (0.0..1.1).contains(&age) {
                let aside = (age * 7.0 + one as f32 * 2.0).sin() * 2.0;
                let place = (x + 7.0 * one as f32 + aside, y + 5.0 * (one % 3) as f32 - 26.0 * age);
                bubble(on, place, [1.6, 0.0, 2.2, 0.0, 1.6][one]);
            }
        }
    }
}

/// The bottom of the sea, with sand and plants that lean to and fro.
pub fn ground(on: &mut Picture, time: f32, plants: &[(i32, i32)]) {
    for x in 0..on.width {
        on.dot(x, BED + i32::from((x * 7 / 16) % 9 < 3), Ink::Dark);
        if (x * 5) % 13 == 1 {
            on.dot(x, BED + 3 + x % 3, Ink::Dark);
        }
    }
    for (one, (x, tall)) in (0..).zip(plants) {
        // In few steps, so that a rest has few pictures.
        let lean = ((time * 1.3 + one as f32).sin() * 2.5).round() / 2.5;
        for (blade, tall) in [(-4, tall - 3), (0, tall + 3), (4, tall - 5)] {
            for up in 0..tall {
                let sway = ((up as f32 * 0.5).sin() * 1.3 + lean * (up * up) as f32 / 90.0).round() as i32;
                on.dot(x + blade + sway, BED - up, Ink::Dark);
                if up < tall * 2 / 3 {
                    on.dot(x + blade + sway + 1, BED - up, Ink::Dark);
                }
            }
        }
    }
}

/// The night comes over the sky from one corner, and the day comes back from the horizon. `scene` draws both of them.
/// The four moments are when each begins and ends.
pub fn night(on: &mut Picture, time: f32, turns: [f32; 4], scene: impl Fn(&mut Picture, Light)) {
    let (dusk, dawn) = (eased(turns[0], turns[1], time), eased(turns[2], turns[3], time));
    let is_night = |place: Point| {
        let is_dark = distance(place, (178.0, -76.0)) < 90.0 + 138.0 * dusk;
        is_dark && distance(place, (104.0, SEA as f32 + 4.0)) > 118.0 * dawn
    };
    if dusk <= 0.0 || dawn >= 1.0 {
        return scene(on, Light::Day);
    }
    scene(on, Light::Night);
    if dusk < 1.0 || dawn > 0.0 {
        let mut day = Picture::new(WIDTH, HEIGHT);
        scene(&mut day, Light::Day);
        for (x, y) in day.places().filter(|(x, y)| !is_night((*x as f32 + 0.5, *y as f32 + 0.5))) {
            on.dot(x, y, if day.is_dark(x, y) { Ink::Dark } else { Ink::Light });
        }
    }
}

/// A sky with stars, of which a few come and go. By day there is nothing in it.
pub fn sky(on: &mut Picture, light: Light, time: f32) {
    const STARS: [(i32, i32); 11] =
        [(5, 6), (33, 24), (30, 3), (14, 34), (47, 6), (62, 17), (76, 4), (104, 20), (121, 27), (90, 30), (112, 40)];
    if light == Light::Day {
        return;
    }
    on.fill(0, 0, on.width, on.height, Ink::Dark);
    for (one, (x, y)) in (0..).zip(STARS) {
        on.dot(x, y, Ink::Light);
        if one % 3 == 0 && (time * 0.8 + one as f32 * 0.37).fract() < 0.18 {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                on.dot(x + dx, y + dy, Ink::Light);
            }
        }
    }
}

/// Drops that fly up from where something goes through the surface, and fall back. `age` is in seconds.
pub fn splash(on: &mut Picture, x: f32, sea: i32, age: f32, force: f32, ink: Ink) {
    // How fast each goes to the side and up.
    const DROPS: [(f32, f32); 12] = [
        (-26.0, 50.0),
        (-19.0, 72.0),
        (-13.0, 54.0),
        (-8.0, 84.0),
        (-3.0, 62.0),
        (4.0, 78.0),
        (9.0, 56.0),
        (14.0, 70.0),
        (20.0, 60.0),
        (27.0, 46.0),
        (-33.0, 34.0),
        (34.0, 30.0),
    ];
    if age < 0.0 {
        return;
    }
    let age = age + 0.05;
    for (aside, up) in DROPS {
        let y = sea as f32 - up * force * age + 110.0 * age * age;
        if y < sea as f32 {
            let is_large = up > 58.0 && age < 0.45;
            let place = (x + aside * force * age).floor() as i32;
            on.fill(place, y as i32, 1 + i32::from(is_large), 1 + i32::from(up > 66.0), ink);
        }
    }
}

/// A bubble, with a spark on it when it is large enough. It hides what is behind.
pub fn bubble(on: &mut Picture, (x, y): Point, radius: f32) {
    if radius < 1.0 {
        return on.dot(x as i32, y as i32, Ink::Dark);
    }
    on.disc((x, y), radius, Ink::Light);
    on.ring((x, y), radius, Ink::Dark);
    if radius >= 3.0 {
        on.dot((x - radius * 0.45) as i32, (y - radius * 0.45) as i32, Ink::Dark);
    }
}

/// What is left of something round in the moment that it is gone.
pub fn pop(on: &mut Picture, (x, y): Point, radius: f32, age: f32, ink: Ink) {
    if !(0.0..0.35).contains(&age) {
        return;
    }
    for turn in 0..8 {
        let (sin, cos) = (turn as f32 * FRAC_PI_4 + 0.2).sin_cos();
        let far = |far: f32| (x + cos * (radius + far), y + sin * (radius + far));
        on.line(far(9.0 * age), far(9.0 * age + 2.2 - 5.0 * age), 1.0, ink);
    }
}

/// Lines of a signal that go out from a place, towards one side. `ages` says how old each of them is, up to 1.
pub fn waves(on: &mut Picture, from: Point, way: f32, reach: f32, ages: &[f32], ink: Ink) {
    let (sin, cos) = way.to_radians().sin_cos();
    for age in ages.iter().filter(|age| (0.0..1.0).contains(*age)) {
        let radius = 5.0 + reach * age;
        on.shape(ink, |place| {
            let (dx, dy) = (place.0 - from.0, from.1 - place.1);
            let (ahead, aside) = (dx * cos + dy * sin, dy * cos - dx * sin);
            // They get longer on their way, but not as fast as they go.
            let is_there = ahead > 0.0 && aside.abs() < (3.0 + radius * 0.35).min(ahead * 1.2);
            is_there && (distance(place, from) - radius).abs() <= 0.6
        });
    }
}

/// Letters of one that sleeps, on their way up.
pub fn snores(on: &mut Picture, (x, y): Point, age: f32, ink: Ink) {
    const SMALL: [&str; 4] = ["###", "..#", ".#.", "###"];
    const LARGE: [&str; 5] = ["#####", "...#.", "..#..", ".#...", "#####"];
    if !(0.0..2.4).contains(&age) {
        return;
    }
    let letter: &[&str] = if age < 0.9 { &SMALL } else { &LARGE };
    let place = (x + 7.0 * age + (age * 3.0).sin() * 1.5, y - 10.0 * age);
    for (row, line) in (place.1.round() as i32..).zip(letter) {
        for (column, _) in (place.0.round() as i32..).zip(line.bytes()).filter(|(_, letter)| *letter == b'#') {
            on.dot(column, row, ink);
        }
    }
}
