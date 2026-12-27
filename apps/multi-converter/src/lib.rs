// SPDX-License-Identifier: GPL-3.0-only

//! From one unit to another, as the number is typed.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod icon;
pub mod unit;

use oxiflipper_design::{Action, Canvas, Content, Detail, Key as Button, Line, List, Row, Touch, View, step};
use oxiflipper_keypad::{
    Base, CLEAR, Cap, ERASE, Keypad, Layout, Look, Number, Pad, Pressed, SWAP, keep, kept, last_card, read_number,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With};

use draw::{Side, Value, draw};
use unit::{Kind, Unit};

/// All that nine digits can say in Momentum's app, and more: it stops at 31 bits.
pub const BITS: u32 = 32;
/// Without the sign and the point.
pub const DIGITS: usize = 10;

/// What it converts before anyone chose.
const FIRST: [Unit; 2] = [Unit::Base(Base::Decimal), Unit::Base(Base::Hexadecimal)];

pub struct MultiConverter {
    from: Unit,
    to: Unit,
    /// Only what the keys can give for `from`. Nothing is zero.
    typed: Line,
    /// The last digit had no room.
    is_full: bool,
    keypad: Keypad<Key>,
    choosing: Option<Choosing>,
}

/// The units while the person is at them. The number only follows when they are done, so going past another kind loses
/// nothing.
struct Choosing {
    selected: usize,
    from: Unit,
    to: Unit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Digit(u8),
    Point,
    Minus,
    Erase,
    Clear,
    Swap,
    Units,
}

struct Words {
    title: &'static str,
    units: &'static str,
    kind: &'static str,
    from: &'static str,
    to: &'static str,
    change: &'static str,
    full_base: &'static str,
    full: &'static str,
    too_cold: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "Converter",
        units: "Units",
        kind: "Kind",
        from: "From",
        to: "To",
        change: "Change",
        full_base: "32 bits max",
        full: "10 digits max",
        too_cold: "Too cold to exist",
    },
    portuguese: Words {
        title: "Conversor",
        units: "Unidades",
        kind: "Tipo",
        from: "De",
        to: "Para",
        change: "Mudar",
        full_base: "Até 32 bits",
        full: "Até 10 dígitos",
        too_cold: "Frio impossível",
    },
};

const FACES: [&str; 16] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "A", "B", "C", "D", "E", "F"];

const fn n(digit: u8) -> Cap<Key> {
    Cap::new(Key::Digit(digit), FACES[digit as usize])
}

const BACKWARDS: Cap<Key> = Cap::new(Key::Erase, ERASE);
const POINT: Cap<Key> = Cap::new(Key::Point, ".");
const MINUS: Cap<Key> = Cap::new(Key::Minus, "−");

const fn units(columns: u8) -> Cap<Key> {
    Cap::wide(Key::Units, "", columns)
}

const NUMBERS: Pad<Key> = Pad {
    wide: Layout {
        columns: 11,
        rows: &[
            &[n(1), n(2), n(3), n(4), n(5), BACKWARDS, Cap::new(Key::Clear, CLEAR), units(4)],
            &[n(6), n(7), n(8), n(9), n(0), POINT, MINUS, Cap::wide(Key::Swap, SWAP, 4)],
        ],
    },
    tall: Layout {
        columns: 4,
        rows: &[
            &[n(7), n(8), n(9), BACKWARDS],
            &[n(4), n(5), n(6), Cap::new(Key::Clear, CLEAR)],
            &[n(1), n(2), n(3), MINUS],
            &[n(0), POINT, Cap::wide(Key::Swap, SWAP, 2)],
            &[units(4)],
        ],
    },
};

const BASES: Pad<Key> = Pad {
    wide: Layout {
        columns: 13,
        rows: &[
            &[n(0), n(1), n(2), n(3), n(4), n(5), n(6), n(7), n(8), n(9), BACKWARDS, Cap::wide(Key::Clear, "CLR", 2)],
            &[n(10), n(11), n(12), n(13), n(14), n(15), Cap::wide(Key::Swap, SWAP, 2), units(5)],
        ],
    },
    tall: Layout {
        columns: 5,
        rows: &[
            &[n(7), n(8), n(9), n(10), n(11)],
            &[n(4), n(5), n(6), n(12), n(13)],
            &[n(1), n(2), n(3), n(14), n(15)],
            &[n(0), Cap::wide(Key::Erase, ERASE, 2), Cap::wide(Key::Clear, "CLR", 2)],
            &[Cap::new(Key::Swap, SWAP), units(4)],
        ],
    },
};

/// The rows of the screen with the units.
#[derive(Clone, Copy)]
enum Choice {
    Kind,
    From,
    To,
}

const CHOICES: [Choice; 3] = [Choice::Kind, Choice::From, Choice::To];

impl MultiConverter {
    fn new(from: Unit, to: Unit, typed: Line) -> Self {
        let mut new = Self { from, to, typed, is_full: false, keypad: Keypad::new(Key::Digit(7)), choosing: None };
        new.stay_on_a_key();
        new
    }

    const fn pad(&self) -> &'static Pad<Key> {
        if let Unit::Base(_) = self.from { &BASES } else { &NUMBERS }
    }

    fn look(&self, key: Key, words: &Words) -> Look {
        match (key, self.from) {
            (Key::Digit(digit), Unit::Base(base)) if digit >= base.radix() => Look::Away,
            (Key::Minus, from) if !from.kind().takes_minus() => Look::Away,
            (Key::Units, _) => Look::Says(words.units),
            _ => Look::Plain,
        }
    }

    /// The keys of another unit may not have the one that was selected.
    fn stay_on_a_key(&mut self) {
        let is_there = self.look(self.keypad.at, &WORDS.english) != Look::Away && self.pad().has(self.keypad.at);
        if !is_there {
            self.keypad.at = Key::Digit(1);
        }
    }

    /// Of a number in one of the bases.
    fn whole(&self) -> u64 {
        let Unit::Base(base) = self.from else { return 0 };
        base.read(self.typed.as_str(), BITS).unwrap_or(0)
    }

    fn put(&mut self, digit: u8) {
        if let Unit::Base(base) = self.from {
            match base.push(self.whole(), digit, BITS) {
                Some(value) => self.typed = plain(base, value),
                None => self.is_full = true,
            }
            return;
        }
        // A zero before a digit says nothing.
        if matches!(self.typed.as_str(), "0" | "-0") {
            self.typed.remove(self.typed.count() - 1);
        }
        let count = self.typed.as_str().bytes().filter(u8::is_ascii_digit).count();
        self.is_full = count >= DIGITS || !self.typed.push(char::from(b'0' + digit % 10));
    }

    fn press(&mut self, key: Key) -> Change {
        match key {
            Key::Digit(digit) => self.put(digit),
            Key::Point if !self.typed.as_str().contains('.') => {
                if !self.typed.as_str().ends_with(|letter: char| letter.is_ascii_digit()) {
                    self.typed.push('0');
                }
                self.typed.push('.');
            }
            Key::Point => {}
            Key::Minus if self.typed.as_str().starts_with('-') => self.typed.remove(0),
            Key::Minus => _ = self.typed.insert(0, '-'),
            Key::Erase => self.typed.remove(self.typed.count().saturating_sub(1)),
            Key::Clear => self.typed = Line::default(),
            Key::Swap => self.change(self.to, self.from),
            Key::Units => {
                self.choosing = Some(Choosing { selected: 1, from: self.from, to: self.to });
                return Change::Opened;
            }
        }
        Change::Moved
    }

    /// A number keeps what it is worth in another base. In another unit of the same kind its digits stay, and for
    /// anything else it begins again.
    fn change(&mut self, from: Unit, to: Unit) {
        let value = self.whole();
        self.typed = match (self.from, from) {
            (Unit::Base(_), Unit::Base(_)) if value == 0 => Line::default(),
            (Unit::Base(_), Unit::Base(base)) => plain(base, value),
            (before, from) if before.kind() == from.kind() => self.typed.clone(),
            _ => Line::default(),
        };
        (self.from, self.to) = (from, to);
        self.stay_on_a_key();
    }

    fn done(&mut self) -> Option<Change> {
        let Choosing { from, to, .. } = self.choosing.take()?;
        self.change(from, to);
        Some(Change::Returned)
    }

    fn values(&self, words: &'static Words) -> (Value, Value) {
        if let (Unit::Base(_), Unit::Base(to)) = (self.from, self.to) {
            let from = if let Unit::Base(base) = self.from { base } else { to };
            return (Value::Text(from.text(self.whole())), Value::Text(to.text(self.whole())));
        }
        let typed = if self.typed.as_str().is_empty() { "0" } else { self.typed.as_str() };
        let value = read_number(typed).unwrap_or(0.0);
        let to = match self.from.convert(value, self.to) {
            Ok(value) => Number::new(value).map_or(Value::Words(words.too_cold), Value::Number),
            Err(unit::BelowAbsoluteZero) => Value::Words(words.too_cold),
        };
        (Value::Text(Line::from_format(format_args!("{typed}"))), to)
    }

    fn read(text: &str) -> Option<Self> {
        let mut parts = text.split(' ');
        let (from, to) = (Unit::find(parts.next()?)?, Unit::find(parts.next()?)?);
        if from == to || from.kind() != to.kind() {
            return None;
        }
        let mut new = Self::new(from, to, Line::default());
        // One key after the other, so that nothing gets in that they cannot give.
        for letter in parts.next().unwrap_or_default().chars() {
            let key = match letter {
                '-' if new.typed.as_str().is_empty() => Key::Minus,
                '.' => Key::Point,
                _ => Key::Digit(letter.to_digit(16)? as u8),
            };
            if !new.pad().has(key) || new.look(key, &WORDS.english) == Look::Away {
                return None;
            }
            new.press(key);
        }
        new.is_full = false;
        Some(new)
    }
}

impl Choosing {
    fn step(&mut self, is_next: bool) {
        match CHOICES[self.selected] {
            Choice::Kind => {
                let (at, count) = (self.from.kind() as usize, Kind::ALL.len());
                let units = Kind::ALL[if is_next { at + 1 } else { at + count - 1 } % count].units();
                (self.from, self.to) = (units[0], units[1]);
            }
            // The other one gives way, so that every unit can be on both sides.
            Choice::From => {
                let from = self.from.step(is_next);
                (self.from, self.to) = (from, if from == self.to { self.from } else { self.to });
            }
            Choice::To => {
                let to = self.to.step(is_next);
                (self.from, self.to) = (if to == self.from { self.to } else { self.from }, to);
            }
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (name, value) = match CHOICES[at] {
                Choice::Kind => (words.kind, self.from.kind().name()),
                Choice::From => (words.from, self.from.name()),
                Choice::To => (words.to, self.to.name()),
            };
            let value = *value.of(language);
            show(Row::new(name, Action::press(words.change)).detail(Detail::Choice(value.into())));
        };
        let list = List { count: CHOICES.len(), selected: self.selected, row: &row, empty: None };
        show(&View::new(words.units, Content::List(list)));
    }
}

/// Without the spaces that are only for who reads it.
fn plain(base: Base, value: u64) -> Line {
    let mut plain = Line::default();
    base.text(value).as_str().chars().filter(|letter| *letter != ' ').for_each(|digit| _ = plain.push(digit));
    plain
}

impl App for MultiConverter {
    const ABOUT: About = About {
        id: "multi-converter",
        name: Both { english: "Multi Converter", portuguese: "Conversor" },
        purpose: Both {
            english: "Converts bases, temperatures, lengths and angles",
            portuguese: "Converte bases, temperaturas, comprimentos e ângulos",
        },
        group: Group::Tools,
        folder: "multi_converter",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/multi_converter",
            authors: "theisolinearchip",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "to binary", card: last_card!("HEX BIN DEADBEEF"), steps: &[] },
        Scene { name: "from binary, with a digit too many", card: BINARY, steps: &[Step::Press(Button::Ok)] },
        Scene { name: "a length", card: last_card!("km mi 42.195"), steps: &[] },
        Scene { name: "a small one", card: last_card!("cm mi 0.0025"), steps: &[] },
        Scene { name: "a temperature under zero", card: last_card!("C F -40.5"), steps: &[] },
        Scene { name: "one that cannot be", card: last_card!("F C -459.68"), steps: &[] },
        Scene { name: "as many digits as it takes", card: MOST_DIGITS, steps: &[Step::Press(Button::Ok)] },
        Scene { name: "units", card: last_card!("km mi 42.195"), steps: OPEN_UNITS },
        Scene { name: "what is converted", card: last_card!("km mi 42.195"), steps: CHOOSE_KIND },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let [from, to] = FIRST;
        Self::read(kept(with.files).as_str()).unwrap_or_else(|| Self::new(from, to, Line::default()))
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        if let Some(choosing) = &self.choosing {
            return choosing.show(language, show);
        }
        let (from, to) = self.values(words);
        let from = Side { name: self.from.name().of(language), value: from };
        let to = Side { name: self.to.name().of(language), value: to };
        let full = if let Unit::Base(_) = self.from { words.full_base } else { words.full };
        let note = self.is_full.then_some(full);
        let look = |key| match (key, language) {
            (Key::Point, Language::Portuguese) => Look::Says(","),
            _ => self.look(key, words),
        };
        let selected = if let Look::Says(face) = look(self.keypad.at) { face } else { self.pad().face(self.keypad.at) };
        let title = Line::from_format(format_args!(
            "{} [{selected}] {} {} = {} {}{}{}",
            words.title,
            from.value.text(i32::MAX, false, language).as_str(),
            from.name,
            to.value.text(i32::MAX, false, language).as_str(),
            to.name,
            if note.is_some() { ". " } else { "" },
            note.unwrap_or_default(),
        ));
        let picture = |canvas: &mut Canvas<'_>| {
            let room = self.keypad.draw(canvas, self.pad(), &look);
            draw(&mut canvas.part(room), &from, &to, note, language);
        };
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(choosing) = &mut self.choosing {
            match touch {
                Touch::Press(Button::Left) | Touch::Repeat(Button::Left) => choosing.step(false),
                Touch::Press(Button::Right) | Touch::Repeat(Button::Right) => choosing.step(true),
                _ if is_ok => choosing.step(true),
                _ => choosing.selected = step(choosing.selected, CHOICES.len(), touch),
            }
            return Change::Moved;
        }
        let mut keypad = self.keypad;
        let pressed = keypad.touch(self.pad(), with.turn, touch, &|key| self.look(key, &WORDS.english));
        self.keypad = keypad;
        if pressed == Pressed::Nothing {
            return Change::Stay;
        }
        self.is_full = false;
        if let Pressed::Key(key) = pressed { self.press(key) } else { Change::Moved }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.done()
    }

    /// The units that somebody chose are for the next time too.
    fn leave(&mut self, with: &mut With<'_>) {
        self.done();
        let (from, to, typed) = (self.from.short(), self.to.short(), self.typed.as_str());
        let is_first = [self.from, self.to] == FIRST && typed.is_empty();
        let last = Line::from_format(format_args!("{from} {to} {typed}"));
        keep(with.files, if is_first { "" } else { last.as_str().trim_end() });
    }
}

const BINARY: Card = last_card!("BIN DEC 11111111111111111111111111111111");
const MOST_DIGITS: Card = last_card!("ft in 12345.67890");
/// From the 7, whichever way the device is held.
const OPEN_UNITS: &[Step] =
    &[Step::Press(Button::Up), Step::Press(Button::Left), Step::Press(Button::Left), Step::Press(Button::Ok)];
const CHOOSE_KIND: &[Step] = &[
    Step::Press(Button::Up),
    Step::Press(Button::Left),
    Step::Press(Button::Left),
    Step::Press(Button::Ok),
    Step::Press(Button::Up),
];
