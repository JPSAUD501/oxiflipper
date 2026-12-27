// SPDX-License-Identifier: GPL-3.0-only

//! A calculator. The formula is there as a whole, with what it comes to so far under it, and "=" makes that the answer
//! to go on from.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
pub mod formula;
pub mod function;
mod icon;
mod words;
pub mod work;

use oxiflipper_design::{Action, Canvas, Content, Detail, Key as Button, Line, List, Row, Touch, View, leap};
use oxiflipper_keypad::{
    CLEAR, Cap, ERASE, Keypad, Layout, Look, Number, Pad, Pressed, exact_text, keep, kept, last_card, read_number,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With};

use draw::{Under, draw};
use formula::{Formula, Operator, Refusal, Token};
use function::Function;
use words::WORDS;
use work::{Trouble, work_out};

pub struct Calculator {
    formula: Formula,
    /// What "Ans" is in the formula.
    before: f64,
    /// What "=" gave for the formula, until it changes.
    answer: Option<f64>,
    note: Option<Note>,
    keypad: Keypad<Key>,
    /// Which one is selected, while the list of functions is there.
    list: Option<usize>,
    /// Where the list was left.
    listed: usize,
}

/// What the last key was answered with. It goes away with the next one.
enum Note {
    Refused(Refusal),
    Failed(Trouble),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Token(Token),
    Functions,
    Erase,
    Clear,
    Equals,
}

const fn digit(digit: u8) -> Cap<Key> {
    token(Token::Digit(digit))
}

const fn operator(operator: Operator, face: &'static str) -> Cap<Key> {
    Cap::new(Key::Token(Token::Operator(operator)), face)
}

const fn token(token: Token) -> Cap<Key> {
    Cap::new(Key::Token(token), token.face())
}

const PLUS: Cap<Key> = operator(Operator::Plus, "+");
const MINUS: Cap<Key> = operator(Operator::Minus, "−");
const TIMES: Cap<Key> = operator(Operator::Times, "×");
const OVER: Cap<Key> = operator(Operator::Over, "÷");
/// As in Momentum. What it does is there to be read as soon as it is pressed.
const REST: Cap<Key> = operator(Operator::Rest, "%");
const POWER: Cap<Key> = operator(Operator::Power, "^");
const COMMA: Cap<Key> = Cap::new(Key::Token(Token::Comma), ",");
const FUNCTIONS: Cap<Key> = Cap::new(Key::Functions, "fx");
const BACKWARDS: Cap<Key> = Cap::new(Key::Erase, ERASE);
const ALL_CLEAR: Cap<Key> = Cap::new(Key::Clear, CLEAR);
const EQUALS: Cap<Key> = Cap::new(Key::Equals, "=");

const PAD: Pad<Key> = Pad {
    wide: Layout {
        columns: 6,
        rows: &[
            &[digit(7), digit(8), digit(9), OVER, BACKWARDS, ALL_CLEAR],
            &[digit(4), digit(5), digit(6), TIMES, token(Token::Open), token(Token::Close)],
            &[digit(1), digit(2), digit(3), MINUS, POWER, REST],
            &[digit(0), token(Token::Point), COMMA, PLUS, FUNCTIONS, EQUALS],
        ],
    },
    tall: Layout {
        columns: 4,
        rows: &[
            &[POWER, REST, COMMA, ALL_CLEAR],
            &[token(Token::Open), token(Token::Close), BACKWARDS, OVER],
            &[digit(7), digit(8), digit(9), TIMES],
            &[digit(4), digit(5), digit(6), MINUS],
            &[digit(1), digit(2), digit(3), PLUS],
            &[digit(0), token(Token::Point), FUNCTIONS, EQUALS],
        ],
    },
};

/// What the list of functions has, in its order.
const LISTED: usize = Function::ALL.len() + 3;

const fn listed(at: usize) -> Token {
    match at {
        0 => Token::Function(Function::Sqrt),
        1 => Token::Pi,
        2 => Token::E,
        3 => Token::Answer,
        _ => Token::Function(Function::ALL[at - 3]),
    }
}

impl Calculator {
    const fn new() -> Self {
        Self {
            formula: Formula::EMPTY,
            before: 0.0,
            answer: None,
            note: None,
            keypad: Keypad::new(Key::Token(Token::Digit(5))),
            list: None,
            listed: 0,
        }
    }

    fn put(&mut self, token: Token) {
        let (mut formula, before) = match self.answer {
            // An operator goes on from the answer. Anything else begins again.
            Some(answer) if matches!(token, Token::Operator(_)) => (Formula::ANSWER, answer),
            Some(answer) => (Formula::EMPTY, answer),
            None => (self.formula.clone(), self.before),
        };
        match formula.put(token) {
            Ok(()) => (self.formula, self.before, self.answer) = (formula, before, None),
            Err(refusal) => self.note = Some(Note::Refused(refusal)),
        }
    }

    fn press(&mut self, key: Key) -> Change {
        self.note = None;
        match key {
            Key::Token(token) => self.put(token),
            Key::Erase => {
                self.formula.erase();
                self.answer = None;
            }
            Key::Clear => {
                self.before = self.answer.unwrap_or(self.before);
                (self.formula, self.answer) = (Formula::EMPTY, None);
            }
            Key::Equals if self.formula.is_empty() || self.answer.is_some() => {}
            Key::Equals => match work_out(&self.formula, self.before) {
                Ok(answer) => self.answer = Some(answer),
                Err(trouble) => self.note = Some(Note::Failed(trouble)),
            },
            Key::Functions => {
                self.list = Some(self.listed);
                return Change::Opened;
            }
        }
        Change::Moved
    }

    fn under(&self, language: Language) -> Under {
        let words = WORDS.of(language);
        let number = |value: f64| Number::new(value);
        match (&self.note, self.answer) {
            (Some(Note::Refused(refusal)), _) => Under::Words(words.refusal(*refusal)),
            (Some(Note::Failed(trouble)), _) => Under::Words(words.trouble(*trouble)),
            (None, Some(answer)) => number(answer).map_or(Under::Nothing, Under::Answer),
            // While it is typed, nobody has to hear that there is more to come.
            (None, None) if self.formula.is_worked_out() => {
                let so_far = work_out(&self.formula, self.before).ok().and_then(number);
                so_far.map_or(Under::Nothing, Under::SoFar)
            }
            (None, None) => Under::Nothing,
        }
    }

    /// The marks of a number and between two of them are those of the language.
    fn look(key: Key, language: Language) -> Look {
        match key {
            Key::Token(token @ (Token::Point | Token::Comma)) => Look::Says(token.shown(language).trim_end()),
            _ => Look::Plain,
        }
    }

    fn show_list(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let token = listed(at);
            let name = token.face().trim_end_matches('(');
            // The letters of the design system have no π.
            let name = if token == Token::Pi { "pi" } else { name };
            show(Row::new(name, Action::press(words.insert)).detail(Detail::Text(words.about(token).into())));
        };
        let list = List { count: LISTED, selected, row: &row, empty: None };
        show(&View::new(words.functions, Content::List(list)));
    }

    /// The answer before this one, and the formula. Nothing when there is neither.
    fn written(&self) -> Line {
        let formula = self.formula.written();
        if self.formula.is_empty() && self.before == 0.0 {
            return formula;
        }
        Line::from_format(format_args!("{} {}", exact_text(self.before).as_str(), formula.as_str()))
    }

    fn read(text: &str) -> Option<Self> {
        let (before, formula) = text.split_once(' ').unwrap_or((text, ""));
        let before = read_number(before).filter(|before| before.is_finite())?;
        Some(Self { formula: Formula::read(formula)?, before, ..Self::new() })
    }
}

impl App for Calculator {
    const ABOUT: About = About {
        id: "calculator",
        name: Both { english: "Calculator", portuguese: "Calculadora" },
        purpose: Both { english: "Works out a formula", portuguese: "Resolve uma conta" },
        group: Group::Tools,
        folder: "calculator",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/calculator",
            authors: "n-o-T-I-n-s-a-n-e, Lewis Van Winkle",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "a formula, and what it comes to so far", card: FORMULA, steps: &[] },
        Scene { name: "its answer", card: FORMULA, steps: EQUALS_KEY },
        Scene { name: "a formula that goes on from an answer", card: ANSWER, steps: &[] },
        Scene { name: "an answer that goes on", card: THIRD, steps: EQUALS_KEY },
        Scene { name: "divided by zero", card: ZERO, steps: EQUALS_KEY },
        Scene { name: "too large", card: LARGE, steps: EQUALS_KEY },
        Scene { name: "no answer", card: ROOT, steps: EQUALS_KEY },
        Scene { name: "a key that has nothing to do here", card: Card::Out, steps: &[UP, RIGHT, RIGHT, OK] },
        Scene { name: "as long as it gets", card: LONGEST, steps: &[OK] },
        Scene { name: "functions", card: Card::Out, steps: FUNCTIONS_KEY },
        Scene { name: "the last function", card: Card::Out, steps: LAST_FUNCTION },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self::read(kept(with.files).as_str()).unwrap_or(Self::new())
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        if let Some(selected) = self.list {
            return self.show_list(selected, language, show);
        }
        let under = self.under(language);
        let look = |key| Self::look(key, language);
        let selected = if let Look::Says(face) = look(self.keypad.at) { face } else { PAD.face(self.keypad.at) };
        let mut title = Line::from_format(format_args!(
            "{} [{selected}] {}",
            WORDS.of(language).title,
            under.text(i32::MAX, false, language).as_str()
        ));
        // Last, because it may be longer than there is room for.
        title.push(':');
        let letters = self.formula.tokens().iter().flat_map(|token| token.shown(language).chars());
        letters.for_each(|letter| _ = title.push(letter));
        let picture = |canvas: &mut Canvas<'_>| {
            let room = self.keypad.draw(canvas, &PAD, &look);
            draw(&mut canvas.part(room), self.formula.tokens(), &under, language);
        };
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(selected) = &mut self.list {
            if !is_ok {
                let next = leap(*selected, LISTED, touch);
                return if core::mem::replace(selected, next) == next { Change::Stay } else { Change::Moved };
            }
            let selected = *selected;
            (self.list, self.listed) = (None, selected);
            self.put(listed(selected));
            return Change::Returned;
        }
        match self.keypad.touch(&PAD, with.turn, touch, &|_| Look::Plain) {
            Pressed::Key(key) => self.press(key),
            Pressed::Moved => Change::Moved,
            Pressed::Nothing => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.listed = self.list.take()?;
        Some(Change::Returned)
    }

    fn leave(&mut self, with: &mut With<'_>) {
        if let Some(answer) = self.answer {
            // The answer is where the next time begins.
            (self.formula, self.before) = (Formula::ANSWER, answer);
        }
        keep(with.files, self.written().as_str());
    }
}

const FORMULA: Card = last_card!("0e0 (12.5+7)*3");
const ANSWER: Card = last_card!("3.3333333333333335e-1 Ans*3+sqrt(2)");
const THIRD: Card = last_card!("0e0 -1/3");
const ZERO: Card = last_card!("0e0 12.5/0");
const LARGE: Card = last_card!("0e0 99^999");
const ROOT: Card = last_card!("0e0 sqrt(-1)");
const LONGEST: Card = last_card!("0e0 sqrt(12345678.12345678)+atan2(1,2)*12345678901234");

const OK: Step = Step::Press(Button::Ok);
const UP: Step = Step::Press(Button::Up);
const DOWN: Step = Step::Press(Button::Down);
const LEFT: Step = Step::Press(Button::Left);
const RIGHT: Step = Step::Press(Button::Right);

/// From the 5, whichever way the device is held.
const EQUALS_KEY: &[Step] = &[DOWN, DOWN, LEFT, LEFT, OK];
const FUNCTIONS_KEY: &[Step] = &[DOWN, DOWN, LEFT, LEFT, LEFT, OK];
const LAST_FUNCTION: &[Step] = &[DOWN, DOWN, LEFT, LEFT, LEFT, OK, UP];
