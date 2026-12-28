// SPDX-License-Identifier: GPL-3.0-only

//! Works a formula out, with the order that schools teach: brackets, powers from the right, the sign, then × and ÷, then
//! + and −. It goes through it once, with two stacks, so no formula takes more memory than another.

use oxiflipper_design::Line;
use oxiflipper_keypad::{are_whole, read_number, sum};

use crate::{
    formula::{Formula, MOST, Operator, Token},
    function::Function,
};

/// Why there is no number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// Something is still to come.
    Unfinished,
    DividedByZero,
    TooLarge,
    /// So small that only zero would be left of it, and it is not zero.
    AlmostZero,
    /// As the root of −1.
    NoAnswer,
}

/// What waits for the value after it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Waiting {
    Operator(Operator),
    /// The sign of what comes.
    Negative,
    Open,
    First(Function),
    Second(Function),
}

struct Stack<T> {
    items: [T; MOST],
    count: usize,
}

impl<T: Copy> Stack<T> {
    const fn new(filler: T) -> Self {
        Self { items: [filler; MOST], count: 0 }
    }

    fn push(&mut self, item: T) -> Result<(), Trouble> {
        // There are never more of them than there are tokens.
        *self.items.get_mut(self.count).ok_or(Trouble::Unfinished)? = item;
        self.count += 1;
        Ok(())
    }

    fn top(&self) -> Option<T> {
        self.items[..self.count].last().copied()
    }

    fn pop(&mut self) -> Result<T, Trouble> {
        let item = self.top().ok_or(Trouble::Unfinished)?;
        self.count -= 1;
        Ok(item)
    }
}

const fn rank(operator: Operator) -> u8 {
    match operator {
        Operator::Plus | Operator::Minus => 1,
        Operator::Times | Operator::Over | Operator::Rest => 2,
        Operator::Power => 4,
    }
}

impl Waiting {
    /// Brackets wait for their end, whatever comes.
    const fn rank(self) -> u8 {
        match self {
            Self::Operator(operator) => rank(operator),
            Self::Negative => 3,
            Self::Open | Self::First(_) | Self::Second(_) => 0,
        }
    }
}

/// `answer` is what "Ans" stands for. A bracket that is still open closes at the end.
pub fn work_out(formula: &Formula, answer: f64) -> Result<f64, Trouble> {
    if !formula.ends_value() {
        return Err(Trouble::Unfinished);
    }
    let (mut values, mut waiting) = (Stack::new(0.0), Stack::new(Waiting::Open));
    let mut number = Line::default();
    let mut is_value_next = true;
    let mut tokens = formula.tokens().iter().peekable();
    while let Some(token) = tokens.next() {
        match *token {
            Token::Digit(_) | Token::Point => {
                token.face().chars().for_each(|letter| _ = number.push(letter));
                if !matches!(tokens.peek(), Some(Token::Digit(_) | Token::Point)) {
                    values.push(read_number(number.as_str()).ok_or(Trouble::Unfinished)?)?;
                    (number, is_value_next) = (Line::default(), false);
                }
            }
            Token::Pi | Token::E | Token::Answer => {
                values.push(match token {
                    Token::Pi => core::f64::consts::PI,
                    Token::E => core::f64::consts::E,
                    _ => answer,
                })?;
                is_value_next = false;
            }
            Token::Operator(Operator::Minus) if is_value_next => waiting.push(Waiting::Negative)?,
            Token::Operator(operator) => {
                // Of two powers the one on the right comes first.
                let least = rank(operator) + u8::from(operator == Operator::Power);
                settle(&mut values, &mut waiting, least)?;
                waiting.push(Waiting::Operator(operator))?;
                is_value_next = true;
            }
            Token::Open => waiting.push(Waiting::Open)?,
            Token::Function(function) => waiting.push(Waiting::First(function))?,
            Token::Comma => {
                settle(&mut values, &mut waiting, 1)?;
                let Waiting::First(function) = waiting.pop()? else { return Err(Trouble::Unfinished) };
                waiting.push(Waiting::Second(function))?;
                is_value_next = true;
            }
            Token::Close => close(&mut values, &mut waiting)?,
        }
    }
    while waiting.top().is_some() {
        close(&mut values, &mut waiting)?;
    }
    values.pop()
}

/// Does all that waits and comes before an operator of this rank.
fn settle(values: &mut Stack<f64>, waiting: &mut Stack<Waiting>, least: u8) -> Result<(), Trouble> {
    while let Some(top) = waiting.top().filter(|top| top.rank() >= least.max(1)) {
        waiting.pop()?;
        let second = values.pop()?;
        let value = match top {
            Waiting::Operator(operator) => checked(operate(operator, values.pop()?, second)?)?,
            _ => -second,
        };
        values.push(value)?;
    }
    Ok(())
}

/// The end of a bracket, or of the formula.
fn close(values: &mut Stack<f64>, waiting: &mut Stack<Waiting>) -> Result<(), Trouble> {
    settle(values, waiting, 1)?;
    if waiting.top().is_none() {
        return Ok(());
    }
    let last = values.pop()?;
    let value = match waiting.pop()? {
        Waiting::First(function) if function.takes_two() => return Err(Trouble::Unfinished),
        Waiting::First(function) => checked(function.of(last, 0.0)?)?,
        Waiting::Second(function) => checked(function.of(values.pop()?, last)?)?,
        _ => last,
    };
    values.push(value)
}

fn checked(value: f64) -> Result<f64, Trouble> {
    match value {
        _ if value.is_nan() => Err(Trouble::NoAnswer),
        _ if value.is_infinite() => Err(Trouble::TooLarge),
        _ => Ok(value),
    }
}

fn operate(operator: Operator, a: f64, b: f64) -> Result<f64, Trouble> {
    let divides = matches!(operator, Operator::Over | Operator::Rest) || operator == Operator::Power && a == 0.0;
    if divides && (b == 0.0 && operator != Operator::Power || b < 0.0 && operator == Operator::Power) {
        return Err(Trouble::DividedByZero);
    }
    let value = match operator {
        Operator::Plus => sum(a, b),
        Operator::Minus => sum(a, -b),
        Operator::Times => a * b,
        Operator::Over => a / b,
        Operator::Rest => rest(a, b),
        Operator::Power => libm::pow(a, b),
    };
    let can_be_zero = match operator {
        Operator::Plus | Operator::Minus | Operator::Rest => true,
        Operator::Times => a == 0.0 || b == 0.0,
        Operator::Over | Operator::Power => a == 0.0,
    };
    if value == 0.0 && !can_be_zero { Err(Trouble::AlmostZero) } else { Ok(value) }
}

/// With the sign of `a`. For the same reason 0.3 mod 0.1 is 0, and not a little less than 0.1.
fn rest(a: f64, b: f64) -> f64 {
    let rest = libm::fmod(a, b);
    let (least, size) = (5e-16 * a.abs(), rest.abs());
    // Where it is nearly as much as `b`, it says nothing.
    let has_last_digit = !are_whole([a, b]) && least < 1e-3 * b.abs();
    if has_last_digit && (size < least || b.abs() - size < least) { 0.0 } else { rest }
}
