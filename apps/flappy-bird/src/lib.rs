// SPDX-License-Identifier: GPL-3.0-only

//! Flappy Bird. A bird falls, OK or Up lets it flap, and it goes through the gaps in the pipes. There are three birds,
//! each with its own size and its own gaps.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod art;
mod game;
mod icon;

use oxiflipper_arcade::{Arcade, Best, Game, Went, number};
use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, Key, LINE, Weight, numerals_width};
use oxiflipper_kit::{About, Both, Card, Group, Language, License, Origin, Random, Scene, Step};

use art::look;
use game::{Bird, Flight, HEIGHT, PIPE, PLACE};

pub type App = Arcade<Flight>;

/// Over the picture in portrait, where there is room for more than the flight.
const BEST_WORD: Both<&'static str> = Both { english: "Best", portuguese: "Recorde" };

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
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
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
    const HAS_POINTS: bool = true;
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

    fn press(&mut self, key: Key, _random: &mut Random) {
        if matches!(key, Key::Ok | Key::Up) {
            self.flap();
        }
    }

    fn step(&mut self, _way: i32, random: &mut Random) -> Went {
        self.step(|count| random.below(count))
    }

    fn draw(&self, best: u32, language: Language, canvas: &mut Canvas<'_>) {
        let points = number(self.points);
        if !canvas.is_portrait() {
            self.draw_flight(canvas);
            // On a clear place of its own, because the pipes go by under it.
            let width = Weight::Bold.width(points.as_str());
            let middle = canvas.width() / 2;
            canvas.fill(Area::new(middle - width / 2 - 2, 0, width + 4, LINE), Ink::Clear);
            return canvas.write(points.as_str(), middle, 1, Align::Center, Weight::Bold);
        }
        // The same flight with less of what is ahead, which is still two seconds of it.
        let middle = canvas.width() / 2;
        canvas.write_numerals(points.as_str(), middle - numerals_width(points.as_str()) / 2, 9);
        let place = Area::new(0, 34, canvas.width(), HEIGHT);
        canvas.fill(Area::new(0, place.y - 1, place.width, 1), Ink::Dark);
        canvas.fill(Area::new(0, place.bottom(), place.width, 1), Ink::Dark);
        self.draw_flight(&mut canvas.part(place));
        let under = place.bottom() + 7;
        canvas.write(BEST_WORD.of(language), middle, under, Align::Center, Weight::Regular);
        let best = number(best.max(self.points));
        canvas.write(best.as_str(), middle, under + LINE, Align::Center, Weight::Bold);
    }
}

impl Flight {
    fn draw_flight(&self, canvas: &mut Canvas<'_>) {
        for pipe in self.pipes.iter().flatten() {
            let under = pipe.gap + self.bird.gap();
            draw_pipe(Area::new(pipe.x, 0, PIPE, pipe.gap), true, canvas);
            draw_pipe(Area::new(pipe.x, under, PIPE, HEIGHT - under), false, canvas);
        }
        let look = look(self.bird);
        let drawing = match self.speed {
            up if up < -0.5 => &look.up,
            down if down > 0.5 => &look.down,
            _ => &look.on,
        };
        canvas.draw(drawing, PLACE + look.right, self.height + look.under);
    }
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
const GAME: &[Step] = &[BEGIN, FLAP, RISE, RISE, RISE, RISE, Step::Wait(100), FLAP, FLAP, RISE, RISE, Step::Wait(200)];
const YAPPY: &[Step] =
    &[OTHER, BEGIN, RISE, RISE, RISE, RISE, FLAP, Step::Wait(200), RISE, RISE, FLAP, Step::Wait(400)];
const GHOST: &[Step] = &[
    OTHER,
    OTHER,
    BEGIN,
    Step::Wait(300),
    RISE,
    FLAP,
    Step::Wait(200),
    RISE,
    RISE,
    RISE,
    Step::Wait(100),
    RISE,
    RISE,
    RISE,
];
const LOST: &[Step] =
    &[BEGIN, FLAP, RISE, RISE, RISE, RISE, Step::Wait(100), FLAP, FLAP, RISE, RISE, Step::Wait(20_000)];
