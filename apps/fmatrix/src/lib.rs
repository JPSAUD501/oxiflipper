// SPDX-License-Identifier: GPL-3.0-only

//! fmatrix. Letters fall down the display, column by column.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;
mod options;
mod rain;

use oxiflipper_design::{Align, Area, Canvas, Frame, HEIGHT, Ink, Key, Moment, Turn, WIDTH, Weight};
use oxiflipper_kit::{About, Both, Card, Files, Group, License, Origin, Random, Scene, Step, Trouble, With};
use oxiflipper_scenery::{Scenery, Setting, Turned, Watch};

pub use options::{Choice, Options};
use rain::{ACROSS, Column};

pub type App = Watch<Rain>;

const COLUMNS: usize = WIDTH / ACROSS as usize;

pub struct Rain {
    options: Options,
    /// As many of them as there is room for fall. The others wait for the device to be turned.
    columns: [Column; COLUMNS],
    turn: Turn,
    letters: Letters,
}

/// The letters of the design system, drawn once. A letter in the rain can be cut by the edge of the display, and a text
/// cannot.
struct Letters(Frame);

impl Letters {
    const FIRST: u8 = b'!';
    const LAST: u8 = b'~';
    const WIDTH: i32 = 8;
    const HEIGHT: i32 = 10;
    /// Its columns of dots, and the rows over its foot.
    const WIDEST: i32 = 5;
    const OVER: i32 = 8;

    const fn place(letter: u8) -> (i32, i32) {
        let at = (letter - Self::FIRST) as i32;
        let in_row = WIDTH as i32 / Self::WIDTH;
        (at % in_row * Self::WIDTH, at / in_row * Self::HEIGHT)
    }

    const NONE: Self = Self(Frame::new());

    fn write(&mut self) {
        let mut canvas = Canvas::new(&mut self.0, Turn::Landscape, Moment::default());
        for letter in Self::FIRST..=Self::LAST {
            let (x, y) = Self::place(letter);
            let text = [letter];
            let text = str::from_utf8(&text).unwrap_or_default();
            let air = (Self::WIDEST - Weight::Regular.width(text)) / 2;
            canvas.write(text, x + air.max(0), y, Align::Left, Weight::Regular);
        }
    }

    /// `x` is where the letter begins, and `foot` the row under it.
    fn draw(&self, letter: u8, x: i32, foot: i32, ink: Ink, canvas: &mut Canvas<'_>) {
        if !(Self::FIRST..=Self::LAST).contains(&letter) {
            return;
        }
        let (left, top) = Self::place(letter);
        for (across, down) in (0..Self::HEIGHT).flat_map(|down| (0..Self::WIDEST).map(move |across| (across, down))) {
            if self.0.is_dark((left + across) as usize, (top + down) as usize) {
                canvas.dot(x + across, foot - Self::OVER + down, ink);
            }
        }
    }
}

const fn height(turn: Turn) -> i32 {
    if matches!(turn, Turn::Portrait) { WIDTH as i32 } else { HEIGHT as i32 }
}

impl Rain {
    /// All of the columns, each somewhere over the picture.
    fn begin(&mut self, random: &mut Random) {
        let height = height(self.turn);
        self.columns = self.columns.map(|_| {
            let mut column = Column::new(&self.options, height, random);
            column.y -= random.below(height as u32) as i32;
            column
        });
    }
}

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const BACK: Step = Step::Press(Key::Back);
/// As long as a step may be late, so that each one falls.
const WAIT: Step = Step::Wait(200);
const LATER: [Step; 40] = [WAIT; 40];

/// A card that has these options.
const EVERYTHING: Card = Card::In(&[(
    "settings.txt",
    "Filetype: Oxiflipper Fmatrix Settings\nVersion: 1\nCapitals: true\nSmall_letters: true\nNumbers: true\n\
     Symbols: true\nInverted: true\nMax_speed: 4\nMin_speed: 1\nSpawn_rate: 9\nMax_length: 10\nMin_length: 6\n",
)]);

impl Scenery for Rain {
    const ABOUT: About = About {
        id: "fmatrix",
        name: Both { english: "Fmatrix", portuguese: "Fmatrix" },
        purpose: Both { english: "Watch a rain of letters", portuguese: "Veja uma chuva de letras" },
        group: Group::Media,
        folder: "fmatrix",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/fmatrix",
            authors: "misterwaztaken",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[WAIT, WAIT, WAIT, WAIT, WAIT, WAIT, WAIT, WAIT] },
        Scene { name: "later", card: Card::In(&[]), steps: &LATER },
        Scene { name: "with everything on", card: EVERYTHING, steps: &LATER },
        Scene { name: "the options", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "the speed", card: Card::In(&[]), steps: &[OK, DOWN, DOWN, DOWN, DOWN, DOWN] },
        Scene { name: "the last options", card: Card::In(&[]), steps: &[OK, UP] },
        Scene { name: "options that the card did not take", card: Card::Out, steps: &[OK, OK, BACK] },
    ];
    const PACE: u32 = 50;
    type Choice = Choice;
    const CHOICES: &'static [Choice] = Choice::ALL;

    const CLOSED: Self =
        Self { options: Options::FIRST, columns: [Column::NONE; _], turn: Turn::Landscape, letters: Letters::NONE };

    fn open(&mut self, with: &mut With<'_>) {
        (self.options, self.turn) = (Options::read(with.files), with.turn);
        self.letters.write();
        self.begin(with.random);
    }

    fn name(choice: Choice) -> Both<&'static str> {
        choice.name()
    }

    fn setting(&self, choice: Choice) -> Setting {
        self.options.setting(choice)
    }

    fn change(&mut self, choice: Choice, turned: Turned, random: &mut Random) {
        self.options.change(choice, turned);
        match choice {
            Choice::Capitals | Choice::Small | Choice::Numbers | Choice::Symbols => {
                self.columns.iter_mut().for_each(|column| column.renew(&self.options, random));
            }
            Choice::Inverted | Choice::Fastest | Choice::Slowest | Choice::New | Choice::Longest | Choice::Shortest => {
            }
        }
    }

    fn reset(&mut self, random: &mut Random) {
        self.options = Options::FIRST;
        self.begin(random);
    }

    fn save(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        self.options.save(files)
    }

    fn step(&mut self, turn: Turn, random: &mut Random) {
        if self.turn != turn {
            self.turn = turn;
            self.begin(random);
        }
        for column in &mut self.columns {
            column.step(&self.options, height(turn), random);
        }
    }

    fn draw(&self, canvas: &mut Canvas<'_>) {
        let ink = if self.options.inverted {
            canvas.fill(canvas.area(), Ink::Dark);
            Ink::Clear
        } else {
            Ink::Dark
        };
        let Area { width, .. } = canvas.area();
        let count = width / ACROSS;
        let left = (width - count * ACROSS + ACROSS - Letters::WIDEST) / 2;
        for (at, column) in (0..count).zip(&self.columns) {
            for (letter, foot) in column.letters() {
                self.letters.draw(letter, left + at * ACROSS, foot, ink, canvas);
            }
        }
    }
}
