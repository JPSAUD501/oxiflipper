// SPDX-License-Identifier: GPL-3.0-only

//! Ohm's law. The person gives any two of voltage, current and resistance, and the third is worked out.

#![no_std]
#![forbid(unsafe_code)]

mod icon;
pub mod ohm;

use oxiflipper_design::{
    Action, Align, Canvas, Content, Detail, Key as Button, LINE, Line, List, NUMERAL_HEIGHT, Row, Touch, View, Weight,
    numerals_width, step, within,
};
use oxiflipper_keypad::{
    CLEAR, Cap, DONE, ERASE, Keypad, Layout, Look, Number, Pad, Pressed, keep, kept, last_card, read_number, write,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With};

use ohm::{Circuit, DividedByZero, Quantity};

/// Without the point. It is what Momentum's app takes with it.
pub const DIGITS: usize = 10;

pub struct VoltCalc {
    given: Given,
    selected: usize,
    typing: Option<Typing>,
}

/// What the person typed, the newest first. There is no third one: it follows from these.
#[derive(Clone, Default)]
struct Given([Option<(Quantity, Line)>; 2]);

struct Typing {
    of: Quantity,
    /// Only what the keys can give.
    text: Line,
    is_full: bool,
    keypad: Keypad<Key>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Digit(u8),
    Point,
    Erase,
    Clear,
    Done,
}

struct Words {
    title: &'static str,
    change: &'static str,
    clear: &'static str,
    power: &'static str,
    /// What to do, while there is nothing to work out.
    hint: &'static str,
    by_zero: &'static str,
    full: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "Ohm's law",
        change: "Change",
        clear: "Clear all",
        power: "Power",
        hint: "Fill in two",
        by_zero: "Divided by 0",
        full: "10 digits max",
    },
    portuguese: Words {
        title: "Lei de Ohm",
        change: "Mudar",
        clear: "Limpar tudo",
        power: "Potência",
        hint: "Informe dois",
        by_zero: "Divisão por 0",
        full: "Até 10 dígitos",
    },
};

const FACES: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

const fn n(digit: u8) -> Cap<Key> {
    Cap::new(Key::Digit(digit), FACES[digit as usize])
}

const POINT: Cap<Key> = Cap::new(Key::Point, ".");
const BACKWARDS: Cap<Key> = Cap::new(Key::Erase, ERASE);
const ALL_CLEAR: Cap<Key> = Cap::new(Key::Clear, CLEAR);

const PAD: Pad<Key> = Pad {
    wide: Layout {
        columns: 7,
        rows: &[
            &[n(1), n(2), n(3), n(4), n(5), BACKWARDS, ALL_CLEAR],
            &[n(6), n(7), n(8), n(9), n(0), POINT, Cap::new(Key::Done, DONE)],
        ],
    },
    tall: Layout {
        columns: 3,
        rows: &[
            &[n(7), n(8), n(9)],
            &[n(4), n(5), n(6)],
            &[n(1), n(2), n(3)],
            &[POINT, n(0), BACKWARDS],
            &[ALL_CLEAR, Cap::wide(Key::Done, DONE, 2)],
        ],
    },
};

/// From a trillionth to a billion.
const PREFIXES: [&str; 8] = ["p", "n", "u", "m", "", "k", "M", "G"];

/// A number has this much in portrait, in dots, beside its unit or over it.
const WORD: i32 = 44;

/// As "4.7 kΩ".
fn measure(value: f64, most_digits: usize, unit: &str, language: Language) -> Line {
    let Some(number) = Number::new(value) else { return Line::default() };
    let (number, prefix) = number.scaled(&PREFIXES, -4);
    // A comma is a dot wider than a point.
    let text = number.fitted(most_digits, WORD - 1, Weight::Regular);
    language.number(format_args!("{} {prefix}{unit}", text.as_str()))
}

/// The same in the letters of the design system, which have no Ω.
fn plain_unit(quantity: Quantity) -> &'static str {
    if quantity == Quantity::Resistance { "ohm" } else { quantity.unit() }
}

fn value(text: &Line) -> f64 {
    read_number(text.as_str()).unwrap_or(0.0)
}

impl Given {
    fn text(&self, of: Quantity) -> Option<&Line> {
        self.0.iter().flatten().find(|(quantity, _)| *quantity == of).map(|(_, text)| text)
    }

    /// The older one of the others gives way to it. With an empty text it is no longer given.
    fn give(&mut self, of: Quantity, text: &Line) {
        if self.text(of) == Some(text) {
            return;
        }
        let mut others = self.0.iter().flatten().filter(|(quantity, _)| *quantity != of).cloned();
        let newest = others.next();
        self.0 = if text.as_str().is_empty() { [newest, others.next()] } else { [Some((of, text.clone())), newest] };
    }

    fn circuit(&self) -> Option<Result<Circuit, DividedByZero>> {
        let [Some((one, a)), Some((other, b))] = &self.0 else { return None };
        Some(Circuit::from_two((*one, value(a)), (*other, value(b))))
    }

    /// The one that is worked out.
    fn third(&self) -> Option<Quantity> {
        Quantity::ALL.into_iter().find(|quantity| self.text(*quantity).is_none()).filter(|_| self.circuit().is_some())
    }

    fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }
}

impl Typing {
    fn new(of: Quantity, text: Line) -> Self {
        Self { of, text, is_full: false, keypad: Keypad::new(Key::Digit(5)) }
    }

    /// False when it is done.
    fn press(&mut self, key: Key) -> bool {
        self.is_full = false;
        match key {
            Key::Digit(digit) => {
                if self.text.as_str() == "0" {
                    self.text = Line::default();
                }
                let count = self.text.as_str().bytes().filter(u8::is_ascii_digit).count();
                self.is_full = count >= DIGITS || !self.text.push(char::from(b'0' + digit % 10));
            }
            Key::Point if self.text.as_str().contains('.') => {}
            Key::Point => {
                if self.text.as_str().is_empty() {
                    self.text.push('0');
                }
                self.text.push('.');
            }
            Key::Erase => self.text.remove(self.text.count().saturating_sub(1)),
            Key::Clear => self.text = Line::default(),
            Key::Done => return false,
        }
        true
    }

    fn show(&self, given: &Given, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let mut after = given.clone();
        after.give(self.of, &self.text);
        // What the other one becomes, as this one is typed.
        let third = after.third().filter(|third| *third != self.of && !self.text.as_str().is_empty());
        let result = third.zip(after.circuit()).map(|(third, circuit)| match circuit {
            Ok(circuit) => (*third.name().of(language), measure(circuit.of(third), 4, third.unit(), language)),
            Err(DividedByZero) => ("", Line::from_format(format_args!("{}", words.by_zero))),
        });
        let under = if self.is_full { Some(("", Line::from_format(format_args!("{}", words.full)))) } else { result };
        let (name, unit) = (*self.of.name().of(language), self.of.unit());
        let text = language.number(if self.text.as_str().is_empty() { "0" } else { self.text.as_str() });
        let text = text.as_str();
        let look = |key| match (key, language) {
            (Key::Point, Language::Portuguese) => Look::Says(","),
            _ => Look::Plain,
        };
        let selected = if let Look::Says(face) = look(self.keypad.at) { face } else { PAD.face(self.keypad.at) };
        let title = Line::from_format(format_args!(
            "{name} [{selected}] {text} {unit}. {} {}",
            under.as_ref().map_or("", |(name, _)| name),
            under.as_ref().map_or("", |(_, text)| text.as_str()),
        ));
        let picture = |canvas: &mut Canvas<'_>| {
            let place = self.keypad.draw(canvas, &PAD, &look);
            let canvas = &mut canvas.part(place);
            let mut room = canvas.area().inset(2, 0);
            room.take_top(1);
            let top = room.take_top(LINE);
            canvas.write(name, top.x, top.y, Align::Left, Weight::Regular);
            write(canvas, unit, top.right(), top.y, Align::Right, Weight::Regular);
            let number = room.take_top(NUMERAL_HEIGHT + 2);
            if numerals_width(text) <= number.width {
                canvas.write_numerals(text, number.right() - numerals_width(text), number.y);
            } else {
                let is_bold = Weight::Bold.width(text) <= number.width;
                let weight = if is_bold { Weight::Bold } else { Weight::Regular };
                canvas.write(text, number.right(), number.y + 4, Align::Right, weight);
            }
            let Some((name, value)) = &under else { return };
            // On one line, or the name over the value where there is the room for it.
            let foot = if room.height >= 2 * LINE + 2 {
                room.take_top(2);
                let line = room.take_top(if name.is_empty() { 0 } else { LINE });
                canvas.write(name, line.x, line.y, Align::Left, Weight::Regular);
                room.take_top(LINE)
            } else {
                let line = room.take_bottom(LINE);
                canvas.write(name, line.x, line.y, Align::Left, Weight::Regular);
                line
            };
            write(canvas, value.as_str(), foot.right(), foot.y, Align::Right, Weight::Regular);
        };
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }
}

impl VoltCalc {
    /// The three, what follows from them, and what clears them.
    fn count(&self) -> usize {
        Quantity::ALL.len() + 1 + usize::from(!self.given.is_empty())
    }

    fn done(&mut self) -> Option<Change> {
        let Typing { of, text, .. } = self.typing.take()?;
        self.given.give(of, &text);
        // On to what the person wants to know, or to what is still missing.
        let is_missing = |quantity: &Quantity| self.given.text(*quantity).is_none();
        if !text.as_str().is_empty() {
            self.selected = Quantity::ALL.iter().position(is_missing).unwrap_or(0);
        }
        Some(Change::Returned)
    }

    fn show_row(&self, at: usize, words: &Words, language: Language, show: &mut dyn FnMut(Row<'_>)) {
        let circuit = self.given.circuit();
        if let Some(quantity) = Quantity::ALL.get(at) {
            let detail = match (self.given.text(*quantity), circuit) {
                (Some(text), _) => measure(value(text), DIGITS, plain_unit(*quantity), language),
                (None, None) => Line::from_format(format_args!("?")),
                (None, Some(Err(DividedByZero))) => Line::from_format(format_args!("{}", words.by_zero)),
                (None, Some(Ok(circuit))) => {
                    let value = measure(circuit.of(*quantity), 5, plain_unit(*quantity), language);
                    Line::from_format(format_args!("= {}", value.as_str()))
                }
            };
            let name = *quantity.name().of(language);
            show(Row::new(name, Action::press(words.change)).detail(Detail::Text(detail.as_str().into())));
        } else if at == Quantity::ALL.len() {
            match circuit {
                Some(Ok(circuit)) => {
                    let power = measure(circuit.power(), 5, "W", language);
                    show(Row::fact(words.power, Line::from_format(format_args!("= {}", power.as_str())).as_str()));
                }
                Some(Err(DividedByZero)) => show(Row::fact(words.power, "?")),
                None => show(Row::fact(words.hint, "")),
            }
        } else {
            show(Row::of(Action::press(words.clear)));
        }
    }

    fn read(text: &str) -> Given {
        let mut given = Given::default();
        let mut parts = text.split(' ');
        while let (Some(letter), Some(digits)) = (parts.next(), parts.next()) {
            let Some(of) = Quantity::ALL.into_iter().find(|quantity| quantity.letter() == letter) else { break };
            // One key after the other, so that nothing gets in that they cannot give.
            let mut typing = Typing::new(of, Line::default());
            for letter in digits.chars() {
                match letter {
                    '.' => _ = typing.press(Key::Point),
                    '0'..='9' => _ = typing.press(Key::Digit(letter as u8 - b'0')),
                    _ => return Given::default(),
                }
            }
            given.give(of, &typing.text);
        }
        given
    }
}

impl App for VoltCalc {
    const ABOUT: About = About {
        id: "voltcalc-app",
        name: Both { english: "Voltage Calculator", portuguese: "Calculadora de tensão" },
        purpose: Both {
            english: "Voltage, current or resistance from the other two",
            portuguese: "Tensão, corrente ou resistência a partir das outras duas",
        },
        group: Group::Tools,
        folder: "voltcalc_app",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/voltage_calculator",
            authors: "Andrew Diamond",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "one is given", card: last_card!("V 5"), steps: &[] },
        Scene { name: "two are given", card: TWO, steps: &[] },
        Scene { name: "one that is worked out is selected", card: TWO, steps: &[DOWN, DOWN] },
        Scene { name: "it never ends", card: THIRD, steps: &[DOWN] },
        Scene { name: "divided by zero", card: ZERO, steps: &[DOWN, DOWN] },
        Scene { name: "a long one", card: LONGEST, steps: &[] },
        Scene { name: "all of the rows", card: TWO, steps: &[DOWN, DOWN, DOWN, DOWN] },
        Scene { name: "nothing is typed yet", card: Card::Out, steps: &[OK] },
        Scene { name: "one is typed, and another follows", card: TWO, steps: &[OK] },
        Scene { name: "as many digits as it takes", card: LONGEST, steps: &[DOWN, OK, OK] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self { given: Self::read(kept(with.files).as_str()), selected: 0, typing: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        if let Some(typing) = &self.typing {
            return typing.show(&self.given, language, show);
        }
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| self.show_row(at, words, language, show);
        let list = List { count: self.count(), selected: self.selected, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let Some(typing) = &mut self.typing else {
            let selected = within(self.selected, self.count());
            match Quantity::ALL.get(selected) {
                _ if !is_ok => self.selected = step(selected, self.count(), touch),
                Some(quantity) => {
                    self.typing = Some(Typing::new(*quantity, self.given.text(*quantity).cloned().unwrap_or_default()));
                    return Change::Opened;
                }
                None => (self.given, self.selected) = (Given::default(), 0),
            }
            return Change::Moved;
        };
        match typing.keypad.touch(&PAD, with.turn, touch, &|_| Look::Plain) {
            Pressed::Key(key) if !typing.press(key) => self.done().unwrap_or(Change::Stay),
            Pressed::Key(_) => Change::Moved,
            Pressed::Moved => {
                typing.is_full = false;
                Change::Moved
            }
            Pressed::Nothing => Change::Stay,
        }
    }

    /// What was typed counts, as with the key that says so.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.done()
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.done();
        let mut last = Line::default();
        // The oldest first, so that reading them in order gives the same.
        for (quantity, text) in self.given.0.iter().rev().flatten() {
            let part = Line::from_format(format_args!("{} {} ", quantity.letter(), text.as_str()));
            part.as_str().chars().for_each(|letter| _ = last.push(letter));
        }
        keep(with.files, last.as_str().trim_end());
    }
}

const OK: Step = Step::Press(Button::Ok);
const DOWN: Step = Step::Press(Button::Down);
const TWO: Card = last_card!("V 12 I 0.02");
const THIRD: Card = last_card!("V 10 R 3");
const ZERO: Card = last_card!("V 5 I 0");
const LONGEST: Card = last_card!("V 9999999999 I 0.123456789");
