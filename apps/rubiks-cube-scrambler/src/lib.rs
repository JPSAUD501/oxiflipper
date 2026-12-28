// SPDX-License-Identifier: GPL-3.0-only

//! Moves that scramble a Rubik's cube. OK makes new ones, and Down has the rest.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;
mod left;
mod scramble;
mod words;

use oxiflipper_design::{
    Action, Align, Area, Canvas, Content, Detail, Key, Line, List, Page, Row, Scroll, Touch, View, Weight, step, within,
};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Group, Language, License, Mark, NotSaved, Origin, Scene, Step, With, draw_foot,
};
use oxiflipper_table::Keeper;

use left::Left;
use scramble::{MOVES, Scramble, scramble, written};
use words::{WORDS, Words};

pub struct Scrambler {
    scramble: Scramble,
    /// The one before this one, for whoever was not done with it.
    before: Option<Scramble>,
    /// A new one is felt.
    vibrates: bool,
    keeper: Keeper<Left>,
    screen: Screen,
}

enum Screen {
    Moves,
    More { selected: usize },
    Letters(Scroll),
}

#[derive(Clone, Copy)]
enum Entry {
    Before,
    Vibrate,
    Letters,
    NotSaved(NotSaved),
}

impl Scrambler {
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let before = self.before.map(|_| Entry::Before);
        let not_saved = self.keeper.not_saved().map(Entry::NotSaved);
        before.into_iter().chain([Entry::Vibrate, Entry::Letters]).chain(not_saved)
    }

    fn keep(&mut self, with: &mut With<'_>) {
        let left = Left { scramble: Some(self.scramble), before: self.before, vibrates: self.vibrates };
        self.keeper.save(&left, with.files);
    }

    fn touch_more(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        let count = self.entries().count();
        match self.entries().nth(within(selected, count)) {
            Some(Entry::Before) if is_ok => {
                if let Some(before) = &mut self.before {
                    core::mem::swap(before, &mut self.scramble);
                }
                self.keep(with);
                self.screen = Screen::Moves;
                Change::Opened
            }
            Some(Entry::Vibrate) if is_ok || is_sideways => {
                self.vibrates = !self.vibrates;
                self.keep(with);
                // So that the person knows what it is like.
                if self.vibrates { Change::Felt } else { Change::Moved }
            }
            Some(Entry::Letters) if is_ok => {
                self.screen = Screen::Letters(Scroll::default());
                Change::Opened
            }
            Some(Entry::NotSaved(_)) if is_ok => {
                self.keep(with);
                NotSaved::tried_again(self.keeper.not_saved().is_none())
            }
            _ => {
                self.screen = Screen::More { selected: step(selected, count, touch) };
                Change::Moved
            }
        }
    }

    fn draw(&self, words: &Words, canvas: &mut Canvas<'_>) {
        let foot = draw_foot(canvas, &[(Mark::Down, words.more), (Mark::Ok, words.new)]);
        let across = if canvas.is_portrait() { 4 } else { 5 };
        let down = MOVES as i32 / across;
        let (width, height) = (canvas.width() / across, (foot - 2) / down);
        for (step, at) in self.scramble.iter().zip(0..) {
            let place = Area::new(at % across * width, 1 + at / across * height, width, height);
            let text = Line::from_format(format_args!("{}{}", step.face, step.turn));
            // The letters of a column are under each other, whatever comes after them.
            let start = place.center(Weight::Bold.width("R2"), 7);
            canvas.write(text.as_str(), start.x, start.y, Align::Left, Weight::Bold);
        }
    }
}

impl App for Scrambler {
    const ABOUT: About = About {
        id: "rubiks_cube_scrambler",
        name: Both { english: "Rubik's Cube Scrambler", portuguese: "Embaralhador de cubo" },
        purpose: Both {
            english: "Gives the moves that scramble a Rubik's cube",
            portuguese: "Dá os movimentos que embaralham um cubo mágico",
        },
        group: Group::Games,
        folder: "rubiks_cube_scrambler",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/rubiks_cube_scrambler",
            authors: "RaZe, Tanish Bhongade",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "more, at first", card: Card::In(&[]), steps: &[DOWN] },
        Scene { name: "more, after a new one", card: Card::In(&[]), steps: &[OK, DOWN, DOWN, OK] },
        Scene { name: "what the letters mean", card: Card::In(&[]), steps: &[DOWN, DOWN, OK] },
        Scene { name: "one that is not saved", card: Card::Out, steps: &[OK, DOWN, UP] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let (left, keeper) = Keeper::<Left>::open(with.files);
        Self {
            scramble: left.scramble.unwrap_or_else(|| scramble(with.random)),
            before: left.before,
            vibrates: left.vibrates,
            keeper,
            screen: Screen::Moves,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.screen {
            Screen::Moves => {
                let picture = |canvas: &mut Canvas<'_>| self.draw(words, canvas);
                show(&View::new(written(&self.scramble).as_str(), Content::Drawing(&picture)));
            }
            Screen::More { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
                    Some(Entry::Before) => show(Row::new(words.before, Action::press(words.show))),
                    Some(Entry::Vibrate) => {
                        let change = Action::press(words.change);
                        show(Row::new(words.vibrate, change).detail(Detail::Switch(self.vibrates)));
                    }
                    Some(Entry::Letters) => show(Row::new(words.letters, Action::press(words.read))),
                    Some(Entry::NotSaved(not_saved)) => show(not_saved.row(language)),
                    None => {}
                };
                let list = List { count: self.entries().count(), selected: *selected, row: &row, empty: None };
                show(&View::new(words.more, Content::List(list)));
            }
            Screen::Letters(scroll) => {
                show(&View::new(words.letters, Content::Page(Page::new(words.text, scroll))));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &self.screen {
            Screen::Moves => match touch {
                Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) => {
                    self.before = Some(core::mem::replace(&mut self.scramble, scramble(with.random)));
                    self.keep(with);
                    if self.vibrates { Change::Felt } else { Change::Moved }
                }
                Touch::Press(Key::Down) => {
                    self.screen = Screen::More { selected: 0 };
                    Change::Opened
                }
                _ => Change::Stay,
            },
            Screen::More { selected } => self.touch_more(*selected, touch, is_ok, with),
            Screen::Letters(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.screen = match self.screen {
            Screen::Moves => return None,
            Screen::More { .. } => Screen::Moves,
            Screen::Letters(_) => {
                Screen::More { selected: self.entries().take_while(|entry| !matches!(entry, Entry::Letters)).count() }
            }
        };
        Some(Change::Returned)
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
