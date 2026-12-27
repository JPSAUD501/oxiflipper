// SPDX-License-Identifier: GPL-3.0-only

//! A formula, as the keys give it. What would make no sense is refused as it is typed, so all that can be wrong at the
//! end is that something is still to come.

use oxiflipper_design::Line;
use oxiflipper_kit::Language;

use crate::function::Function;

/// Twice what Momentum's app takes. A function is one.
pub const MOST: usize = 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operator {
    Plus,
    Minus,
    Times,
    Over,
    /// What is left of a division.
    Rest,
    Power,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Token {
    Digit(u8),
    Point,
    Operator(Operator),
    Open,
    Close,
    Comma,
    /// With its bracket.
    Function(Function),
    Pi,
    E,
    /// The answer before this one, with all of its digits.
    Answer,
}

/// Why a key did nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    NotHere,
    Full,
}

#[derive(Clone, Eq, Debug)]
pub struct Formula {
    /// What is after `count` was erased, and counts for nothing.
    tokens: [Token; MOST],
    count: usize,
}

impl PartialEq for Formula {
    fn eq(&self, other: &Self) -> bool {
        self.tokens() == other.tokens()
    }
}

impl Token {
    /// As the person sees it.
    pub const fn face(self) -> &'static str {
        const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
        match self {
            Self::Digit(digit) => DIGITS[digit as usize % 10],
            Self::Point => ".",
            Self::Operator(Operator::Plus) => "+",
            Self::Operator(Operator::Minus) => "−",
            Self::Operator(Operator::Times) => "×",
            Self::Operator(Operator::Over) => "÷",
            // "%" would be a hundredth to most people.
            Self::Operator(Operator::Rest) => " mod ",
            Self::Operator(Operator::Power) => "^",
            Self::Open => "(",
            Self::Close => ")",
            Self::Comma => ", ",
            Self::Function(function) => function.with_bracket(),
            Self::Pi => "π",
            Self::E => "e",
            Self::Answer => "Ans",
        }
    }

    /// As a person reads it. In Portuguese the comma is of the number, so another sign stands between two of them.
    pub const fn shown(self, language: Language) -> &'static str {
        match (self, language) {
            (Self::Point, Language::Portuguese) => ",",
            (Self::Comma, Language::Portuguese) => "; ",
            _ => self.face(),
        }
    }

    /// Whether a value ends with it.
    const fn ends_value(self) -> bool {
        matches!(self, Self::Digit(_) | Self::Point | Self::Close | Self::Pi | Self::E | Self::Answer)
    }
}

impl Formula {
    pub const EMPTY: Self = Self { tokens: [Token::Answer; MOST], count: 0 };
    /// Only the answer, to go on from.
    pub const ANSWER: Self = Self { count: 1, ..Self::EMPTY };

    pub fn tokens(&self) -> &[Token] {
        &self.tokens[..self.count]
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Whether there is more to work out than a single number.
    pub fn is_worked_out(&self) -> bool {
        self.tokens().iter().any(|token| !matches!(token, Token::Digit(_) | Token::Point))
    }

    /// Whether a value is whole here.
    pub fn ends_value(&self) -> bool {
        self.tokens().last().is_some_and(|last| last.ends_value())
    }

    /// The bracket that is open here, with the function it is of, and whether that one has its comma already.
    fn open(&self) -> Option<(Token, bool)> {
        let (mut closed, mut has_comma) = (0, false);
        for token in self.tokens().iter().rev() {
            match token {
                Token::Close => closed += 1,
                Token::Open | Token::Function(_) if closed > 0 => closed -= 1,
                Token::Open | Token::Function(_) => return Some((*token, has_comma)),
                Token::Comma if closed == 0 => has_comma = true,
                _ => {}
            }
        }
        None
    }

    fn has_point(&self) -> bool {
        let number = self.tokens().iter().rev().take_while(|token| matches!(token, Token::Digit(_) | Token::Point));
        number.into_iter().any(|token| *token == Token::Point)
    }

    /// Two values side by side are multiplied, and the sign for it is there to be seen: in 6 ÷ 2(1 + 2) nobody could
    /// tell what comes first.
    pub fn put(&mut self, token: Token) -> Result<(), Refusal> {
        const TIMES: Token = Token::Operator(Operator::Times);
        let last = self.tokens().last().copied();
        let is_after_value = self.ends_value();
        let is_after_number = matches!(last, Some(Token::Digit(_) | Token::Point));
        match token {
            Token::Digit(_) if is_after_value && !is_after_number => self.push(&[TIMES, token]),
            Token::Digit(_) => self.push(&[token]),
            Token::Point if is_after_number && self.has_point() => Err(Refusal::NotHere),
            Token::Point if is_after_number => self.push(&[token]),
            Token::Point if is_after_value => self.push(&[TIMES, Token::Digit(0), token]),
            Token::Point => self.push(&[Token::Digit(0), token]),
            Token::Open | Token::Function(_) | Token::Pi | Token::E | Token::Answer => {
                if is_after_value {
                    self.push(&[TIMES, token])
                } else {
                    self.push(&[token])
                }
            }
            Token::Comma | Token::Close => {
                let takes_comma = |token: Token| matches!(token, Token::Function(function) if function.takes_two());
                let fits = self.open().is_some_and(|(open, has_comma)| {
                    if token == Token::Comma { takes_comma(open) && !has_comma } else { takes_comma(open) == has_comma }
                });
                if fits && is_after_value { self.push(&[token]) } else { Err(Refusal::NotHere) }
            }
            // It may also be the sign of what comes.
            Token::Operator(Operator::Minus) => self.push(&[token]),
            Token::Operator(_) => {
                // Another one takes the place of the last.
                let is_value = |token: &Token| !matches!(token, Token::Operator(_));
                let count = self.tokens().iter().rposition(is_value).map_or(0, |at| at + 1);
                if !self.tokens[..count].last().is_some_and(|last| last.ends_value()) {
                    return Err(Refusal::NotHere);
                }
                let before = core::mem::replace(&mut self.count, count);
                self.push(&[token]).inspect_err(|_| self.count = before)
            }
        }
    }

    fn push(&mut self, tokens: &[Token]) -> Result<(), Refusal> {
        let room = self.tokens.get_mut(self.count..self.count + tokens.len()).ok_or(Refusal::Full)?;
        room.copy_from_slice(tokens);
        self.count += tokens.len();
        Ok(())
    }

    pub const fn erase(&mut self) {
        self.count = self.count.saturating_sub(1);
    }

    /// For a file, in letters that any editor has.
    pub fn written(&self) -> Line {
        let mut line = Line::default();
        for token in self.tokens() {
            plain(*token).chars().for_each(|letter| _ = line.push(letter));
        }
        line
    }

    /// What [`Formula::written`] gave. None when it is not whole, or not one that the keys can give.
    pub fn read(mut text: &str) -> Option<Self> {
        let mut formula = Self::EMPTY;
        while !text.is_empty() {
            let (token, rest) = every().find_map(|token| text.strip_prefix(plain(token)).map(|rest| (token, rest)))?;
            formula.put(token).ok()?;
            text = rest;
        }
        Some(formula)
    }
}

/// What there is, with the names before the letters that they begin with.
fn every() -> impl Iterator<Item = Token> {
    use Operator::{Minus, Over, Plus, Power, Rest, Times};
    let functions = Function::ALL.into_iter().map(Token::Function);
    let others = [Token::Pi, Token::E, Token::Answer, Token::Point, Token::Open, Token::Close, Token::Comma];
    let operators = [Plus, Minus, Times, Over, Rest, Power].map(Token::Operator);
    functions.chain(others).chain(operators).chain((0..10).map(Token::Digit))
}

const fn plain(token: Token) -> &'static str {
    match token {
        Token::Operator(Operator::Minus) => "-",
        Token::Operator(Operator::Times) => "*",
        Token::Operator(Operator::Over) => "/",
        Token::Operator(Operator::Rest) => "%",
        Token::Comma => ",",
        Token::Pi => "pi",
        _ => token.face(),
    }
}
