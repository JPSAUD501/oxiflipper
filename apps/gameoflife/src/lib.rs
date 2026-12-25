// SPDX-License-Identifier: GPL-3.0-only

//! Conway's Game of Life. Each dot of the display is a cell, and the person only looks.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod field;
mod settings;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Detail, Ink, Key, Line, List, Row, Touch, View, step};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Fault, Group, Language, License, Origin, Scene, Step, Trouble, With,
};

use field::Field;
use settings::{Seed, Settings, Speed};
use words::{WORDS, Words};

/// What only goes round and round is at rest when it does so in no more generations than this. Of what comes by chance,
/// the pentadecathlon has the longest way, 15 generations, and beside it others go round in 2, 3 or 4.
const ROUND: usize = 60;
/// For how many generations it is left at rest before new cells come.
const REST: u8 = 20;

pub struct GameOfLife {
    field: Field,
    age: u32,
    /// The marks of the last generations.
    marks: [u32; ROUND],
    /// For how many generations nothing new came.
    rest: u8,
    settings: Settings,
    /// When the next generation comes.
    next: u32,
    /// The list is over the field, with this row selected.
    menu: Option<usize>,
    /// Why the card does not have the settings.
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    StartOver,
    Speed,
    Seed,
    Age,
    Alive,
    NotSaved(Trouble),
}

impl GameOfLife {
    fn start_over(&mut self, with: &mut With<'_>) {
        (self.field, self.age, self.marks, self.rest) = (Field::new(with.random), 0, [0; ROUND], 0);
    }

    fn grow(&mut self, with: &mut With<'_>) {
        if self.settings.seed == Seed::Always {
            self.field.sprinkle(with.random);
        }
        self.field.step();
        self.age = self.age.saturating_add(1);
        let mark = self.field.mark();
        self.rest = if self.marks.contains(&mark) { self.rest.saturating_add(1) } else { 0 };
        self.marks[self.age as usize % ROUND] = mark;
        if self.settings.seed == Seed::AtRest && self.rest >= REST {
            self.field.add_patch(with.random);
            self.rest = 0;
        }
    }

    /// The rows of the list.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        [Entry::GoOn, Entry::StartOver, Entry::Speed, Entry::Seed, Entry::Age, Entry::Alive]
            .into_iter()
            .chain(self.trouble.map(Entry::NotSaved))
    }

    fn touch_menu(&mut self, at: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let turned = match touch {
            Touch::Press(Key::Left) => Some(false),
            Touch::Press(Key::Right) => Some(true),
            _ => is_ok.then_some(true),
        };
        match (self.entries().nth(at), turned) {
            (Some(Entry::GoOn), _) if is_ok => {
                (self.menu, self.next) = (None, with.now);
                Change::Returned
            }
            (Some(Entry::StartOver), _) if is_ok => {
                self.start_over(with);
                (self.menu, self.next) = (None, with.now.wrapping_add(self.settings.speed.pause()));
                Change::Returned
            }
            (Some(Entry::Speed), Some(is_up)) => {
                let count = Speed::ALL.len();
                let place = self.settings.speed as usize + if is_up { 1 } else { count - 1 };
                self.settings.speed = Speed::ALL[place % count];
                self.keep(with)
            }
            (Some(Entry::Seed), Some(_)) => {
                self.settings.seed = match self.settings.seed {
                    Seed::AtRest => Seed::Always,
                    Seed::Always => Seed::AtRest,
                };
                self.keep(with)
            }
            _ => {
                self.menu = Some(step(at, self.entries().count(), touch));
                Change::Moved
            }
        }
    }

    fn keep(&mut self, with: &mut With<'_>) -> Change {
        self.trouble = settings::write(with.files, self.settings).err();
        Change::Moved
    }

    fn draw(&self, canvas: &mut Canvas<'_>) {
        let is_portrait = canvas.is_portrait();
        for (y, row) in (0..).zip(self.field.0) {
            for x in (0..field::COLUMNS as i32).filter(|x| row >> x & 1 == 1) {
                let (x, y) = if is_portrait { (y, x) } else { (x, y) };
                canvas.dot(x, y, Ink::Dark);
            }
        }
    }

    fn show_menu(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let choice = |name, value: &'static str| {
            Row::new(name, Action::press(words.change)).detail(Detail::Choice(value.into()))
        };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::StartOver) => show(Row::of(Action::press(words.start_over))),
            Some(Entry::Speed) => show(choice(words.speed, speed(self.settings.speed, words))),
            Some(Entry::Seed) => show(choice(words.seed, seed(self.settings.seed, words))),
            Some(Entry::Age) => show(Row::fact(words.age, number(self.age).as_str())),
            Some(Entry::Alive) => show(Row::fact(words.alive, number(self.field.count()).as_str())),
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(words.not_saved, Fault::Card(trouble).message(language).heading));
            }
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(words.paused, Content::List(list)));
    }
}

fn number(count: u32) -> Line {
    Line::from_format(format_args!("{count}"))
}

fn speed(speed: Speed, words: &Words) -> &'static str {
    match speed {
        Speed::Slow => words.slow,
        Speed::Normal => words.normal,
        Speed::Fast => words.fast,
    }
}

fn seed(seed: Seed, words: &Words) -> &'static str {
    match seed {
        Seed::AtRest => words.at_rest,
        Seed::Always => words.always,
    }
}

impl App for GameOfLife {
    const ABOUT: About = About {
        id: "gameoflife",
        name: Both { english: WORDS.english.name, portuguese: WORDS.portuguese.name },
        purpose: Both {
            english: "Watch cells live and die by a simple rule",
            portuguese: "Veja células viverem e morrerem por uma regra simples",
        },
        group: Group::Games,
        folder: "gameoflife",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/game_of_life",
            authors: "@tgxn and @itsyourbedtime",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "after a while", card: Card::In(&[]), steps: &[Step::Wait(20_000)] },
        Scene { name: "paused", card: Card::In(&[]), steps: &[Step::Wait(20_000), Step::Press(Key::Back)] },
        Scene { name: "another speed", card: Card::In(&[]), steps: &[OK, DOWN, DOWN, OK] },
        Scene { name: "without a card", card: Card::Out, steps: &[OK, DOWN, DOWN, DOWN, OK, UP, UP, UP, UP] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let settings = settings::read(with.files);
        Self {
            field: Field::new(with.random),
            age: 0,
            marks: [0; ROUND],
            rest: 0,
            settings,
            next: with.now.wrapping_add(settings.speed.pause()),
            menu: None,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        if let Some(selected) = self.menu {
            return self.show_menu(selected, language, show);
        }
        let words = WORDS.of(language);
        let (age, alive) = (self.age, self.field.count());
        let title = Line::from_format(format_args!("{}, {}: {age}, {}: {alive}", words.name, words.age, words.alive));
        show(&View::new(title.as_str(), Content::Drawing(&|canvas| self.draw(canvas))));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(at) = self.menu {
            return self.touch_menu(at, touch, is_ok, with);
        }
        if touch != Touch::Press(Key::Ok) {
            return Change::Stay;
        }
        self.menu = Some(0);
        Change::Opened
    }

    /// The first one opens the list, and the next one closes the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.menu.is_none().then(|| {
            self.menu = Some(0);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        self.menu.is_none().then_some(self.next)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.grow(with);
        self.next = with.now.wrapping_add(self.settings.speed.pause());
        Change::Progress
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        self.menu = self.menu.or(Some(0));
    }
}

const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const OK: Step = Step::Press(Key::Ok);

#[cfg(test)]
mod tests {
    use oxiflipper_design::Turn;
    use oxiflipper_kit::Random;
    use oxiflipper_stage::Slot;

    use super::*;

    #[test]
    fn new_cells_come_once_the_others_only_go_round() {
        // Ten in a row become a pentadecathlon, and three in a row turn. Together they go round in 30 generations.
        let ten = 0x3FF << 40;
        let field = Field(core::array::from_fn(|y| if y == 30 { ten } else { 0 } | if y == 5 { 7 << 90 } else { 0 }));
        let (mut random, mut files) = (Random::new(2026), Slot::new(Card::In(&[])));
        let mut with =
            With { now: 0, language: Language::English, turn: Turn::Landscape, random: &mut random, files: &mut files };
        let mut app = GameOfLife { field, ..GameOfLife::open(None, &mut with) };
        let mut alone = app.field.clone();
        let mut ages = 0;
        while app.field == alone {
            app.grow(&mut with);
            alone.step();
            ages += 1;
        }
        // They are there first, then once around, and then left at rest for a while.
        assert!((30 + u32::from(REST)..200).contains(&ages), "after {ages} generations");
    }
}
