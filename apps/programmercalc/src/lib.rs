// SPDX-License-Identifier: GPL-3.0-only

//! One number in every base at once. It is typed in any of them, and going to another base keeps it.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod icon;

use oxiflipper_design::{Canvas, Content, Details, Fact, Key as Button, Line, Scroll, Touch, View};
use oxiflipper_keypad::{Base, Cap, ERASE, Keypad, Layout, Look, Pad, Pressed, keep, kept, last_card, shows};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With};

/// As much as Momentum's app takes in decimal. It says so for the other bases too, and gives up long before.
pub const BITS: u32 = 64;

pub struct ProgrammerCalc {
    value: u64,
    /// The one that the digits are typed in.
    base: Base,
    /// The last digit had no room.
    is_full: bool,
    keypad: Keypad<Key>,
    /// All of the number, while that is on the screen.
    page: Option<Scroll>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Digit(u8),
    Base,
    Erase,
    Clear,
    Equals,
}

struct Words {
    title: &'static str,
    full: &'static str,
    decimal: &'static str,
    hexadecimal: &'static str,
    binary: &'static str,
    character: &'static str,
    bits: &'static str,
    space: &'static str,
    none: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "Number bases",
        full: "64 bits max",
        decimal: "Decimal",
        hexadecimal: "Hexadecimal",
        binary: "Binary",
        character: "Character",
        bits: "Bits",
        space: "space",
        none: "none",
    },
    portuguese: Words {
        title: "Bases numéricas",
        full: "Até 64 bits",
        decimal: "Decimal",
        hexadecimal: "Hexadecimal",
        binary: "Binário",
        character: "Caractere",
        bits: "Bits",
        space: "espaço",
        none: "nenhum",
    },
};

const fn digit(digit: u8, face: &'static str) -> Cap<Key> {
    Cap::new(Key::Digit(digit), face)
}

const N0: Cap<Key> = digit(0, "0");
const N1: Cap<Key> = digit(1, "1");
const N2: Cap<Key> = digit(2, "2");
const N3: Cap<Key> = digit(3, "3");
const N4: Cap<Key> = digit(4, "4");
const N5: Cap<Key> = digit(5, "5");
const N6: Cap<Key> = digit(6, "6");
const N7: Cap<Key> = digit(7, "7");
const N8: Cap<Key> = digit(8, "8");
const N9: Cap<Key> = digit(9, "9");
const NA: Cap<Key> = digit(10, "A");
const NB: Cap<Key> = digit(11, "B");
const NC: Cap<Key> = digit(12, "C");
const ND: Cap<Key> = digit(13, "D");
const NE: Cap<Key> = digit(14, "E");
const NF: Cap<Key> = digit(15, "F");

const PAD: Pad<Key> = Pad {
    wide: Layout {
        columns: 12,
        rows: &[
            &[N0, N1, N2, N3, N4, N5, N6, N7, N8, N9, Cap::wide(Key::Erase, ERASE, 2)],
            &[
                NA,
                NB,
                NC,
                ND,
                NE,
                NF,
                Cap::wide(Key::Base, "DEC", 2),
                Cap::wide(Key::Clear, "CLR", 2),
                Cap::wide(Key::Equals, "=", 2),
            ],
        ],
    },
    tall: Layout {
        columns: 5,
        rows: &[
            &[N7, N8, N9, NA, NB],
            &[N4, N5, N6, NC, ND],
            &[N1, N2, N3, NE, NF],
            &[N0, Cap::wide(Key::Erase, ERASE, 2), Cap::wide(Key::Clear, "CLR", 2)],
            &[Cap::wide(Key::Base, "DEC", 3), Cap::wide(Key::Equals, "=", 2)],
        ],
    },
};

impl ProgrammerCalc {
    const fn new(base: Base, value: u64) -> Self {
        let first = if matches!(base, Base::Binary) { 1 } else { 7 };
        Self { value, base, is_full: false, keypad: Keypad::new(Key::Digit(first)), page: None }
    }

    fn look(&self, key: Key) -> Look {
        match key {
            Key::Digit(digit) if digit >= self.base.radix() => Look::Away,
            Key::Base => Look::Says(self.base.short()),
            _ => Look::Plain,
        }
    }

    fn press(&mut self, key: Key) -> Change {
        match key {
            Key::Digit(digit) => match self.base.push(self.value, digit, BITS) {
                Some(value) => self.value = value,
                None => self.is_full = true,
            },
            Key::Base => {
                self.base = match self.base {
                    Base::Decimal => Base::Hexadecimal,
                    Base::Hexadecimal => Base::Binary,
                    Base::Binary => Base::Decimal,
                }
            }
            Key::Erase => self.value = self.base.pop(self.value),
            Key::Clear => self.value = 0,
            Key::Equals => {
                self.page = Some(Scroll::default());
                return Change::Opened;
            }
        }
        Change::Moved
    }

    fn read(text: &str) -> Option<Self> {
        let (name, digits) = text.split_once(' ')?;
        let base = Base::ALL.into_iter().find(|base| base.short() == name)?;
        Some(Self::new(base, base.read(digits, BITS)?))
    }
}

/// The character with this number, or its name when it is one that nobody sees. A number past ASCII is one of Latin-1,
/// as on Momentum's display.
fn character(value: u64, words: &Words) -> Option<Line> {
    const NAMES: [&str; 32] = [
        "NUL", "SOH", "STX", "ETX", "EOT", "ENQ", "ACK", "BEL", "BS", "TAB", "LF", "VT", "FF", "CR", "SO", "SI", "DLE",
        "DC1", "DC2", "DC3", "DC4", "NAK", "SYN", "ETB", "CAN", "EM", "SUB", "ESC", "FS", "GS", "RS", "US",
    ];
    let code = u8::try_from(value).ok()?;
    let mut letter = [0; 4];
    let text = match code {
        0..32 => NAMES[usize::from(code)],
        b' ' => words.space,
        0x7f => "DEL",
        _ if shows(code.into()) => char::from(code).encode_utf8(&mut letter),
        _ => return None,
    };
    Some(Line::from_format(format_args!("{text}")))
}

impl App for ProgrammerCalc {
    const ABOUT: About = About {
        id: "programmercalc",
        name: Both { english: "Programmer Calculator", portuguese: "Calculadora de programador" },
        purpose: Both {
            english: "A number in decimal, hexadecimal and binary",
            portuguese: "Um número em decimal, hexadecimal e binário",
        },
        group: Group::Tools,
        folder: "programmercalc",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/armixz/Flipper-Zero-Programmer-Calculator",
            authors: "armixz",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "a character", card: last_card!("HEX 41"), steps: &[] },
        Scene { name: "32 bits", card: last_card!("HEX DEADBEEF"), steps: &[] },
        Scene { name: "in binary", card: last_card!("BIN 1010011010"), steps: &[] },
        Scene { name: "as much as it takes, and one digit more", card: FULL, steps: &[Step::Press(Button::Ok)] },
        Scene { name: "all of a number", card: last_card!("DEC 97"), steps: EQUALS_KEY },
        Scene { name: "all of the largest one", card: FULL, steps: EQUALS_KEY },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self::read(kept(with.files).as_str()).unwrap_or(Self::new(Base::Decimal, 0))
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let [decimal, hexadecimal, binary] = Base::ALL.map(|base| base.text(self.value));
        let character = character(self.value, words);
        if let Some(scroll) = &self.page {
            let bits = Line::from_format(format_args!("{}", BITS - self.value.leading_zeros()));
            let facts = [
                Fact::new(words.decimal, decimal.as_str()),
                Fact::new(words.hexadecimal, hexadecimal.as_str()),
                Fact::new(words.binary, binary.as_str()),
                Fact::new(words.character, character.as_ref().map_or(words.none, Line::as_str)),
                Fact::new(words.bits, bits.as_str()),
            ];
            return show(&View::new(words.title, Content::Details(Details { facts: &facts, scroll })));
        }
        let look = |key| self.look(key);
        let note = self.is_full.then_some(words.full);
        let selected = if let Look::Says(face) = look(self.keypad.at) { face } else { PAD.face(self.keypad.at) };
        let title = Line::from_format(format_args!(
            "{} [{selected}] {}, DEC {}, HEX {}, BIN {}, {}{}",
            words.title,
            self.base.short(),
            decimal.as_str(),
            hexadecimal.as_str(),
            binary.as_str(),
            character.as_ref().map_or("", Line::as_str),
            note.unwrap_or_default(),
        ));
        let picture = |canvas: &mut Canvas<'_>| {
            let room = self.keypad.draw(canvas, &PAD, &look);
            draw::draw(&mut canvas.part(room), self.value, self.base, character.as_ref(), note);
        };
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, _is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(scroll) = &self.page {
            scroll.touch(touch);
            return Change::Stay;
        }
        let mut keypad = self.keypad;
        let pressed = keypad.touch(&PAD, with.turn, touch, &|key| self.look(key));
        self.keypad = keypad;
        if pressed == Pressed::Nothing {
            return Change::Stay;
        }
        self.is_full = false;
        if let Pressed::Key(key) = pressed { self.press(key) } else { Change::Moved }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.page.take().map(|_| Change::Returned)
    }

    fn leave(&mut self, with: &mut With<'_>) {
        let mut last = Line::from_format(format_args!("{} ", self.base.short()));
        // The spaces are only for who reads it.
        let digits = self.base.text(self.value);
        digits.as_str().chars().filter(|letter| *letter != ' ').for_each(|digit| _ = last.push(digit));
        let is_new = self.value == 0 && self.base == Base::Decimal;
        keep(with.files, if is_new { "" } else { last.as_str() });
    }
}

const FULL: Card = last_card!("DEC 18446744073709551615");
/// From the 7, whichever way the device is held.
const EQUALS_KEY: &[Step] = &[Step::Press(Button::Up), Step::Press(Button::Left), Step::Press(Button::Ok)];
