// SPDX-License-Identifier: GPL-3.0-only

//! Turns the tokens of a file into code, one token at a time.
//!
//! What a token means depends on the [`State`], and on the constructs that are still open. Those are [`Context`]s on the
//! stack of the script, one word each, and not on the stack of the firmware. One token can close them all, so there are
//! never more than [`MOST_OPEN`]. What it writes for each one fits in the words that the construct had on the stack, so a
//! byte needs [little room](NEEDED) whatever it closes, and never collects.

use crate::code::{Count, NOWHERE, Step, Writer, known_name};
use crate::fault::{Fault, Raised};
use crate::lexer::{Keyword, Lexed, Lexer, Mark, Token};
use crate::machine::STEP;
use crate::memory::{Memory, WORD};
use crate::value::Value;
use crate::word::Word;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
#[repr(u8)]
enum Open {
    File,
    /// `{`. `small`: it has a scope of its own.
    Block,
    /// Up to its `}`. `at`: the end to fill in. `small`: [`IS_STATEMENT`] and [`IS_INNER`]. Below: its name, and the loop
    /// around it.
    Function,
    /// `if`, up to the `else`. `at`: where to go without it.
    If,
    /// `at`: the end to fill in.
    Else,
    /// The body of a loop. `at`: where to go again. `small`: there is a walk below its scope. Below: the loop around it.
    Loop,
    /// The first part of a `for`.
    ForInit,

    // From here on, what holds an expression.
    Statement,
    /// `at`: the name.
    Let,
    Return,
    Group,
    /// `small`: the arguments so far.
    Call,
    Index,
    List,
    /// `at`: the name.
    Field,
    IfHead,
    /// `at`: the start of the test.
    WhileHead,
    ForTest,
    /// `at`: the start of the test. Below: the jump over the step, and the one out of the loop.
    ForStep,
    /// `at`: the name of the key. `small`: it is a new one.
    WalkHead,
    /// Between `?` and `:`. `at`: where to go for the other one.
    Choice,

    // From here on, what an expression is made of.
    /// After `:`. `at`: the end to fill in.
    Otherwise,
    /// `at`: the name. `small`: the step before writing, and in the two bits above it the [`Place`].
    Assign,
    /// `small`: the step.
    Binary,
    /// `&&` and `||`. `at`: the end to fill in. `small`: the level.
    Both,
    /// `small`: the step.
    Unary,
    /// `small`: whether down.
    Count,
}

const OPEN: [Open; 27] = [
    Open::File,
    Open::Block,
    Open::Function,
    Open::If,
    Open::Else,
    Open::Loop,
    Open::ForInit,
    Open::Statement,
    Open::Let,
    Open::Return,
    Open::Group,
    Open::Call,
    Open::Index,
    Open::List,
    Open::Field,
    Open::IfHead,
    Open::WhileHead,
    Open::ForTest,
    Open::ForStep,
    Open::WalkHead,
    Open::Choice,
    Open::Otherwise,
    Open::Assign,
    Open::Binary,
    Open::Both,
    Open::Unary,
    Open::Count,
];

const IS_STATEMENT: u8 = 1;
/// The function is inside another one.
const IS_INNER: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Context {
    open: Open,
    small: u8,
    at: u16,
}

impl Context {
    fn new(open: Open, small: u8, at: u16) -> Self {
        Self { open, small, at }
    }

    fn to_value(self) -> Value {
        Value::int((self.open as i32) << 24 | (self.small as i32) << 16 | self.at as i32)
    }

    fn from_value(value: Value) -> Self {
        let bits = value.as_int().unwrap_or(0);
        let open = OPEN.get((bits >> 24) as usize).copied().unwrap_or(Open::File);
        Self { open, small: (bits >> 16) as u8, at: bits as u16 }
    }
}

/// What the last operand is. A place is read only when the next token shows that it is not written or called.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// A value, on the stack.
    Value,
    Name(u16),
    /// A field of the object on the stack.
    Field(u16),
    /// The object and the key are on the stack.
    Index,
}

#[derive(Clone, Copy, Debug)]
enum State {
    Statement,
    AfterIf,
    Operand,
    /// The same, or the end of a list.
    OperandOrClose,
    Operator,
    /// After a dot.
    Member,
    Key,
    Colon(u16),
    LetName,
    /// A name that is declared for sure, or only if the next token shows it.
    Let {
        name: u16,
        sure: bool,
    },
    /// After `return`.
    Return,
    /// After `break` and `continue`.
    Semicolon,
    OpenHead,
    OpenFor,
    ForStart,
    ForLet,
    ForName {
        name: u16,
        is_new: bool,
    },
    ForTest,
    ForStep,
    FunctionName {
        is_statement: bool,
    },
    OpenParams,
    Param,
    AfterParam,
    OpenBody,
    End,
}

/// How many words the constructs that are open can take.
const MOST_OPEN: usize = 1024;
/// How many jumps go to the end of a loop by themselves. The token that ends the loop fills them all in.
const MOST_BREAKS: u8 = 255;

/// The words that a byte needs at most, for what it opens and writes. A `break` also writes a byte for each scope that it
/// leaves.
const NEEDED: usize = 32;

/// What the parser does with a byte and with a token takes, in the measure of [`Memory::add_work`].
const BYTE: u32 = 3;
const TOKEN: usize = 8;

/// Where `break` and `continue` go.
#[derive(Clone, Copy)]
struct Loop {
    /// The chain of jumps to the end, and how many `break` are in it. The ones after them jump to the last of those.
    breaks: u16,
    count: u8,
    /// Where `continue` goes, or nowhere outside of a loop.
    next: u16,
    /// The scopes that were entered since.
    scopes: u8,
}

const NO_LOOP: Loop = Loop { breaks: NOWHERE, count: 0, next: NOWHERE, scopes: 0 };

/// Whether the token is used up, or has a meaning in the next state too.
#[derive(PartialEq, Eq)]
enum Next {
    Done,
    Again,
}

/// The bytes of the file that an error shows.
const NEAR: usize = 10;

pub(crate) struct Parser {
    lexer: Lexer,
    writer: Writer,
    state: State,
    place: Place,
    current: Loop,
    in_function: bool,
    /// The line that is read, the one where the token started, and the one of the token before.
    line: u32,
    token_line: u32,
    before: u32,
    broken: Option<Fault>,
    near: [u8; NEAR],
    near_length: u8,
    /// The stack below the parser.
    floor: usize,
}

/// How strong a step holds its two sides.
fn level(step: Step) -> u8 {
    match step {
        Step::Multiply | Step::Divide | Step::Remainder => 10,
        Step::Add | Step::Subtract => 9,
        Step::ShiftLeft | Step::ShiftRight | Step::ShiftRightZero => 8,
        Step::Less | Step::LessEqual | Step::Greater | Step::GreaterEqual => 7,
        Step::Equal | Step::NotEqual | Step::LooseEqual | Step::LooseNotEqual => 6,
        Step::BitAnd => 5,
        Step::BitXor => 4,
        _ => 3,
    }
}

const AND: u8 = 2;
const OR: u8 = 1;

impl Parser {
    /// Starts a file, in the unit that the memory has in use.
    pub fn new(memory: &mut Memory, file: &[u8]) -> Result<Self, Raised> {
        let floor = memory.depth;
        let mut parser = Self {
            lexer: Lexer::new(),
            writer: Writer::new(memory, file)?,
            state: State::Statement,
            place: Place::Value,
            current: NO_LOOP,
            in_function: false,
            line: 1,
            token_line: 1,
            before: 1,
            broken: None,
            near: [0; NEAR],
            near_length: 0,
            floor,
        };
        parser.open(memory, Open::File, 0, 0)?;
        Ok(parser)
    }

    fn put_near(&mut self, byte: u8) {
        if let Some(place) = self.near.get_mut(self.near_length as usize) {
            *place = byte;
            self.near_length += 1;
        }
    }

    pub fn near(&self) -> &[u8] {
        self.near.get(..self.near_length as usize).unwrap_or_default()
    }

    /// The line of the token that was wrong.
    pub fn wrong_line(&self) -> u32 {
        self.token_line
    }

    /// Reads bytes for as long as so many steps take, and says how many.
    pub fn read(&mut self, memory: &mut Memory, bytes: &[u8], steps: u32) -> usize {
        let mut left = steps.saturating_mul(STEP);
        let mut index = 0;
        while let Some(&byte) = bytes.get(index) {
            if left == 0 {
                return index;
            }
            if self.broken.is_some() && self.near_length as usize == NEAR {
                break;
            }
            memory.begin();
            // When there was no room, the byte is for the next turn, if there is time for one.
            if self.has_room(memory) {
                self.read_one(memory, byte);
                index += 1;
            }
            left = left.saturating_sub(BYTE.saturating_add(memory.work()));
        }
        bytes.len()
    }

    /// Whether there is room for whatever the next byte is. If there was none, there is now, or the file is broken.
    fn has_room(&mut self, memory: &mut Memory) -> bool {
        let needed = NEEDED + self.current.scopes as usize / WORD;
        if self.broken.is_some() || memory.need_code(needed).is_ok() {
            return true;
        }
        if !memory.make_room(0) {
            self.broken = Some(memory.fault());
        }
        false
    }

    fn read_one(&mut self, memory: &mut Memory, byte: u8) {
        if self.broken.is_none()
            && let Err(Raised) = self.read_byte(memory, byte)
        {
            self.broken = Some(memory.fault());
            if self.broken == Some(Fault::Unsupported) {
                // The subject is the word, and nothing after it.
                return;
            }
        }
        if self.broken != Some(Fault::Unsupported) {
            self.put_near(byte);
        }
        self.line += (byte == b'\n' && self.broken.is_none()) as u32;
    }

    fn read_byte(&mut self, memory: &mut Memory, byte: u8) -> Result<(), Raised> {
        loop {
            match self.lexer.read(memory, &mut self.writer, byte)? {
                Lexed::Taken => return Ok(()),
                Lexed::Started => {
                    self.near_length = 0;
                    self.before = self.token_line;
                    self.token_line = self.line;
                    return Ok(());
                }
                Lexed::Finished(token) => return self.take(memory, token),
                Lexed::Before(token) => self.take(memory, token)?,
            }
        }
    }

    /// The file has ended. What is left on the stack is gone.
    pub fn finish(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        memory.begin();
        self.has_room(memory);
        if self.broken.is_none() {
            // Ends the last token.
            let result = self.read_byte(memory, b'\n').and_then(|()| {
                if self.lexer.is_in_text() {
                    return Err(memory.raise(Fault::Syntax));
                }
                self.near_length = 0;
                self.before = self.token_line;
                self.token_line = self.line;
                self.take(memory, Token::End)
            });
            self.broken = result.err().map(|Raised| memory.fault());
        }
        memory.depth = self.floor;
        match self.broken {
            Some(fault) => Err(memory.raise(fault)),
            None => memory.close_code(self.writer.here() as usize),
        }
    }

    // Writing.

    fn emit(&mut self, memory: &mut Memory, step: Step) -> Result<(), Raised> {
        self.writer.step(memory, self.before, step, &[])
    }

    fn emit_half(&mut self, memory: &mut Memory, step: Step, half: u16) -> Result<(), Raised> {
        self.writer.step(memory, self.before, step, &half.to_le_bytes())
    }

    /// A jump whose end is not known yet, which goes on with a chain of others.
    fn jump(&mut self, memory: &mut Memory, step: Step, chain: u16) -> Result<u16, Raised> {
        self.emit_half(memory, step, chain)?;
        Ok(self.writer.here() - 2)
    }

    /// Drops the value of a statement. Outside of functions it may be the one of the file.
    fn discard(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.emit(memory, if self.in_function { Step::Drop } else { Step::Result })
    }

    fn clear(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.in_function { Ok(()) } else { self.emit(memory, Step::Clear) }
    }

    // What is open.

    fn open(&mut self, memory: &mut Memory, open: Open, small: u8, at: u16) -> Result<(), Raised> {
        self.put_open(memory, Context::new(open, small, at).to_value())
    }

    fn put_open(&mut self, memory: &mut Memory, value: Value) -> Result<(), Raised> {
        if memory.depth - self.floor >= MOST_OPEN {
            return Err(memory.raise(Fault::TooLarge));
        }
        memory.need(1)?;
        memory.push(value);
        Ok(())
    }

    fn top(&self, memory: &Memory) -> Context {
        Context::from_value(memory.stack(memory.depth.saturating_sub(1)))
    }

    fn close(&mut self, memory: &mut Memory) -> Context {
        Context::from_value(memory.pop())
    }

    fn save(&mut self, memory: &mut Memory, number: u32) -> Result<(), Raised> {
        self.put_open(memory, Value::int(number as i32))
    }

    fn saved(&mut self, memory: &mut Memory) -> u16 {
        memory.pop().as_int().unwrap_or(0) as u16
    }

    fn save_loop(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.save(memory, self.current.breaks as u32)?;
        self.save(memory, self.current.next as u32)?;
        self.save(memory, self.current.scopes as u32 | (self.current.count as u32) << 8)
    }

    fn restore_loop(&mut self, memory: &mut Memory) {
        [self.current.scopes, self.current.count] = self.saved(memory).to_le_bytes();
        self.current.next = self.saved(memory);
        self.current.breaks = self.saved(memory);
    }

    fn start_loop(
        &mut self,
        memory: &mut Memory,
        breaks: u16,
        next: u16,
        again: u16,
        walks: bool,
    ) -> Result<(), Raised> {
        self.save_loop(memory)?;
        self.open(memory, Open::Loop, walks as u8, again)?;
        self.current = Loop { breaks, count: 0, next, scopes: 0 };
        self.state = State::Statement;
        Ok(())
    }

    /// A statement has ended, and with it everything that was waiting for one.
    fn end_statement(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        loop {
            let context = self.top(memory);
            match context.open {
                Open::If => {
                    self.state = State::AfterIf;
                    return Ok(());
                }
                Open::Else => {
                    self.close(memory);
                    self.writer.land(memory, context.at);
                }
                Open::Loop => {
                    self.close(memory);
                    self.emit_half(memory, Step::Jump, context.at)?;
                    self.writer.land(memory, self.current.breaks);
                    self.emit(memory, Step::Leave)?;
                    if context.small != 0 {
                        self.emit(memory, Step::Drop)?;
                        self.emit(memory, Step::Drop)?;
                    }
                    self.clear(memory)?;
                    self.restore_loop(memory);
                }
                _ => {
                    self.state = State::Statement;
                    return Ok(());
                }
            }
        }
    }

    /// The same for a statement that can stand at the start of a `for`, where it ends with a semicolon.
    fn end_simple(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        let has_semicolon = token == Token::Mark(Mark::Semicolon);
        if self.top(memory).open == Open::ForInit {
            if !has_semicolon {
                return Err(memory.raise(Fault::Syntax));
            }
            self.close(memory);
            self.state = State::ForTest;
        } else {
            self.end_statement(memory)?;
        }
        Ok(if has_semicolon { Next::Done } else { Next::Again })
    }

    // Expressions.

    fn settle(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        match core::mem::replace(&mut self.place, Place::Value) {
            Place::Value => Ok(()),
            Place::Name(name) => match known_name(name) {
                Some(Word::Undefined) => self.emit(memory, Step::Undefined),
                Some(Word::Null) => self.emit(memory, Step::Null),
                Some(Word::True) => self.emit(memory, Step::True),
                Some(Word::False) => self.emit(memory, Step::False),
                _ => self.emit_half(memory, Step::Load, name),
            },
            Place::Field(name) => self.emit_half(memory, Step::Get, name),
            Place::Index => self.emit(memory, Step::Index),
        }
    }

    /// Reads a place that is written afterwards, and says which one it is: the values that stay on the stack, and the
    /// name.
    fn settle_for_change(&mut self, memory: &mut Memory, reads: bool) -> Result<(u8, u16), Raised> {
        let (below, name, step) = match core::mem::replace(&mut self.place, Place::Value) {
            Place::Name(name) if !matches!(known_name(name), Some(word) if word < Word::Empty) => (0, name, Step::Load),
            Place::Field(name) => (1, name, Step::GetKeep),
            Place::Index => (2, 0, Step::IndexKeep),
            _ => return Err(memory.raise(Fault::Syntax)),
        };
        if reads && below == 2 {
            self.emit(memory, step)?;
        } else if reads {
            self.emit_half(memory, step, name)?;
        }
        Ok((below, name))
    }

    fn emit_store(&mut self, memory: &mut Memory, below: u8, name: u16) -> Result<(), Raised> {
        match below {
            0 => self.emit_half(memory, Step::Store, name),
            1 => self.emit_half(memory, Step::Set, name),
            _ => self.emit(memory, Step::SetIndex),
        }
    }

    fn emit_count(&mut self, memory: &mut Memory, down: bool, gives_old: bool) -> Result<(), Raised> {
        let (below, name) = self.settle_for_change(memory, true)?;
        let count = Count { below, down, gives_old };
        self.writer.step(memory, self.before, Step::Count, &[count.to_byte()])?;
        self.emit_store(memory, below, name)?;
        self.emit(memory, Step::Drop)
    }

    fn emit_number(&mut self, memory: &mut Memory, number: f64) -> Result<(), Raised> {
        let whole = number as i64;
        if whole as f64 != number || !Value::fits(whole) {
            self.writer.step(memory, self.before, Step::Float, &number.to_le_bytes())
        } else if let Ok(byte) = u8::try_from(whole) {
            self.writer.step(memory, self.before, Step::Byte, &[byte])
        } else {
            self.writer.step(memory, self.before, Step::Whole, &(whole as i32).to_le_bytes())
        }
    }

    /// Applies what stands before the operand.
    fn end_unary(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        loop {
            let context = self.top(memory);
            match context.open {
                Open::Unary => {
                    self.settle(memory)?;
                    self.emit(memory, Step::from_byte(context.small))?;
                }
                Open::Count => self.emit_count(memory, context.small != 0, false)?,
                _ => return Ok(()),
            }
            self.close(memory);
        }
    }

    /// Applies the steps that hold their sides at least so strong.
    fn end_binary(&mut self, memory: &mut Memory, least: u8) -> Result<(), Raised> {
        self.end_unary(memory)?;
        self.settle(memory)?;
        loop {
            let context = self.top(memory);
            match context.open {
                Open::Binary if level(Step::from_byte(context.small)) >= least => {
                    self.emit(memory, Step::from_byte(context.small))?;
                }
                Open::Both if context.small >= least => self.writer.land(memory, context.at),
                _ => return Ok(()),
            }
            self.close(memory);
        }
    }

    fn end_expression(&mut self, memory: &mut Memory) -> Result<Context, Raised> {
        loop {
            self.end_binary(memory, 0)?;
            let context = self.top(memory);
            match context.open {
                Open::Otherwise => self.writer.land(memory, context.at),
                Open::Assign => {
                    if context.small & 0x3f != 0 {
                        self.emit(memory, Step::from_byte(Step::Multiply as u8 + (context.small & 0x3f) - 1))?;
                    }
                    self.emit_store(memory, context.small >> 6, context.at)?;
                }
                _ => return Ok(context),
            }
            self.close(memory);
        }
    }

    // Tokens.

    fn take(&mut self, memory: &mut Memory, token: Token) -> Result<(), Raised> {
        memory.add_work(TOKEN);
        while self.step(memory, token)? == Next::Again {
            memory.add_work(TOKEN);
        }
        Ok(())
    }

    /// The name that a token is where any word can be one, such as after a dot.
    fn any_name(&mut self, memory: &mut Memory, token: Token) -> Result<u16, Raised> {
        match token {
            Token::Name(name) => Ok(name),
            Token::Keyword(_) => self.writer.name(memory, self.lexer.size),
            _ => Err(memory.raise(Fault::Syntax)),
        }
    }

    fn step(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        match self.state {
            State::Statement => return self.start_statement(memory, token),
            State::AfterIf => {
                let context = self.close(memory);
                if token == Token::Keyword(Keyword::Else) {
                    let end = self.jump(memory, Step::Jump, NOWHERE)?;
                    self.writer.land(memory, context.at);
                    self.open(memory, Open::Else, 0, end)?;
                    self.state = State::Statement;
                } else {
                    self.writer.land(memory, context.at);
                    self.end_statement(memory)?;
                    return Ok(Next::Again);
                }
            }
            State::Operand => return self.start_operand(memory, token),
            State::OperandOrClose => match (token, self.top(memory).open) {
                (Token::Mark(Mark::CloseGroup), Open::Call) => self.end_call(memory)?,
                (Token::Mark(Mark::CloseIndex), Open::List) => {
                    self.close(memory);
                    self.state = State::Operator;
                }
                _ => return self.start_operand(memory, token),
            },
            State::Operator => return self.read_operator(memory, token),
            State::Member => {
                self.place = Place::Field(self.any_name(memory, token)?);
                self.state = State::Operator;
            }
            State::Key => match token {
                Token::Mark(Mark::CloseBrace) => self.state = State::Operator,
                Token::Text(name) => self.state = State::Colon(name),
                _ => self.state = State::Colon(self.any_name(memory, token)?),
            },
            State::Colon(name) => {
                self.expect(memory, token, Mark::Colon)?;
                self.open(memory, Open::Field, 0, name)?;
                self.state = State::Operand;
            }
            State::LetName | State::ForLet => {
                let Token::Name(name) = token else { return Err(memory.raise(Fault::Syntax)) };
                if matches!(known_name(name), Some(word) if word < Word::Empty) {
                    return Err(memory.raise(Fault::Syntax));
                }
                self.state = match self.state {
                    State::ForLet => State::ForName { name, is_new: true },
                    _ => State::Let { name, sure: true },
                };
            }
            State::Let { name, sure } => return self.read_let(memory, token, name, sure),
            State::Return => {
                self.open(memory, Open::Return, 0, 0)?;
                if matches!(token, Token::End | Token::Mark(Mark::Semicolon | Mark::CloseBrace)) {
                    self.place = Place::Value;
                    self.emit(memory, Step::Undefined)?;
                    self.state = State::Operator;
                } else {
                    self.state = State::Operand;
                }
                return Ok(Next::Again);
            }
            State::Semicolon => {
                self.end_statement(memory)?;
                if token != Token::Mark(Mark::Semicolon) {
                    return Ok(Next::Again);
                }
            }
            State::OpenHead => {
                self.expect(memory, token, Mark::OpenGroup)?;
                self.state = State::Operand;
            }
            State::OpenFor => {
                self.expect(memory, token, Mark::OpenGroup)?;
                self.state = State::ForStart;
            }
            State::ForStart => match token {
                Token::Keyword(Keyword::Let) => self.state = State::ForLet,
                Token::Name(name) => self.state = State::ForName { name, is_new: false },
                _ => {
                    self.emit(memory, Step::Enter)?;
                    self.open(memory, Open::ForInit, 0, 0)?;
                    if token == Token::Mark(Mark::Semicolon) {
                        return self.end_simple(memory, token);
                    }
                    self.open(memory, Open::Statement, 0, 0)?;
                    self.state = State::Operand;
                    return Ok(Next::Again);
                }
            },
            State::ForName { name, is_new } => {
                if token == Token::Keyword(Keyword::In) {
                    self.open(memory, Open::WalkHead, is_new as u8, name)?;
                    self.state = State::Operand;
                    return Ok(Next::Done);
                }
                self.emit(memory, Step::Enter)?;
                self.open(memory, Open::ForInit, 0, 0)?;
                if is_new {
                    self.state = State::Let { name, sure: true };
                } else {
                    self.start_with_name(memory, name)?;
                }
                return Ok(Next::Again);
            }
            State::ForTest => {
                let start = self.writer.here();
                if token == Token::Mark(Mark::Semicolon) {
                    self.start_step(memory, NOWHERE, start)?;
                } else {
                    self.open(memory, Open::ForTest, 0, start)?;
                    self.state = State::Operand;
                    return Ok(Next::Again);
                }
            }
            State::ForStep => {
                if token == Token::Mark(Mark::CloseGroup) {
                    self.end_step(memory)?;
                } else {
                    self.state = State::Operand;
                    return Ok(Next::Again);
                }
            }
            State::FunctionName { is_statement } => return self.start_function(memory, token, is_statement),
            State::OpenParams => {
                self.expect(memory, token, Mark::OpenGroup)?;
                self.state = State::Param;
            }
            State::Param => match token {
                Token::Name(name) => {
                    self.emit_half(memory, Step::Param, name)?;
                    self.state = State::AfterParam;
                }
                _ => {
                    self.expect(memory, token, Mark::CloseGroup)?;
                    self.state = State::OpenBody;
                }
            },
            State::AfterParam => {
                if token == Token::Mark(Mark::Comma) {
                    self.state = State::Param;
                } else {
                    self.expect(memory, token, Mark::CloseGroup)?;
                    self.state = State::OpenBody;
                }
            }
            State::OpenBody => {
                self.expect(memory, token, Mark::OpenBrace)?;
                let name = memory.stack(memory.depth.saturating_sub(2)).as_int().unwrap_or(0) as u16;
                if self.top(memory).small & IS_STATEMENT == 0 && name != NOWHERE {
                    // After the arguments, because one of them can have the same name.
                    self.emit_half(memory, Step::Itself, name)?;
                }
                self.state = State::Statement;
            }
            State::End => return Err(memory.raise(Fault::Syntax)),
        }
        Ok(Next::Done)
    }

    fn expect(&self, memory: &Memory, token: Token, mark: Mark) -> Result<(), Raised> {
        if token == Token::Mark(mark) { Ok(()) } else { Err(memory.raise(Fault::Syntax)) }
    }

    fn start_with_name(&mut self, memory: &mut Memory, name: u16) -> Result<(), Raised> {
        self.open(memory, Open::Statement, 0, 0)?;
        self.place = Place::Name(name);
        self.state = State::Operator;
        Ok(())
    }

    fn read_let(&mut self, memory: &mut Memory, token: Token, name: u16, sure: bool) -> Result<Next, Raised> {
        match token {
            Token::Mark(Mark::Assign(None)) => {
                self.emit_half(memory, Step::Declare, name)?;
                self.open(memory, Open::Let, 0, name)?;
                self.state = State::Operand;
                Ok(Next::Done)
            }
            Token::Mark(Mark::Comma) => {
                self.emit_half(memory, Step::Declare, name)?;
                self.state = State::LetName;
                Ok(Next::Done)
            }
            Token::Name(next) => {
                self.emit_half(memory, Step::Declare, name)?;
                self.state = State::Let { name: next, sure: false };
                Ok(Next::Done)
            }
            _ if sure || token == Token::Mark(Mark::Semicolon) => {
                self.emit_half(memory, Step::Declare, name)?;
                self.clear(memory)?;
                self.end_simple(memory, token)
            }
            // It was not a name to declare, but the start of the next statement.
            _ => {
                self.start_with_name(memory, name)?;
                Ok(Next::Again)
            }
        }
    }

    fn start_statement(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        self.before = self.token_line;
        match token {
            Token::Mark(Mark::OpenBrace) => {
                // The body of a loop has the scope of its loop.
                let scoped = self.top(memory).open != Open::Loop;
                if scoped {
                    self.emit(memory, Step::Enter)?;
                    self.current.scopes =
                        self.current.scopes.checked_add(1).ok_or_else(|| memory.raise(Fault::TooLarge))?;
                }
                self.clear(memory)?;
                self.open(memory, Open::Block, scoped as u8, 0)?;
            }
            Token::Mark(Mark::CloseBrace) => {
                let context = self.close(memory);
                match context.open {
                    Open::Block => {
                        if context.small != 0 {
                            self.emit(memory, Step::Leave)?;
                            self.current.scopes = self.current.scopes.saturating_sub(1);
                        }
                        self.end_statement(memory)?;
                    }
                    Open::Function => self.end_function(memory, context)?,
                    _ => return Err(memory.raise(Fault::Syntax)),
                }
            }
            Token::Mark(Mark::Semicolon) => self.end_statement(memory)?,
            Token::End => {
                if self.top(memory).open != Open::File {
                    return Err(memory.raise(Fault::Syntax));
                }
                self.emit(memory, Step::End)?;
                self.state = State::End;
            }
            Token::Keyword(Keyword::Let) => self.state = State::LetName,
            Token::Keyword(Keyword::If) => {
                self.open(memory, Open::IfHead, 0, 0)?;
                self.state = State::OpenHead;
            }
            Token::Keyword(Keyword::While) => {
                self.emit(memory, Step::Enter)?;
                self.open(memory, Open::WhileHead, 0, self.writer.here())?;
                self.state = State::OpenHead;
            }
            Token::Keyword(Keyword::For) => self.state = State::OpenFor,
            Token::Keyword(Keyword::Function) => self.state = State::FunctionName { is_statement: true },
            Token::Keyword(Keyword::Return) => {
                if !self.in_function {
                    self.emit(memory, Step::MisplacedReturn)?;
                }
                self.state = State::Return;
            }
            Token::Keyword(Keyword::Break | Keyword::Continue) => {
                let is_break = token == Token::Keyword(Keyword::Break);
                if self.current.next == NOWHERE {
                    self.emit(memory, if is_break { Step::MisplacedBreak } else { Step::MisplacedContinue })?;
                } else {
                    for _ in 0..self.current.scopes {
                        self.emit(memory, Step::Leave)?;
                    }
                    if is_break && self.current.count == MOST_BREAKS {
                        self.emit_half(memory, Step::Jump, self.current.breaks - 1)?;
                    } else if is_break {
                        self.current.breaks = self.jump(memory, Step::Jump, self.current.breaks)?;
                        self.current.count += 1;
                    } else {
                        self.emit_half(memory, Step::Jump, self.current.next)?;
                    }
                }
                self.state = State::Semicolon;
            }
            _ => {
                self.open(memory, Open::Statement, 0, 0)?;
                self.state = State::Operand;
                return Ok(Next::Again);
            }
        }
        Ok(Next::Done)
    }

    fn start_operand(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        self.place = Place::Value;
        self.state = State::Operator;
        // The line of an operand is its own.
        self.before = self.token_line;
        let unary = match token {
            Token::Name(name) => {
                self.place = Place::Name(name);
                return Ok(Next::Done);
            }
            Token::Text(name) => {
                self.emit_half(memory, Step::Literal, name)?;
                return Ok(Next::Done);
            }
            Token::Number(number) => {
                self.emit_number(memory, number)?;
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::This) => {
                self.emit(memory, Step::This)?;
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::Function) => {
                self.state = State::FunctionName { is_statement: false };
                return Ok(Next::Done);
            }
            Token::Mark(Mark::OpenIndex) => {
                self.emit(memory, Step::Array)?;
                self.open(memory, Open::List, 0, 0)?;
                self.state = State::OperandOrClose;
                return Ok(Next::Done);
            }
            Token::Mark(Mark::OpenBrace) => {
                self.emit(memory, Step::Object)?;
                self.state = State::Key;
                return Ok(Next::Done);
            }
            Token::Mark(Mark::OpenGroup) => {
                self.open(memory, Open::Group, 0, 0)?;
                None
            }
            Token::Mark(Mark::Count { down }) => {
                self.open(memory, Open::Count, down as u8, 0)?;
                None
            }
            // It does nothing to a number, and a script for the Flipper gives it nothing else.
            Token::Mark(Mark::Binary(Step::Add)) => None,
            Token::Mark(Mark::Binary(Step::Subtract)) => Some(Step::Negate),
            Token::Mark(Mark::Not) => Some(Step::Not),
            Token::Mark(Mark::BitNot) => Some(Step::BitNot),
            Token::Keyword(Keyword::Typeof) => Some(Step::Typeof),
            Token::Keyword(Keyword::Void) => Some(Step::Void),
            Token::Keyword(Keyword::Unsupported) => return Err(memory.raise(Fault::Unsupported)),
            _ => return Err(memory.raise(Fault::Syntax)),
        };
        if let Some(step) = unary {
            self.open(memory, Open::Unary, step as u8, 0)?;
        }
        self.state = State::Operand;
        Ok(Next::Done)
    }

    fn read_operator(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        self.state = State::Operand;
        match token {
            Token::Mark(Mark::Dot) => {
                self.settle(memory)?;
                self.state = State::Member;
            }
            Token::Mark(Mark::OpenIndex) => {
                self.settle(memory)?;
                self.open(memory, Open::Index, 0, 0)?;
            }
            Token::Mark(Mark::OpenGroup) => {
                match self.place {
                    Place::Field(name) => self.emit_half(memory, Step::Method, name)?,
                    Place::Index => self.emit(memory, Step::MethodIndex)?,
                    _ => {
                        self.settle(memory)?;
                        self.emit(memory, Step::Under)?;
                    }
                }
                self.open(memory, Open::Call, 0, 0)?;
                self.state = State::OperandOrClose;
            }
            Token::Mark(Mark::Count { down }) => {
                self.emit_count(memory, down, true)?;
                self.state = State::Operator;
            }
            Token::Mark(Mark::Binary(step)) => {
                self.end_binary(memory, level(step))?;
                self.open(memory, Open::Binary, step as u8, 0)?;
            }
            Token::Mark(mark @ (Mark::And | Mark::Or)) => {
                let (step, level) = if mark == Mark::And { (Step::And, AND) } else { (Step::Or, OR) };
                self.end_binary(memory, level)?;
                let end = self.jump(memory, step, NOWHERE)?;
                self.open(memory, Open::Both, level, end)?;
            }
            Token::Mark(Mark::Question) => {
                self.end_binary(memory, 0)?;
                let other = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.open(memory, Open::Choice, 0, other)?;
            }
            Token::Mark(Mark::Assign(step)) => {
                if self.top(memory).open > Open::Assign {
                    return Err(memory.raise(Fault::Syntax));
                }
                let (below, name) = self.settle_for_change(memory, step.is_some())?;
                let step = step.map_or(0, |step| step as u8 - Step::Multiply as u8 + 1);
                self.open(memory, Open::Assign, below << 6 | step, name)?;
            }
            _ => return self.end_operand(memory, token),
        }
        Ok(Next::Done)
    }

    /// The expression ends here, and what it stands in goes on.
    fn end_operand(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        let context = self.end_expression(memory)?;
        match (context.open, token) {
            (Open::Statement | Open::Group | Open::ForStep, Token::Mark(Mark::Comma)) => {
                self.emit(memory, Step::Drop)?;
                self.state = State::Operand;
            }
            (Open::Statement, _) => {
                self.discard(memory)?;
                self.close(memory);
                return self.end_simple(memory, token);
            }
            (Open::Let, _) => {
                self.emit_half(memory, Step::Store, context.at)?;
                self.discard(memory)?;
                self.close(memory);
                match token {
                    Token::Mark(Mark::Comma) => self.state = State::LetName,
                    Token::Name(name) => self.state = State::Let { name, sure: false },
                    _ => return self.end_simple(memory, token),
                }
            }
            (Open::Return, _) => {
                self.emit(memory, Step::Return)?;
                self.close(memory);
                return self.end_simple(memory, token);
            }
            (Open::Group, Token::Mark(Mark::CloseGroup)) => {
                self.close(memory);
                self.state = State::Operator;
            }
            (Open::Call, Token::Mark(Mark::Comma | Mark::CloseGroup)) => {
                self.close(memory);
                let count = context.small.checked_add(1).ok_or_else(|| memory.raise(Fault::TooLarge))?;
                self.open(memory, Open::Call, count, 0)?;
                self.state = State::OperandOrClose;
                if token == Token::Mark(Mark::CloseGroup) {
                    self.end_call(memory)?;
                }
            }
            (Open::Index, Token::Mark(Mark::CloseIndex)) => {
                self.close(memory);
                self.place = Place::Index;
                self.state = State::Operator;
            }
            (Open::List, Token::Mark(Mark::Comma | Mark::CloseIndex)) => {
                self.emit(memory, Step::Append)?;
                self.state = State::OperandOrClose;
                if token == Token::Mark(Mark::CloseIndex) {
                    return Ok(Next::Again);
                }
            }
            (Open::Field, Token::Mark(Mark::Comma | Mark::CloseBrace)) => {
                self.emit_half(memory, Step::Field, context.at)?;
                self.close(memory);
                self.state = if token == Token::Mark(Mark::Comma) { State::Key } else { State::Operator };
            }
            (Open::IfHead, Token::Mark(Mark::CloseGroup)) => {
                self.close(memory);
                self.clear(memory)?;
                let other = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.open(memory, Open::If, 0, other)?;
                self.state = State::Statement;
            }
            (Open::WhileHead, Token::Mark(Mark::CloseGroup)) => {
                self.close(memory);
                let end = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.start_loop(memory, end, context.at, context.at, false)?;
            }
            (Open::ForTest, Token::Mark(Mark::Semicolon)) => {
                self.close(memory);
                let end = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.start_step(memory, end, context.at)?;
            }
            (Open::ForStep, Token::Mark(Mark::CloseGroup)) => {
                self.emit(memory, Step::Drop)?;
                self.end_step(memory)?;
            }
            (Open::WalkHead, Token::Mark(Mark::CloseGroup)) => {
                self.close(memory);
                self.emit(memory, Step::Walk)?;
                self.emit(memory, Step::Enter)?;
                if context.small != 0 {
                    self.emit_half(memory, Step::Declare, context.at)?;
                }
                let next = self.writer.here();
                let end = self.jump(memory, Step::NextKey, NOWHERE)?;
                self.emit_half(memory, Step::Store, context.at)?;
                self.emit(memory, Step::Drop)?;
                self.start_loop(memory, end, next, next, true)?;
            }
            (Open::Choice, Token::Mark(Mark::Colon)) => {
                self.close(memory);
                let end = self.jump(memory, Step::Jump, NOWHERE)?;
                self.writer.land(memory, context.at);
                self.open(memory, Open::Otherwise, 0, end)?;
                self.state = State::Operand;
            }
            _ => return Err(memory.raise(Fault::Syntax)),
        }
        Ok(Next::Done)
    }

    fn end_call(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let context = self.close(memory);
        self.writer.step(memory, self.before, Step::Call, &[context.small])?;
        self.place = Place::Value;
        self.state = State::Operator;
        Ok(())
    }

    /// The step of a `for` stands before its body, and runs after it.
    fn start_step(&mut self, memory: &mut Memory, end: u16, test: u16) -> Result<(), Raised> {
        let body = self.jump(memory, Step::Jump, NOWHERE)?;
        self.save(memory, end as u32)?;
        self.save(memory, body as u32)?;
        self.save(memory, self.writer.here() as u32)?;
        self.open(memory, Open::ForStep, 0, test)?;
        self.state = State::ForStep;
        Ok(())
    }

    fn end_step(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let test = self.close(memory).at;
        let step = self.saved(memory);
        let body = self.saved(memory);
        let end = self.saved(memory);
        self.emit_half(memory, Step::Jump, test)?;
        self.writer.land(memory, body);
        self.start_loop(memory, end, step, step, false)
    }

    fn start_function(&mut self, memory: &mut Memory, token: Token, is_statement: bool) -> Result<Next, Raised> {
        let name = match token {
            Token::Name(name) => name,
            Token::Mark(Mark::OpenGroup) if !is_statement => NOWHERE,
            _ => return Err(memory.raise(Fault::Syntax)),
        };
        if is_statement {
            self.emit_half(memory, Step::Declare, name)?;
        }
        let end = self.jump(memory, Step::Function, NOWHERE)?;
        self.save_loop(memory)?;
        self.save(memory, name as u32)?;
        let flags = (is_statement as u8 * IS_STATEMENT) | (self.in_function as u8 * IS_INNER);
        self.open(memory, Open::Function, flags, end)?;
        self.current = NO_LOOP;
        self.in_function = true;
        self.state = State::OpenParams;
        Ok(if name == NOWHERE { Next::Again } else { Next::Done })
    }

    fn end_function(&mut self, memory: &mut Memory, context: Context) -> Result<(), Raised> {
        self.before = self.token_line;
        self.emit(memory, Step::Undefined)?;
        self.emit(memory, Step::Return)?;
        self.writer.land(memory, context.at);
        let name = self.saved(memory);
        self.restore_loop(memory);
        self.in_function = context.small & IS_INNER != 0;
        if context.small & IS_STATEMENT != 0 {
            self.emit_half(memory, Step::Store, name)?;
            self.discard(memory)?;
            self.end_statement(memory)?;
        } else {
            self.place = Place::Value;
            self.state = State::Operator;
        }
        Ok(())
    }
}
