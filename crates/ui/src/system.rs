// SPDX-License-Identifier: GPL-3.0-only

use embedded_graphics::{image::Image, prelude::*};

use crate::{
    brand, components,
    frame::Frame,
    language::{Language, Text},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
}

#[derive(Clone, Copy)]
enum Screen {
    Home,
    Menu { selected: Entry },
    Language { selected: Language },
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Language,
    About,
}

impl Entry {
    const ALL: [Self; 2] = [Self::Language, Self::About];

    const fn name(self, text: &Text) -> &'static str {
        match self {
            Self::Language => text.language,
            Self::About => text.about,
        }
    }
}

/// What the person is looking at, and what each key does about it.
pub struct System {
    screen: Screen,
    language: Language,
}

impl System {
    pub const fn new(language: Language) -> Self {
        Self { screen: Screen::Home, language }
    }

    pub fn press(&mut self, key: Key) {
        self.screen = match (self.screen, key) {
            (Screen::Home, Key::Ok) => Screen::Menu { selected: Entry::Language },

            (Screen::Menu { selected }, Key::Up | Key::Down) => {
                Screen::Menu { selected: step(&Entry::ALL, selected, key) }
            }
            (Screen::Menu { selected: Entry::Language }, Key::Ok) => Screen::Language { selected: self.language },
            (Screen::Menu { selected: Entry::About }, Key::Ok) => Screen::About,
            (Screen::Menu { .. }, Key::Back) => Screen::Home,

            (Screen::Language { selected }, Key::Up | Key::Down) => {
                Screen::Language { selected: step(&Language::ALL, selected, key) }
            }
            (Screen::Language { selected }, Key::Ok) => {
                self.language = selected;
                Screen::Menu { selected: Entry::Language }
            }
            (Screen::Language { .. }, Key::Back) => Screen::Menu { selected: Entry::Language },

            (Screen::About, Key::Back) => Screen::Menu { selected: Entry::About },

            (screen, _) => screen,
        };
    }

    pub fn draw(&self) -> Frame {
        let mut frame = Frame::new();
        let text = self.language.text();
        match self.screen {
            Screen::Home => {
                let Ok(()) = Image::new(&brand::MARK, Point::new(10, 14)).draw(&mut frame);
                let Ok(()) = Image::new(&brand::WORDMARK, Point::new(50, 23)).draw(&mut frame);
                components::action(&mut frame, text.menu);
            }
            Screen::Menu { selected } => {
                components::title(&mut frame, text.menu);
                let names = Entry::ALL.iter().map(|entry| entry.name(text));
                components::list(&mut frame, names, position(&Entry::ALL, selected));
            }
            Screen::Language { selected } => {
                components::title(&mut frame, text.language);
                let names = Language::ALL.iter().map(|language| language.name());
                components::list(&mut frame, names, position(&Language::ALL, selected));
            }
            Screen::About => {
                components::title(&mut frame, text.about);
                components::paragraph(&mut frame, &text.about_lines);
            }
        }
        frame
    }
}

fn position<T: PartialEq>(items: &[T], item: T) -> usize {
    items.iter().position(|other| *other == item).unwrap_or(0)
}

/// The next item in the key's direction. A list goes round at its ends.
fn step<T: Copy + PartialEq>(items: &[T], from: T, key: Key) -> T {
    let distance = if key == Key::Up { items.len() - 1 } else { 1 };
    items[(position(items, from) + distance) % items.len()]
}
