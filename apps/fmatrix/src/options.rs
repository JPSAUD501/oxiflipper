// SPDX-License-Identifier: GPL-3.0-only

//! What a person chooses in the rain, and its file. Momentum's app forgets it, so there is no format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Both, Files, Over, Trouble, read_lines, save_lines};
use oxiflipper_scenery::{Amount, Setting, Turned};

const FILE: &str = "settings.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Fmatrix Settings", versions: 1..=1, kind: () }];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Capitals,
    Small,
    Numbers,
    Symbols,
    Inverted,
    Fastest,
    Slowest,
    New,
    Longest,
    Shortest,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Options {
    pub capitals: bool,
    pub small: bool,
    pub numbers: bool,
    pub symbols: bool,
    pub inverted: bool,
    /// Dots in each step.
    pub fastest: Amount,
    pub slowest: Amount,
    /// How soon a column that is gone comes again. With 5 it is as in Momentum, which asks for it and does nothing
    /// with it.
    pub new: Amount,
    /// In letters.
    pub longest: Amount,
    pub shortest: Amount,
}

impl Choice {
    pub const ALL: &'static [Self] = &[
        Self::Capitals,
        Self::Small,
        Self::Numbers,
        Self::Symbols,
        Self::Inverted,
        Self::Fastest,
        Self::Slowest,
        Self::New,
        Self::Longest,
        Self::Shortest,
    ];

    pub const fn name(self) -> Both<&'static str> {
        match self {
            Self::Capitals => Both { english: "ABC", portuguese: "ABC" },
            Self::Small => Both { english: "abc", portuguese: "abc" },
            Self::Numbers => Both { english: "123", portuguese: "123" },
            Self::Symbols => Both { english: "Symbols", portuguese: "Símbolos" },
            Self::Inverted => Both { english: "Inverted", portuguese: "Inverter" },
            Self::Fastest => Both { english: "Fastest", portuguese: "Mais rápida" },
            Self::Slowest => Both { english: "Slowest", portuguese: "Mais lenta" },
            Self::New => Both { english: "New ones", portuguese: "Novas" },
            Self::Longest => Both { english: "Longest", portuguese: "Mais longa" },
            Self::Shortest => Both { english: "Shortest", portuguese: "Mais curta" },
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::Capitals => "Capitals",
            Self::Small => "Small_letters",
            Self::Numbers => "Numbers",
            Self::Symbols => "Symbols",
            Self::Inverted => "Inverted",
            Self::Fastest => "Max_speed",
            Self::Slowest => "Min_speed",
            Self::New => "Spawn_rate",
            Self::Longest => "Max_length",
            Self::Shortest => "Min_length",
        }
    }
}

/// An option, to look at and to change.
enum Place<'a> {
    Switch(&'a mut bool),
    Amount(&'a mut Amount),
}

impl Options {
    /// Until the person chooses others.
    pub const FIRST: Self = Self {
        capitals: true,
        small: false,
        numbers: false,
        symbols: false,
        inverted: false,
        fastest: Amount::new(3, 1, 20),
        slowest: Amount::new(1, 1, 20),
        new: Amount::new(5, 1, 10),
        longest: Amount::new(10, 1, 10),
        shortest: Amount::new(3, 1, 10),
    };

    const fn place(&mut self, choice: Choice) -> Place<'_> {
        match choice {
            Choice::Capitals => Place::Switch(&mut self.capitals),
            Choice::Small => Place::Switch(&mut self.small),
            Choice::Numbers => Place::Switch(&mut self.numbers),
            Choice::Symbols => Place::Switch(&mut self.symbols),
            Choice::Inverted => Place::Switch(&mut self.inverted),
            Choice::Fastest => Place::Amount(&mut self.fastest),
            Choice::Slowest => Place::Amount(&mut self.slowest),
            Choice::New => Place::Amount(&mut self.new),
            Choice::Longest => Place::Amount(&mut self.longest),
            Choice::Shortest => Place::Amount(&mut self.shortest),
        }
    }

    pub fn setting(&self, choice: Choice) -> Setting {
        match self.clone().place(choice) {
            Place::Switch(is_on) => Setting::Switch(*is_on),
            Place::Amount(amount) => Setting::Number(amount.get()),
        }
    }

    pub fn change(&mut self, choice: Choice, turned: Turned) {
        match self.place(choice) {
            Place::Switch(is_on) => *is_on = !*is_on,
            Place::Amount(amount) => amount.turn(turned),
        }
        self.settle(choice);
    }

    /// The least is never over the most, so the one that was changed takes the other one with it. And there is always
    /// something that falls.
    fn settle(&mut self, changed: Choice) {
        match changed {
            Choice::Fastest => self.slowest.set(self.slowest.get().min(self.fastest.get()).into()),
            Choice::Slowest => self.fastest.set(self.fastest.get().max(self.slowest.get()).into()),
            Choice::Longest => self.shortest.set(self.shortest.get().min(self.longest.get()).into()),
            Choice::Shortest => self.longest.set(self.longest.get().max(self.shortest.get()).into()),
            Choice::Capitals | Choice::Small | Choice::Numbers | Choice::Symbols | Choice::Inverted | Choice::New => {}
        }
        if !(self.capitals || self.small || self.numbers || self.symbols) {
            self.capitals = true;
        }
    }

    /// The first ones, where the card has no others.
    pub fn read(files: &mut dyn Files) -> Self {
        let mut start = Header::new(KINDS);
        let (mut options, mut is_known) = (Self::FIRST, [false; Choice::ALL.len()]);
        let result = read_lines::<64>(files, FILE, |part| {
            start.read(&part)?;
            let Some(field) = part.field else { return Ok(()) };
            let choices = Choice::ALL.iter().zip(&mut is_known);
            if let Some((choice, is_known)) = choices.into_iter().find(|(choice, _)| choice.key() == field.key) {
                // The first line of two that say the same is the one that counts.
                if !core::mem::replace(is_known, true) {
                    match options.place(*choice) {
                        Place::Switch(is_on) => *is_on = field.value.switches().one().unwrap_or(*is_on),
                        Place::Amount(amount) => {
                            amount.set(field.value.numbers::<u16>().one().unwrap_or(amount.get()).into());
                        }
                    }
                }
            }
            Ok(())
        });
        if result.is_err() || start.missing().is_some() {
            return Self::FIRST;
        }
        options.settle(Choice::Fastest);
        options.settle(Choice::Longest);
        options
    }

    pub fn save(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let mut now = self.clone();
        let lines = Choice::ALL.iter().map(move |choice| {
            let data = match now.place(*choice) {
                Place::Switch(is_on) => Data::Switch(*is_on),
                Place::Amount(amount) => Data::Number(amount.get().into()),
            };
            Line::Field(choice.key(), data)
        });
        save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(lines))
    }
}
