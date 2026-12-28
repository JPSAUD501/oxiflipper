// SPDX-License-Identifier: GPL-3.0-only

//! Counts, one press at a time. It is also the least that an app has to be, to begin another one from.

#![no_std]
#![forbid(unsafe_code)]

mod icon;

use oxiflipper_design::{Action, Content, Fact, Key, Line, Touch, Value, View};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, Origin, Scene, Step, With};

struct Words {
    title: &'static str,
    zero: &'static str,
    vibrate: &'static str,
    on: &'static str,
    off: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words { title: "Counter", zero: "Back to 0", vibrate: "Vibrate", on: "On", off: "Off" },
    portuguese: Words { title: "Contador", zero: "Zerar", vibrate: "Vibrar", on: "Sim", off: "Não" },
};

/// As far as Momentum's app counts.
const MOST: i32 = 99_999;
/// As many digits as the large numbers have room for beside the sign.
const LEAST: i32 = -9999;

pub struct Counter {
    count: i32,
    vibrates: bool,
    pressed: Option<Key>,
}

impl App for Counter {
    const ABOUT: About = About {
        id: "counter",
        name: Both { english: "Counter", portuguese: "Contador" },
        purpose: Both { english: "Counts one more with each press", portuguese: "Conta mais um a cada toque" },
        group: Group::Tools,
        folder: "counter",
        old_folder: None,
        origin: Origin::Behavior { source: "https://github.com/Krulknul/dolphin-counter", authors: "Krulknul" },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene {
            name: "with a count",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Right),
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Down),
            ],
        },
        Scene { name: "under zero", card: Card::Out, steps: &[Step::Press(Key::Down)] },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { count: 0, vibrates: false, pressed: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let number = Line::from_format(format_args!("{}", self.count));
        let vibrates = if self.vibrates { words.on } else { words.off };
        let facts = [Fact { sideways: true, ..Fact::new(words.vibrate, vibrates) }];
        let value = Value {
            number: number.as_str(),
            facts: &facts,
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
            // One press is one, however long it takes.
            Touch::Press(Key::Up | Key::Ok) => {
                let counts = self.count < MOST;
                (self.count, self.pressed) = ((self.count + 1).min(MOST), Some(Key::Up));
                if self.vibrates && counts {
                    return Change::Felt;
                }
            }
            Touch::Press(Key::Down) => (self.count, self.pressed) = ((self.count - 1).max(LEAST), Some(Key::Down)),
            Touch::Press(key @ (Key::Left | Key::Right)) => {
                (self.vibrates, self.pressed) = (!self.vibrates, Some(key));
            }
            _ => return Change::Stay,
        }
        Change::Moved
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        None
    }
}
