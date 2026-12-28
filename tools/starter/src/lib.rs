// SPDX-License-Identifier: GPL-3.0-only

//! Counts, one press at a time. It is the least that an app has to be: write yours in its place.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Action, Content, Key, Line, Touch, Value, View};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With};

/// All that a person reads, once in each language.
struct Words {
    title: &'static str,
    zero: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words { title: "My app", zero: "Back to 0" },
    portuguese: Words { title: "My app", zero: "Zerar" },
};

const MOST: u32 = 99_999;

pub struct Starter {
    count: u32,
    pressed: Option<Key>,
}

impl App for Starter {
    const ABOUT: About = About {
        id: "starter",
        name: Both { english: "My app", portuguese: "My app" },
        purpose: Both { english: "Counts one more with each press", portuguese: "Conta mais um a cada toque" },
        group: Group::Tools,
        folder: "starter",
        old_folder: None,
        // It began as the counter of Oxiflipper. What follows somebody else's source names them here too.
        origin: Origin::Follows {
            source: "https://github.com/JPSAUD501/oxiflipper",
            authors: "Oxiflipper",
            license: License::Gpl3,
            notice: "",
        },
    };

    /// `cargo run` draws a picture of each.
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "with a count", card: Card::Out, steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)] },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { count: 0, pressed: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let number = Line::from_format(format_args!("{}", self.count));
        let value = Value {
            number: number.as_str(),
            facts: &[],
            state: "",
            is_off: false,
            sends: false,
            pressed: self.pressed,
        };
        let action = (self.count != 0).then_some(Action::hold(words.zero));
        show(&View { action, ..View::new(words.title, Content::Value(value)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _with: &mut With<'_>) -> Change {
        self.pressed = None;
        match touch {
            Touch::Hold(Key::Ok) if is_ok => self.count = 0,
            Touch::Press(Key::Up | Key::Ok) => {
                (self.count, self.pressed) = ((self.count + 1).min(MOST), Some(Key::Up));
            }
            Touch::Press(Key::Down) => (self.count, self.pressed) = (self.count.saturating_sub(1), Some(Key::Down)),
            _ => return Change::Stay,
        }
        Change::Moved
    }

    /// There is no screen before this one, so Back closes the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }
}

// For the Flipper this is a program, and `oxi app build` makes the package of it.
#[cfg(target_os = "none")]
oxiflipper_program::app!(oxiflipper_starter, Starter);
