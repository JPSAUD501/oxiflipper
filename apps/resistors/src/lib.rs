// SPDX-License-Identifier: GPL-3.0-only

//! The value of a resistor, from the colors of its bands.

#![no_std]
#![forbid(unsafe_code)]

pub mod band;
mod draw;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key as Button, Line, List, Row, Touch, Turn, View, step};
use oxiflipper_keypad::{Number, keep, kept, last_card};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With};

use band::{Color, Colors, Count};
use draw::{Reading, Resistor, draw};
use words::WORDS;

pub struct Resistors {
    colors: Colors,
    count: Count,
    /// Which band is selected. While there is none, the person says how many there are.
    band: Option<usize>,
}

/// 4.7 kΩ and 5%, which there is one of in any drawer.
const FIRST: Colors = Colors {
    digits: [Color::Yellow, Color::Violet, Color::Black],
    multiplier: Color::Red,
    tolerance: Color::Gold,
    coefficient: Color::Brown,
};

impl Resistors {
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.split(' ');
        let bands: usize = parts.next()?.parse().ok()?;
        let count = Count::ALL.into_iter().find(|count| count.bands() == bands)?;
        let mut colors = FIRST;
        for role in Count::Six.roles() {
            let short = parts.next()?;
            let color = Color::ALL.into_iter().find(|color| color.short().english == short)?;
            if !role.takes(color) {
                return None;
            }
            *colors.of_mut(*role) = color;
        }
        Some(Self { colors, count, band: None })
    }

    fn reading(&self) -> Reading {
        // Both are whole, so this is as exact as a number gets.
        let value =
            Line::from_format(format_args!("{}e{}", self.colors.number(self.count), self.colors.multiplier.power()));
        let number = Number::new(value.as_str().parse().unwrap_or(0.0));
        let (number, prefix) = number.map_or((Line::default(), ""), |number| {
            let (number, prefix) = number.scaled(&["", "k", "M", "G"], 0);
            (number.text(4), prefix)
        });
        Reading {
            number,
            unit: Line::from_format(format_args!("{prefix}Ω")),
            tolerance: Line::from_format(format_args!("±{}%", self.colors.tolerance(self.count))),
            coefficient: (self.colors.coefficient(self.count))
                .map(|parts| Line::from_format(format_args!("{parts} ppm/K"))),
        }
    }

    fn show_counts(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(Row::new(words.count(Count::ALL[at]), Action::press(words.read)));
        };
        let list = List { count: Count::ALL.len(), selected: self.count as usize, row: &row, empty: None };
        show(&View::new(words.how_many, Content::List(list)));
    }
}

impl App for Resistors {
    const ABOUT: About = About {
        id: "resistors",
        name: Both { english: "Resistors", portuguese: "Resistores" },
        purpose: Both {
            english: "The value of a resistor from its colors",
            portuguese: "O valor de um resistor pelas cores",
        },
        group: Group::Tools,
        folder: "resistors",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/instantiator/flipper-zero-experimental-apps/tree/main/resistors",
            authors: "Lewis Westbury",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "four bands", card: Card::Out, steps: &[OK] },
        Scene { name: "three bands", card: last_card!("3 Re Re Bk Go Go Br"), steps: &[OK] },
        Scene { name: "five bands, and the last is selected", card: FIVE, steps: &[OK, OK, OK, OK, OK] },
        Scene { name: "six bands", card: SIX, steps: &[OK] },
        Scene { name: "six bands, and the last is selected", card: SIX, steps: &[OK, OK, OK, OK, OK, OK] },
        Scene { name: "the largest one", card: LARGEST, steps: &[OK, OK, OK, OK] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self::read(kept(with.files).as_str()).unwrap_or(Self { colors: FIRST, count: Count::Four, band: None })
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let Some(band) = self.band else { return self.show_counts(language, show) };
        let words = WORDS.of(language);
        let reading = self.reading();
        let role = self.count.roles()[band];
        let mut title = Line::from_format(format_args!(
            "{}, {} [{}: {}] {} {} {}",
            words.title,
            words.count(self.count),
            words.role(role),
            self.colors.of(role).name().of(language),
            reading.number.as_str(),
            reading.unit.as_str(),
            reading.tolerance.as_str(),
        ));
        if let Some(coefficient) = &reading.coefficient {
            title.push(' ');
            coefficient.as_str().chars().for_each(|letter| _ = title.push(letter));
        }
        let resistor = Resistor { count: self.count, colors: &self.colors, band, reading: &reading };
        let picture = |canvas: &mut Canvas<'_>| draw(canvas, &resistor, words, language);
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let Some(band) = &mut self.band else {
            if is_ok {
                self.band = Some(0);
                return Change::Opened;
            }
            self.count = Count::ALL[step(self.count as usize, Count::ALL.len(), touch)];
            return Change::Moved;
        };
        // The bands go across in one way to hold it, and down in the other.
        let along = match (with.turn, touch) {
            (Turn::Portrait, touch) => step(*band, self.count.bands(), touch),
            (_, Touch::Press(key)) => step(*band, self.count.bands(), Touch::Press(aside(key))),
            (_, Touch::Repeat(key)) => step(*band, self.count.bands(), Touch::Repeat(aside(key))),
            _ => *band,
        };
        let (next, before) =
            if with.turn == Turn::Portrait { (Button::Right, Button::Left) } else { (Button::Up, Button::Down) };
        match touch {
            Touch::Press(Button::Ok) => *band = step(*band, self.count.bands(), Touch::Press(Button::Down)),
            Touch::Press(key) | Touch::Repeat(key) if key == next || key == before => {
                let role = self.count.roles()[*band];
                let color = self.colors.of_mut(role);
                *color = role.step(*color, key == next);
            }
            Touch::Press(_) | Touch::Repeat(_) => *band = along,
            _ => return Change::Stay,
        }
        Change::Moved
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.band.take().map(|_| Change::Returned)
    }

    fn leave(&mut self, with: &mut With<'_>) {
        let mut last = Line::from_format(format_args!("{}", self.count.bands()));
        for role in Count::Six.roles() {
            last.push(' ');
            self.colors.of(*role).short().english.chars().for_each(|letter| _ = last.push(letter));
        }
        let is_first = self.colors == FIRST && self.count == Count::Four;
        keep(with.files, if is_first { "" } else { last.as_str() });
    }
}

/// The key that goes the same way through a row as this one through a list.
const fn aside(key: Button) -> Button {
    match key {
        Button::Right => Button::Down,
        Button::Left => Button::Up,
        other => other,
    }
}

const OK: Step = Step::Press(Button::Ok);
const FIVE: Card = last_card!("5 Br Bk Bk Or Br Br");
const SIX: Card = last_card!("6 Or Wh Re Bk Bl Vi");
const LARGEST: Card = last_card!("6 Wh Wh Wh Wh Bl Bk");
