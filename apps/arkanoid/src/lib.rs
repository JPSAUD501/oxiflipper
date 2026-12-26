// SPDX-License-Identifier: GPL-3.0-only

//! Arkanoid. Left and Right move the paddle, OK throws the ball, and Up and Down change how fast it goes.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod game;
mod icon;

use oxiflipper_arcade::{Arcade, Best, Game, Went, number};
use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, Key, LINE, Turn, Weight, drawing};
use oxiflipper_files::Kind;
use oxiflipper_kit::{About, Both, Card, Group, Language, License, Note, Origin, Pitch, Random, Scene, Step};

use game::{Arkanoid, BALLS, Ball, FASTEST, PADDLE, TALL, WIDE};

pub type App = Arcade<Arkanoid>;

const PICTURE: Drawing = drawing!(
    "######.######.######.######"
    "######.######.######.######"
    "######.######.######.######"
    "..........................."
    "######.######.............."
    "######.######.............."
    "######.######.............."
    "..........................."
    ".................##........"
    ".................##........"
    "..........................."
    "..............#............"
    "..........................."
    "...........#..............."
    "..........................."
    "..........................."
    "....###########............"
    "....###########............"
);

struct Words {
    points: &'static str,
    level: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words { points: "Points", level: "Level" },
    portuguese: Words { points: "Pontos", level: "Nível" },
};

/// Milliseconds. Momentum's timer goes 22 times in a second.
const PACE: u32 = 45;
/// The speed that it begins with, as in Momentum.
const SPEED: u32 = 2;

fn side(random: &mut Random) -> i32 {
    if random.below(2) == 0 { 1 } else { -1 }
}

impl Game for Arkanoid {
    const ABOUT: About = About {
        id: "arkanoid",
        name: Both { english: "Arkanoid", portuguese: "Arkanoid" },
        purpose: Both { english: "Break a wall with a ball", portuguese: "Quebre um muro com uma bola" },
        group: Group::Games,
        folder: "arkanoid",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/arkanoid",
            authors: "xMasterX, gotnull",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "before the ball is thrown", card: BEST, steps: &[OK] },
        Scene { name: "in the middle of a game", card: BEST, steps: GAME },
        Scene { name: "paused", card: BEST, steps: &[OK, OK, Step::Wait(3_000), Step::Press(Key::Back)] },
        Scene { name: "over", card: BEST, steps: LOST },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: LOST },
    ];
    const BEST: Best = Best::Ours(&[Kind { name: "Oxiflipper Arkanoid Best", versions: 1..=1, kind: () }]);
    const HIT: Option<Note> = Some(Note::new(Pitch::key(72), 50));
    const HAS_POINTS: bool = true;
    const PACE: u32 = PACE;
    const HOW: Both<&'static str> =
        Both { english: "OK throws the ball. Up makes it faster", portuguese: "OK lança a bola. Cima a acelera" };
    const COUNTS: Both<&'static str> = Both { english: "Points", portuguese: "Pontos" };

    fn new() -> Self {
        Self::new(WIDE, SPEED)
    }

    fn again(&self) -> Self {
        Self::new(self.shape, self.speed)
    }

    fn picture(&self) -> &'static Drawing<'static> {
        &PICTURE
    }

    fn score(&self) -> u32 {
        self.score
    }

    fn turn(&mut self, turn: Turn) {
        self.fit(if turn == Turn::Portrait { TALL } else { WIDE });
    }

    fn press(&mut self, key: Key, random: &mut Random) {
        match key {
            Key::Ok => self.throw(side(random)),
            Key::Up => self.speed = (self.speed + 1).min(FASTEST),
            Key::Down => self.speed = (self.speed - 1).max(1),
            Key::Left | Key::Right | Key::Back => {}
        }
    }

    fn step(&mut self, way: i32, random: &mut Random) -> Went {
        self.step(way, || side(random))
    }

    fn draw(&self, _best: u32, language: Language, canvas: &mut Canvas<'_>) {
        let words = WORDS.of(language);
        let (score, level) = (number(self.score), number(self.level));
        if canvas.is_portrait() {
            canvas.write(score.as_str(), 2, 1, Align::Left, Weight::Bold);
            self.draw_balls(61, 3, canvas);
            canvas.write(words.level, 2, 1 + LINE, Align::Left, Weight::Regular);
            canvas.write(level.as_str(), 6 + Weight::Regular.width(words.level), 1 + LINE, Align::Left, Weight::Bold);
            self.draw_speed(62, 2 + LINE, canvas);
            self.draw_field(0, 22, canvas);
        } else {
            self.draw_field(0, 0, canvas);
            // In the middle of what the field leaves.
            let middle = 111;
            canvas.write(words.points, middle, 2, Align::Center, Weight::Regular);
            canvas.write(score.as_str(), middle, 2 + LINE, Align::Center, Weight::Bold);
            canvas.write(words.level, middle, 24, Align::Center, Weight::Regular);
            canvas.write(level.as_str(), middle, 24 + LINE, Align::Center, Weight::Bold);
            self.draw_balls(middle + 8, 47, canvas);
            self.draw_speed(middle + 9, 56, canvas);
        }
    }
}

impl Arkanoid {
    fn draw_field(&self, x: i32, y: i32, canvas: &mut Canvas<'_>) {
        let shape = self.shape;
        // The paddle is two dots thick, and one more is under it.
        canvas.outline(Area::new(x, y, shape.width + 3, shape.height + 4));
        // A brick is clear on its right, and the first one of a row on its left too.
        let (x, y) = (x + 2, y + 1);
        for (column, row) in self.bricks() {
            let (length, depth) = (shape.length - 1, if shape.depth > 4 { 4 } else { 3 });
            canvas.fill(Area::new(x + column * shape.length, y + 2 + row * shape.depth, length, depth), Ink::Dark);
        }
        canvas.fill(Area::new(x + self.paddle, y + shape.height - 1, PADDLE, 2), Ink::Dark);
        let (across, down) = match self.ball {
            Ball::Waiting => (self.paddle + 5, shape.height - 3),
            Ball::Flying { x, y, .. } => (x, y),
        };
        canvas.fill(Area::new(x + across, y + down, 2, 2), Ink::Dark);
    }

    /// Those that are left, from here to the left.
    fn draw_balls(&self, right: i32, y: i32, canvas: &mut Canvas<'_>) {
        for at in (BALLS - self.balls..BALLS).map(i32::from) {
            canvas.fill(Area::new(right - 4 - 6 * (i32::from(BALLS) - 1 - at), y, 4, 4), Ink::Dark);
        }
    }

    /// An arrow for each speed there is, full up to the one that it has.
    fn draw_speed(&self, right: i32, y: i32, canvas: &mut Canvas<'_>) {
        const FULL: Drawing = drawing!("##..." "###.." ".###." "###.." "##...");
        const EMPTY: Drawing = drawing!("#...." ".#..." "..#.." ".#..." "#....");
        for (at, speed) in (0..).zip(1..=FASTEST) {
            let drawing = if speed <= self.speed { &FULL } else { &EMPTY };
            canvas.draw(drawing, right - 18 + 6 * at, y);
        }
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Arkanoid Best\nVersion: 1\nBest: 87\n")]);
const OK: Step = Step::Press(Key::Ok);
const LEFT: Step = Step::Hold(Key::Left);
const RIGHT: Step = Step::Hold(Key::Right);
const NUDGE: Step = Step::Press(Key::Right);
const GAME: &[Step] = &[OK, Step::Press(Key::Up), OK, LEFT, RIGHT, NUDGE, NUDGE, LEFT, Step::Wait(6_000), OK];
/// The paddle goes away from each ball.
const LOST: &[Step] = &[
    OK,
    Step::Press(Key::Up),
    OK,
    LEFT,
    RIGHT,
    NUDGE,
    NUDGE,
    LEFT,
    Step::Wait(30_000),
    OK,
    LEFT,
    Step::Wait(30_000),
    OK,
    LEFT,
    Step::Wait(30_000),
];
