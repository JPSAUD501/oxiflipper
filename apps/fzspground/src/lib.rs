// SPDX-License-Identifier: GPL-3.0-only AND MIT

//! Space Playground. Asteroids come from every side, planets bend their way, and those that hit something break.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;
mod options;
mod space;

use oxiflipper_design::{Canvas, HEIGHT, Ink, Key, Turn, WIDTH};
use oxiflipper_kit::{
    About, Both, Card, Files, Group, License, Origin, Random, Right, Rights, Scene, Step, Trouble, With,
};
use oxiflipper_scenery::{Scenery, Setting, Turned, Watch};

pub use options::{Choice, Options};
use space::{Space, TICKS, Vector};

pub type App = Watch<Playground>;

pub struct Playground {
    options: Options,
    space: Space,
}

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const RIGHT: Step = Step::Press(Key::Right);
const BACK: Step = Step::Press(Key::Back);
/// As long as a step may be late, so that each one is made.
const WAIT: Step = Step::Wait(200);
const LATER: [Step; 60] = [WAIT; 60];

/// Everything different, and then a while.
const OTHERS: [Step; 80] = {
    let mut steps = [WAIT; 80];
    let begins = [
        OK, DOWN, RIGHT, RIGHT, DOWN, DOWN, DOWN, RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, DOWN, RIGHT,
        RIGHT, BACK,
    ];
    let mut at = 0;
    while at < begins.len() {
        steps[at] = begins[at];
        at += 1;
    }
    steps
};

impl Scenery for Playground {
    const ABOUT: About = About {
        id: "fzspground",
        name: Both { english: "Space Playground", portuguese: "Space Playground" },
        purpose: Both { english: "Watch asteroids and gravity", portuguese: "Veja asteroides e gravidade" },
        group: Group::Media,
        folder: "fzspground",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/space_playground",
            authors: "Alan Silva",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    /// For the options, in the file that Momentum's app has at the top of the card.
    const RIGHTS: Rights = Rights::NONE.with(Right::AllFiles).with(Right::Write);
    const TITLE: Both<&'static str> = Both { english: "Space", portuguese: "Espaço" };
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[WAIT, WAIT, WAIT, WAIT, WAIT, WAIT, WAIT, WAIT] },
        Scene { name: "later", card: Card::In(&[]), steps: &LATER },
        Scene { name: "with more planets, a wider grid and longer trails", card: Card::In(&[]), steps: &OTHERS },
        Scene { name: "the options", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "the time to the next one", card: Card::In(&[]), steps: &[OK, DOWN, DOWN, RIGHT] },
        Scene { name: "the last options", card: Card::In(&[]), steps: &[OK, UP] },
        Scene { name: "options that the card did not take", card: Card::Out, steps: &[OK, RIGHT, BACK] },
    ];
    /// Two of the ticks of Momentum's app, which are a sixtieth of a second each.
    const PACE: u32 = 1_000 * TICKS / 60;
    type Choice = Choice;
    const CHOICES: &'static [Choice] = Choice::ALL;
    const OTHER: Option<Both<&'static str>> = Some(Both { english: "New planets", portuguese: "Outro mapa" });

    const CLOSED: Self = Self { options: Options::FIRST, space: Space::EMPTY };

    fn open(&mut self, with: &mut With<'_>) {
        self.options = Options::read(with.files);
        self.space.place_planets(&self.options, with.random);
    }

    fn name(choice: Choice) -> Both<&'static str> {
        choice.name()
    }

    fn setting(&self, choice: Choice) -> Setting {
        self.options.setting(choice)
    }

    fn change(&mut self, choice: Choice, turned: Turned, random: &mut Random) {
        let before = self.options.planets;
        self.options.change(choice, turned);
        if self.options.planets != before {
            self.space.place_planets(&self.options, random);
        }
    }

    fn reset(&mut self, random: &mut Random) {
        self.options = Options::FIRST;
        self.space.clear();
        self.space.place_planets(&self.options, random);
    }

    fn other(&mut self, random: &mut Random) {
        self.space.place_planets(&self.options, random);
    }

    fn save(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        self.options.save(files)
    }

    fn step(&mut self, _turn: Turn, random: &mut Random) {
        self.space.step(&self.options, random);
    }

    fn draw(&self, canvas: &mut Canvas<'_>) {
        let Space { planets, rocks, pieces, grid, .. } = &self.space;
        let mut picture = Picture { canvas };
        picture.grid(*grid as i32, self.options.spacing.get().into());
        for (x, y) in self.space.trails() {
            picture.dot(x, y, Ink::Flip);
        }
        for planet in planets.iter().flatten() {
            picture.disc(planet.place, 2 * planet.radius, Ink::Clear);
            picture.ring(planet.place, 2 * planet.radius);
            picture.disc(planet.place, planet.radius, Ink::Dark);
        }
        for (bodies, radius) in [(&pieces[..], 1), (&rocks[..], 2)] {
            for body in bodies.iter().flatten() {
                picture.disc(body.place, radius + 1, Ink::Clear);
                picture.disc(body.place, radius, Ink::Dark);
            }
        }
    }
}

/// The display with space on it. In portrait what is across in space goes down.
struct Picture<'c, 'f> {
    canvas: &'c mut Canvas<'f>,
}

/// Whether a dot so far from the middle is in a disc.
const fn is_in(x: i32, y: i32, radius: i32) -> bool {
    x * x + y * y <= radius * radius + (radius > 1) as i32
}

impl Picture<'_, '_> {
    fn dot(&mut self, x: i32, y: i32, ink: Ink) {
        let (x, y) = if self.canvas.is_portrait() { (y, x) } else { (x, y) };
        self.canvas.dot(x, y, ink);
    }

    /// Lines of dots, so that what flies over them can be seen. With hardly any room between two of them only the
    /// crossings are there.
    fn grid(&mut self, gone: i32, spacing: i32) {
        for (x, y) in (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y))) {
            let (across, down) = ((x + gone) % spacing == 0, (y + gone) % spacing == 0);
            let is_there = if spacing < 4 { across && down } else { (across || down) && (x + y) % 2 == 0 };
            if is_there {
                self.dot(x, y, Ink::Dark);
            }
        }
    }

    fn disc(&mut self, place: Vector, radius: i32, ink: Ink) {
        self.around(place, radius, ink, |x, y| is_in(x, y, radius));
    }

    fn ring(&mut self, place: Vector, radius: i32) {
        self.around(place, radius, Ink::Dark, |x, y| {
            is_in(x, y, radius) && !(is_in(x + 1, y, radius) && is_in(x, y + 1, radius))
        });
    }

    /// The dots for which this is so, by how far they are from the middle.
    fn around(&mut self, place: Vector, radius: i32, ink: Ink, is_there: impl Fn(i32, i32) -> bool) {
        let (left, top) = (place.x as i32, place.y as i32);
        for (x, y) in (-radius..=radius).flat_map(|y| (-radius..=radius).map(move |x| (x, y))) {
            if is_there(x.abs(), y.abs()) {
                self.dot(left + x, top + y, ink);
            }
        }
    }
}
