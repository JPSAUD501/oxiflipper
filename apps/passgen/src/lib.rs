// SPDX-License-Identifier: GPL-3.0-only

//! Makes passwords. Up and Down change what they are made of, Left and Right how long they are, and OK makes another
//! one.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod icon;
mod password;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, Touch, View};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Group, Language, License, NoRandom, Origin, Rgb, Scene, Step, With,
};

use draw::{Shown, draw};
use password::{LONGEST, Password};
use words::WORDS;

pub use password::Kind;

/// How long the light says that there is a new password, or that there is nothing further on, in milliseconds.
const BLINK: u16 = 100;

pub struct PasswordGenerator {
    kind: Kind,
    length: u8,
    /// The chip may not give the random bytes for one.
    password: Result<Password, NoRandom>,
}

impl PasswordGenerator {
    /// What an arrow would change. None is that there is nothing further on.
    fn changed(&self, key: Key) -> Option<(Kind, u8)> {
        match key {
            Key::Up => Some((self.kind.step(true)?, self.length)),
            Key::Down => Some((self.kind.step(false)?, self.length)),
            Key::Left => (self.length > 1).then(|| (self.kind, self.length - 1)),
            Key::Right => (self.length < LONGEST).then(|| (self.kind, self.length + 1)),
            Key::Ok | Key::Back => None,
        }
    }

    fn make(&mut self, with: &mut With<'_>) {
        self.password = Password::new(self.kind, self.length, with.device);
        if self.password.is_ok() {
            with.device.blink(Rgb::BLUE, BLINK);
        }
    }
}

impl App for PasswordGenerator {
    const ABOUT: About = About {
        id: "passgen",
        name: Both { english: "Password Generator", portuguese: "Gerador de senhas" },
        purpose: Both { english: "Makes a random password", portuguese: "Cria uma senha ao acaso" },
        group: Group::Tools,
        folder: "passgen",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/passgen",
            authors: "anakod, henrygab",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "all letters, and as long as it gets", card: Card::Out, steps: LARGEST },
        Scene { name: "one digit", card: Card::Out, steps: SMALLEST },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        const KIND: Kind = Kind::LowercaseAndDigits;
        const LENGTH: u8 = 8;
        Self { kind: KIND, length: LENGTH, password: Password::new(KIND, LENGTH, with.device) }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let password = match &self.password {
            Ok(password) => password.text(),
            Err(none) => {
                let action = Some(Action::press(words.try_again));
                return show(&View { action, ..View::new(words.title, Content::Message(none.message(language))) });
            }
        };
        // An agent reads the title. The password itself is only on the picture.
        let title = Line::from_format(format_args!("{}, {}, {}", words.title, self.kind.name(), self.length));
        let arrows = |key| self.changed(key).is_some();
        let shown = Shown { password, kind: self.kind.name(), length: self.length, arrows: &arrows };
        let picture = |canvas: &mut Canvas<'_>| draw(&shown, words, canvas);
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, _is_ok: bool, with: &mut With<'_>) -> Change {
        match touch {
            Touch::Press(Key::Ok) => {
                let was_there = self.password.is_ok();
                self.make(with);
                if was_there == self.password.is_ok() { Change::Felt } else { Change::Opened }
            }
            Touch::Press(key) | Touch::Repeat(key) if self.password.is_ok() => {
                // At an end the password stays, because nothing else changed.
                let Some(changed) = self.changed(key) else {
                    with.device.blink(Rgb::RED, BLINK);
                    return Change::Stay;
                };
                (self.kind, self.length) = changed;
                self.make(with);
                Change::Moved
            }
            _ => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }

    fn leave(&mut self, _with: &mut With<'_>) {
        if let Ok(password) = &mut self.password {
            password.forget();
        }
    }
}

const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);
const LARGEST: &[Step] = &[UP, UP, RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, RIGHT];
const SMALLEST: &[Step] = &[DOWN, DOWN, LEFT, LEFT, LEFT, LEFT, LEFT, LEFT, LEFT];
