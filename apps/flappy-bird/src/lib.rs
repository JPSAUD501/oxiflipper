// SPDX-License-Identifier: GPL-3.0-only

//! Flappy Bird. A bird falls, OK or Up lets it flap, and it goes through the gaps in the pipes. There are three birds,
//! each with its own size and its own gaps.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod art;
mod game;

use oxiflipper_arcade::{Arcade, Best, Game, Went, number};
use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, Key, LINE, NUMERAL_HEIGHT, Turn, Weight, numerals_width};
use oxiflipper_kit::{About, Both, Card, Group, Language, License, Origin, Random, Scene, Step};

use art::look;
use game::{Bird, Flight, PIPE, TALL, WIDE};

pub type App = Arcade<Flight>;

impl Game for Flight {
    const ABOUT: About = About {
        id: "flappy_bird",
        name: Both { english: "Flappy Bird", portuguese: "Flappy Bird" },
        purpose: Both { english: "Fly a bird between the pipes", portuguese: "Voe com um pássaro entre os canos" },
        group: Group::Games,
        folder: "flappy_bird",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/flappy_bird",
            authors: "DroomOne, xMasterX, jaylikesbunda, the1anonlypr3",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "with a best", card: BEST, steps: &[] },
        Scene { name: "the second bird", card: BEST, steps: &[OTHER] },
        Scene { name: "the third bird", card: BEST, steps: &[OTHER, OTHER] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "with the second bird", card: BEST, steps: YAPPY },
        Scene { name: "with the third bird", card: BEST, steps: GHOST },
        Scene { name: "paused", card: BEST, steps: &[BEGIN, RISE, Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: LOST },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: LOST },
    ];
    /// Momentum's app has it here too, so a best goes back and forth.
    const BEST: Best = Best::Number("flappy_high.save");
    const PACE: u32 = 40;
    const HOW: Both<&'static str> =
        Both { english: "OK flaps. Avoid the pipes", portuguese: "OK bate as asas. Desvie dos canos" };
    const COUNTS: Both<&'static str> = Both { english: "Points", portuguese: "Pontos" };
    const OTHER: Option<Both<&'static str>> = Some(Both { english: "Other bird", portuguese: "Outra ave" });

    fn new() -> Self {
        Self::new(Bird::Flappy)
    }

    fn again(&self) -> Self {
        Self::new(self.bird)
    }

    fn choose(&mut self) {
        self.bird = self.bird.next();
    }

    fn name(&self, _language: Language) -> &'static str {
        match self.bird {
            Bird::Flappy => "Flappy Bird",
            Bird::Yappy => "Yappy Bird",
            Bird::Ghost => "Yappy Ghost",
        }
    }

    fn picture(&self) -> &'static Drawing<'static> {
        &look(self.bird).on
    }

    fn score(&self) -> u32 {
        self.points
    }

    fn turn(&mut self, turn: Turn) {
        self.fit(if turn == Turn::Portrait { TALL } else { WIDE });
    }

    fn press(&mut self, key: Key, _random: &mut Random) {
        if matches!(key, Key::Ok | Key::Up) {
            self.flap();
        }
    }

    fn step(&mut self, _way: i32, random: &mut Random) -> Went {
        self.step(|count| random.below(count))
    }

    fn draw(&self, _best: u32, _language: Language, canvas: &mut Canvas<'_>) {
        let (points, middle) = (number(self.points), canvas.width() / 2);
        let points = points.as_str();
        self.draw_pipes(canvas);
        if canvas.is_portrait() {
            write_points(points, canvas);
            self.draw_ground(canvas);
        } else {
            // On a clear place of its own, because the pipes go by under it.
            let width = Weight::Bold.width(points);
            canvas.fill(Area::new(middle - width / 2 - 2, 0, width + 4, LINE), Ink::Clear);
            canvas.write(points, middle, 1, Align::Center, Weight::Bold);
        }
        self.draw_bird(canvas);
    }
}

impl Flight {
    fn draw_pipes(&self, canvas: &mut Canvas<'_>) {
        for pipe in self.pipes.iter().flatten() {
            let under = pipe.gap + self.bird.gap();
            draw_pipe(Area::new(pipe.x, 0, PIPE, pipe.gap), true, canvas);
            draw_pipe(Area::new(pipe.x, under, PIPE, self.field.height - under), false, canvas);
        }
    }

    /// It goes by with the pipes, so the bird flies also where there are none.
    fn draw_ground(&self, canvas: &mut Canvas<'_>) {
        let top = self.field.height;
        canvas.fill(Area::new(0, top, canvas.width(), 1), Ink::Dark);
        let gone = (self.flown % 6) as i32;
        for y in top + 2..canvas.height() {
            for x in (0..canvas.width()).filter(|x| (x + gone + y) % 6 < 2) {
                canvas.dot(x, y, Ink::Dark);
            }
        }
    }

    fn draw_bird(&self, canvas: &mut Canvas<'_>) {
        let look = look(self.bird);
        let drawing = match self.speed {
            up if up < -0.5 => &look.up,
            down if down > 0.5 => &look.down,
            _ => &look.on,
        };
        canvas.draw(drawing, self.field.place + look.right, self.height + look.under);
    }
}

/// Large, with a clear line around each digit, because the pipes go by under them.
fn write_points(points: &str, canvas: &mut Canvas<'_>) {
    let width = numerals_width(points);
    let (x, y) = ((canvas.width() - width) / 2, 3);
    let around = Area::new(x, y, width, NUMERAL_HEIGHT).inset(-1, -1);
    // What is written dark between the two is clear after them.
    canvas.fill(around, Ink::Flip);
    for (right, down) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
        canvas.write_numerals(points, x + right, y + down);
    }
    canvas.fill(around, Ink::Flip);
    canvas.write_numerals(points, x, y);
}

/// With a light side, and with a rim of four dots at the gap. A short one is only its rim.
fn draw_pipe(mut area: Area, hangs: bool, canvas: &mut Canvas<'_>) {
    let rim = if hangs { area.take_bottom(4) } else { area.take_top(4) };
    canvas.fill(area.inset(1, 0), Ink::Dark);
    canvas.fill(Area { x: area.x + 2, width: 3, ..area }, Ink::Clear);
    canvas.fill(rim, Ink::Dark);
    canvas.fill(Area { width: 4, ..rim.inset(1, 1) }, Ink::Clear);
}

const BEST: Card = Card::In(&[("flappy_high.save", "\u{1f}\0\0\0")]);
const BEGIN: Step = Step::Hold(Key::Ok);
const OTHER: Step = Step::Press(Key::Right);
const FLAP: Step = Step::Press(Key::Up);
/// Holds the bird where it is, and `RISE`, which is over sooner, takes it up.
const RISE: Step = Step::Hold(Key::Up);
// In each of these the bird flies well both ways to hold the device.
const GAME: &[Step] = &[BEGIN, Step::Wait(100), RISE, RISE, FLAP, RISE, FLAP];
const YAPPY: &[Step] = &[OTHER, BEGIN, RISE, RISE, FLAP, RISE, FLAP];
const GHOST: &[Step] = &[OTHER, OTHER, BEGIN, RISE, RISE, RISE, FLAP, FLAP];
const LOST: &[Step] =
    &[BEGIN, FLAP, RISE, RISE, RISE, RISE, Step::Wait(100), FLAP, FLAP, RISE, RISE, Step::Wait(20_000)];
