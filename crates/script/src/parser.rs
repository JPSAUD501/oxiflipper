// SPDX-License-Identifier: GPL-3.0-only

//! Turns the tokens of a file into code, one token at a time.
//!
//! What a token means depends on the [`State`], and on the constructs that are still open. Those are [`Context`]s on the
//! stack of the reader, one word each, and not on the stack of the firmware. One token can close them all, and gets a turn
//! for each. So there can be as many as the reader has room for, and no turn is long.
//!
//! It goes through a file twice in the same way. The first time the [`Tables`] learn of every scope and every name, and the
//! second time they know them all. A bracket can be a value or the parameters of an arrow: the first time it is read as
//! both at once, in a scope of its own that is an arrow's or nothing in the end, and the second time that is known.

use crate::code::{Count, IS_CONSTANT, NAME, NOWHERE, Step, UNDEFINED_NAME, Writer};
use crate::fault::{Fault, Raised};
use crate::lexer::{Keyword, Lexer, Mark, Token};
use crate::memory::Memory;
use crate::names::{Hash, Kind, Name, Region, Tables};
use crate::value::Value;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
#[repr(u8)]
enum Open {
    File,
    /// `{`. `small`: it has a scope of its own.
    Block,
    /// Up to its end. `at`: the end to fill in. `small`: [`IS_STATEMENT`] and [`IS_ARROW`]. Below: the function around it,
    /// and the name of a statement.
    Function,
    /// `if`, up to the `else`. `at`: where to go without it.
    If,
    /// `at`: the end to fill in.
    Else,
    /// The body of a loop. `at`: where to go again. `small`: whether its head has a scope. Below: the [`Flow`].
    Loop,
    /// The block of a `try`, of its `catch` or of its `finally`. `at`: the jumps to the end. `small`: which one it is.
    Try,
    /// The first part of a `for`.
    ForInit,

    // From here on, what holds an expression.
    Statement,
    /// `at`: the record of the name. Below: where it is.
    Let,
    Return,
    Throw,
    /// What an arrow gives without a `return`.
    Concise,
    /// `small`: what it can be.
    Group,
    /// The value of a parameter that is not given. `at`: the record of its name. `small`: which one it is. Below: the jump
    /// over it.
    Default,
    /// `small`: the arguments so far. `at`: whether it stands behind `new`.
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
    /// `at`: the record of the name, if it is a new one. Below: where the key goes.
    WalkHead,
    /// Between `?` and `:`. `at`: where to go for the other one.
    Choice,

    // From here on, what an expression is made of.
    /// After `:`. `at`: the end to fill in.
    Otherwise,
    /// `at`: the name of a field. `small`: the step before writing, and in the two bits above it how many values it has below.
    /// Below: where a name is.
    Assign,
    /// `small`: the step.
    Binary,
    /// `&&` and `||`. `at`: the end to fill in. `small`: the level.
    Both,
    /// `small`: the step.
    Unary,
    /// `small`: whether down.
    Count,
    /// What is called with `new`.
    New,
}

const OPEN: [Open; 32] = [
    Open::File,
    Open::Block,
    Open::Function,
    Open::If,
    Open::Else,
    Open::Loop,
    Open::Try,
    Open::ForInit,
    Open::Statement,
    Open::Let,
    Open::Return,
    Open::Throw,
    Open::Concise,
    Open::Group,
    Open::Default,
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
    Open::New,
];

// Of a function.
const IS_STATEMENT: u8 = 1;
const IS_ARROW: u8 = 2;

// Of a `try`: what there is, and which block is read.
const CATCHES: u8 = 1;
const ENDS: u8 = 2;
const IN_CATCH: u8 = 4;
const IN_FINALLY: u8 = 8;

// Of a group.
/// The last element could be a parameter.
const FITS: u8 = 1;
/// One before it could not.
const IS_VALUE: u8 = 2;
/// It is empty, or ends with a comma.
const IS_PARAMETERS: u8 = 4;
const HAS_DEFAULT: u8 = 8;
/// In the second read: it has a scope, because something in it does.
const HAS_SCOPE: u8 = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Context {
    open: Open,
    small: u8,
    at: u16,
}

impl Context {
    fn to_word(self) -> u32 {
        (self.open as u32) << 24 | (self.small as u32) << 16 | self.at as u32
    }

    fn from_word(word: u32) -> Self {
        let open = OPEN.get((word >> 24) as usize).copied().unwrap_or(Open::File);
        Self { open, small: (word >> 16) as u8, at: word as u16 }
    }
}

/// Where a name is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Home {
    /// In no scope of this file.
    Global,
    Local,
    Argument,
    /// So many scopes up.
    Outer(u8),
    File,
    /// The same, for its first value.
    First,
    Itself,
}

/// A name that is read or written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Named {
    home: Home,
    /// Which one it is there.
    slot: u16,
    /// Its text, if anything needs it.
    text: u16,
    /// It can be that it has no value yet.
    is_early: bool,
    is_constant: bool,
}

impl Named {
    const GLOBAL: Self = Self { home: Home::Global, slot: 0, text: NOWHERE, is_early: false, is_constant: false };

    fn to_words(self) -> [u32; 2] {
        let (home, up) = match self.home {
            Home::Global => (0, 0),
            Home::Local => (1, 0),
            Home::Argument => (2, 0),
            Home::Outer(up) => (3, up),
            Home::File => (4, 0),
            Home::First => (5, 0),
            Home::Itself => (6, 0),
        };
        let flags = self.is_early as u32 | (self.is_constant as u32) << 1;
        [self.slot as u32 | (up as u32) << 16 | home << 24 | flags << 28, self.text as u32]
    }

    fn from_words([word, text]: [u32; 2]) -> Self {
        let home = match word >> 24 & 15 {
            1 => Home::Local,
            2 => Home::Argument,
            3 => Home::Outer((word >> 16) as u8),
            4 => Home::File,
            5 => Home::First,
            6 => Home::Itself,
            _ => Home::Global,
        };
        let (is_early, is_constant) = (word >> 28 & 1 != 0, word >> 29 & 1 != 0);
        Self { home, slot: word as u16, text: text as u16, is_early, is_constant }
    }
}

/// What the last operand is. A place is read only when the next token shows that it is not written or called.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// A value, on the stack.
    Value,
    /// The same, and nothing but the end of the expression can come after it.
    Arrow,
    Name(Named),
    /// A field of the object on the stack.
    Field(u16),
    /// The object and the key are on the stack.
    Index,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Statement,
    /// A statement has ended, and with it everything that was waiting for one.
    EndStatement,
    AfterIf,
    AfterTry,
    /// What follows has to be a block.
    OpenBlock,
    CatchHead,
    CatchName,
    CatchClose,
    /// The jump goes out of one thing after the other.
    Leaving(Exit),
    Operand,
    /// The same, or the end of a list.
    OperandOrClose,
    Operator,
    AfterGroup,
    /// After a dot.
    Member,
    Key,
    Colon(u16),
    LetName(Kind),
    /// After the name.
    Let(Kind),
    /// After `return`.
    Return,
    /// After `throw`.
    Throw,
    /// After `break` and `continue`.
    Semicolon,
    OpenHead,
    OpenFor,
    ForStart,
    ForName(Kind),
    /// After the name.
    ForLet(Kind),
    /// After a name that is there already.
    ForOld,
    ForTest,
    ForStep,
    FunctionName {
        is_statement: bool,
    },
    OpenParams {
        is_statement: bool,
    },
    Param,
    AfterParam,
    AfterParams,
    OpenBody,
    /// After the name before an arrow.
    OnlyParam,
    ArrowBody,
    /// Whether the value of an arrow stands without a `return`.
    EndFunction {
        is_concise: bool,
    },
    End,
}

/// The names that a frame can have.
const MOST_LOCALS: u8 = 255;

/// What the parser does with a token takes, in the measure of [`Memory::add_work`].
const TOKEN: usize = 8;

/// What a jump can leave, or go to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Around {
    Loop,
    /// With what is left of the keys on the stack.
    In,
    /// Where an error goes to a `catch`.
    Try,
    /// Where everything goes to a `finally`.
    Finally,
    /// In the `finally`, with an error and the way back on the stack.
    InFinally,
}

const AROUND: [Around; 5] = [Around::Loop, Around::In, Around::Try, Around::Finally, Around::InFinally];

/// Something around the statements that are read, in four words of the stack.
#[derive(Clone, Copy)]
struct Flow {
    around: Around,
    /// The scopes that were entered since.
    scopes: u8,
    /// The chain of jumps to the end, and how many are in it. The ones after them jump to the last of those.
    breaks: u16,
    break_count: u8,
    /// Where `continue` goes. Of a `try`, the place to fill in where an error goes.
    nexts: u16,
    /// The one around it.
    outer: u16,
    /// Of a `finally`: where the value of a `return` waits, and the chain of jumps to it.
    slot: u8,
    asides: u16,
}

const FLOW: usize = 4;
/// How many jumps are in a chain at most. The token that ends the loop fills them all in.
const MOST_JUMPS: u8 = 254;

impl Flow {
    const NEW: Self = Self {
        around: Around::Loop,
        scopes: 0,
        breaks: NOWHERE,
        break_count: 0,
        nexts: NOWHERE,
        outer: 0,
        slot: 0,
        asides: NOWHERE,
    };

    fn to_words(self) -> [u32; FLOW] {
        [
            u32::from_le_bytes([self.around as u8, self.scopes, self.break_count, self.slot]),
            self.breaks as u32 | (self.nexts as u32) << 16,
            self.outer as u32,
            self.asides as u32,
        ]
    }

    fn from_words([first, places, outer, asides]: [u32; FLOW]) -> Self {
        let [around, scopes, break_count, slot] = first.to_le_bytes();
        Self {
            around: AROUND.get(around as usize).copied().unwrap_or(Around::Loop),
            scopes,
            breaks: places as u16,
            break_count,
            nexts: (places >> 16) as u16,
            outer: outer as u16,
            slot,
            asides: asides as u16,
        }
    }

    fn is_loop(self) -> bool {
        matches!(self.around, Around::Loop | Around::In)
    }
}

/// A jump out of one [`Flow`] after the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Exit {
    /// The next one, and the one that it goes to. A `return` leaves them all.
    at: u16,
    to: u16,
    is_break: bool,
}

/// The function that is read.
#[derive(Clone, Copy, Default)]
struct Frame {
    /// Where its [`Step::Body`] is.
    body: u16,
    parameters: u8,
    /// How many names its frame has here, and how many at most.
    locals: u8,
    most: u8,
    has_default: bool,
    /// It is not the file.
    is_inside: bool,
    /// The [`Flow`] around it.
    flow: u16,
}

/// What is done with every name of a scope that opens, in this order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// It gets its place.
    Places,
    /// At the top of a file, it is written down.
    Tops,
    /// It gets its first value, if it has one from the start.
    Values,
    /// The function is made that is declared under it.
    Functions,
}

/// The scope that opens.
#[derive(Clone, Copy)]
struct Entering {
    phase: Phase,
    /// The record of the next name.
    next: u16,
    /// How many names are in a block of memory.
    captured: u16,
}

/// Whether the token is used up, or has a meaning in the next state too.
#[derive(PartialEq, Eq)]
enum Next {
    Done,
    Again,
}

pub(crate) struct Parser<'r> {
    pub tables: Tables<'r>,
    pub writer: Writer,
    state: State,
    place: Place,
    /// Where the innermost [`Flow`] is on the stack, or 0.
    flow: u16,
    frame: Frame,
    entering: Option<Entering>,
    /// The names at the top go to an object.
    is_apart: bool,
    /// Where the names at the top are written down.
    tops: u16,
    /// The name that was read last, and the record of the one that was declared last.
    hash: Hash,
    declared: u16,
    declared_place: Named,
    /// Whether the function that starts has a name.
    has_name: bool,
    /// Where the token starts, its line, and the one of the last step.
    at: u32,
    line: u32,
    before: u32,
    is_new_line: bool,
}

/// How strong a step holds its two sides.
fn level(step: Step) -> u8 {
    match step {
        Step::Multiply | Step::Divide | Step::Remainder => 10,
        Step::Add | Step::Subtract => 9,
        Step::ShiftLeft | Step::ShiftRight | Step::ShiftRightZero => 8,
        Step::Less | Step::LessEqual | Step::Greater | Step::GreaterEqual | Step::InstanceOf => 7,
        Step::Equal | Step::NotEqual | Step::LooseEqual | Step::LooseNotEqual => 6,
        Step::BitAnd => 5,
        Step::BitXor => 4,
        _ => 3,
    }
}

const AND: u8 = 2;
const OR: u8 = 1;
/// Also what is no operation of two values, up to what the expression stands in.
const ANY: u8 = 0;

fn told<T>(memory: &Memory, result: Result<T, Fault>) -> Result<T, Raised> {
    result.map_err(|fault| memory.raise(fault))
}

fn expect(memory: &Memory, token: Token, mark: Mark) -> Result<(), Raised> {
    if token == Token::Mark(mark) { Ok(()) } else { Err(memory.raise(Fault::Syntax)) }
}

impl<'r> Parser<'r> {
    pub fn new(memory: &mut Memory, tables: Tables<'r>, file: &[u8], is_apart: bool) -> Result<Self, Raised> {
        let mut parser = Self {
            tables,
            writer: Writer::new(memory, file)?,
            state: State::Statement,
            place: Place::Value,
            flow: 0,
            frame: Frame::default(),
            entering: None,
            is_apart,
            tops: 0,
            hash: Hash::EMPTY,
            declared: 0,
            declared_place: Named::GLOBAL,
            has_name: false,
            at: 0,
            line: 1,
            before: 1,
            is_new_line: false,
        };
        told(memory, parser.tables.open_scope(Region::File, 0))?;
        parser.open(memory, Open::File, 0, 0)?;
        Ok(parser)
    }

    pub fn start_token(&mut self, at: u32, line: u32, is_new_line: bool) {
        self.before = self.line;
        (self.at, self.line, self.is_new_line) = (at, line, is_new_line);
    }

    /// Goes back to the start of the file, to write its code.
    pub fn start_writing(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.tables.rewind();
        self.writer.is_on = true;
        self.state = State::Statement;
        (self.flow, self.frame) = (0, Frame::default());
        (self.before, self.line) = (1, 1);
        self.tables.next_scope(0);
        self.enter_scope(memory)?;
        self.open(memory, Open::File, 0, 0)
    }

    /// The code is whole.
    pub fn finish(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        memory.close_code(self.writer.here() as usize);
        Ok(())
    }

    /// Whether there is something to do before the next token.
    pub fn is_busy(&self) -> bool {
        let is_between = matches!(
            self.state,
            State::EndStatement | State::EndFunction { .. } | State::OnlyParam | State::Leaving(_)
        );
        is_between || self.tables.is_closing() || self.entering.is_some()
    }

    pub fn go_on(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.tables.is_closing() {
            return told(memory, self.tables.close_some());
        }
        memory.add_work(TOKEN);
        if let Some(entering) = self.entering {
            return self.enter_some(memory, entering);
        }
        match self.state {
            State::OnlyParam => {
                self.add_param(memory)?;
                self.end_param(memory, self.declared, 0)?;
                self.state = State::ArrowBody;
                Ok(())
            }
            State::EndFunction { is_concise } => self.end_function(memory, is_concise),
            State::Leaving(exit) => self.leave_some(memory, exit),
            _ => self.end_statement(memory),
        }
    }

    /// Reads a token, and says whether it is used up.
    pub fn take(&mut self, memory: &mut Memory, lexer: &Lexer, token: Token) -> Result<bool, Raised> {
        memory.add_work(TOKEN);
        Ok(self.step(memory, lexer, token)? == Next::Done)
    }

    // Writing.

    fn emit(&mut self, memory: &mut Memory, step: Step) -> Result<(), Raised> {
        self.writer.step(memory, self.before, step, &[])
    }

    fn emit_byte(&mut self, memory: &mut Memory, step: Step, byte: u8) -> Result<(), Raised> {
        self.writer.step(memory, self.before, step, &[byte])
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
        self.emit(memory, if self.frame.is_inside { Step::Drop } else { Step::Result })
    }

    fn clear(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.frame.is_inside { Ok(()) } else { self.emit(memory, Step::Clear) }
    }

    // What is open.

    fn save(&mut self, memory: &Memory, word: u32) -> Result<(), Raised> {
        told(memory, self.tables.push(word))
    }

    fn open(&mut self, memory: &Memory, open: Open, small: u8, at: u16) -> Result<(), Raised> {
        self.save(memory, Context { open, small, at }.to_word())
    }

    fn top(&self) -> Context {
        Context::from_word(self.tables.below(0))
    }

    fn close(&mut self) -> Context {
        Context::from_word(self.tables.pop())
    }

    fn save_named(&mut self, memory: &Memory, named: Named) -> Result<(), Raised> {
        named.to_words().into_iter().try_for_each(|word| self.save(memory, word))
    }

    fn saved_named(&mut self) -> Named {
        let text = self.tables.pop();
        Named::from_words([self.tables.pop(), text])
    }

    fn save_frame(&mut self, memory: &Memory) -> Result<(), Raised> {
        let Frame { body, parameters, locals, most, has_default, is_inside, flow } = self.frame;
        self.save(memory, body as u32 | (has_default as u32) << 16 | (is_inside as u32) << 17)?;
        self.save(memory, u32::from_le_bytes([parameters, locals, most, 0]))?;
        self.save(memory, flow as u32)?;
        self.frame.flow = core::mem::take(&mut self.flow);
        Ok(())
    }

    fn restore_frame(&mut self) {
        self.flow = self.frame.flow;
        let flow = self.tables.pop() as u16;
        let [parameters, locals, most, _] = self.tables.pop().to_le_bytes();
        let word = self.tables.pop();
        let (has_default, is_inside) = (word >> 16 & 1 != 0, word >> 17 & 1 != 0);
        self.frame = Frame { body: word as u16, parameters, locals, most, has_default, is_inside, flow };
    }

    // What is around.

    fn flow(&self, at: u16) -> Flow {
        let at = at as usize;
        Flow::from_words([3, 2, 1, 0].map(|index| self.tables.at(at.saturating_sub(index))))
    }

    fn set_flow(&mut self, at: u16, flow: Flow) {
        for (index, word) in flow.to_words().into_iter().enumerate() {
            self.tables.set_at(at as usize + index + 1 - FLOW, word);
        }
    }

    fn start_flow(&mut self, memory: &Memory, flow: Flow) -> Result<(), Raised> {
        let words = Flow { outer: self.flow, ..flow }.to_words();
        words.into_iter().try_for_each(|word| self.save(memory, word))?;
        self.flow = u16::try_from(self.tables.depth).map_err(|_| memory.raise(Fault::TooLarge))?;
        Ok(())
    }

    /// Ends the innermost one, which is on the top.
    fn end_flow(&mut self) -> Flow {
        let flow = self.flow(self.flow);
        self.tables.depth = self.tables.depth.saturating_sub(FLOW);
        self.flow = flow.outer;
        flow
    }

    /// A scope that is a block of memory was entered or left.
    fn count_scope(&mut self, memory: &Memory, is_entered: bool) -> Result<(), Raised> {
        if self.flow == 0 {
            return Ok(());
        }
        let mut flow = self.flow(self.flow);
        let scopes = if is_entered { flow.scopes.checked_add(1) } else { flow.scopes.checked_sub(1) };
        flow.scopes = scopes.ok_or_else(|| memory.raise(Fault::TooLarge))?;
        self.set_flow(self.flow, flow);
        Ok(())
    }

    fn start_jump(&mut self, memory: &mut Memory, is_break: bool) -> Result<(), Raised> {
        let mut to = self.flow;
        while to != 0 && !self.flow(to).is_loop() {
            self.tables.work += 1;
            to = self.flow(to).outer;
        }
        self.state = State::Semicolon;
        if to == 0 {
            return self.emit_byte(memory, Step::Misplaced, !is_break as u8);
        }
        if self.writer.is_on {
            self.state = State::Leaving(Exit { at: self.flow, to, is_break });
        }
        Ok(())
    }

    /// The value on the stack is what the function gives. The token is the one after the `return`.
    fn start_return(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.state = State::Semicolon;
        let mut at = self.flow;
        while at != 0 {
            let flow = self.flow(at);
            self.tables.work += 1;
            if flow.around == Around::Finally {
                self.state = State::Leaving(Exit { at: self.flow, to: 0, is_break: false });
                return Ok(());
            }
            at = flow.outer;
        }
        self.emit(memory, Step::Return)
    }

    /// Leaves one of the things around a jump, or gets there.
    fn leave_some(&mut self, memory: &mut Memory, exit: Exit) -> Result<(), Raised> {
        if exit.at == 0 {
            self.state = State::Semicolon;
            return self.emit(memory, Step::Return);
        }
        let mut flow = self.flow(exit.at);
        if flow.scopes > 0 {
            self.emit_byte(memory, Step::Leave, flow.scopes)?;
        }
        if exit.at == exit.to {
            if !exit.is_break {
                self.emit_half(memory, Step::Jump, flow.nexts)?;
            } else if flow.break_count == MOST_JUMPS {
                self.emit_half(memory, Step::Jump, flow.breaks.wrapping_sub(1))?;
            } else {
                flow.breaks = self.jump(memory, Step::Jump, flow.breaks)?;
                flow.break_count += 1;
                self.set_flow(exit.at, flow);
            }
            self.state = State::Semicolon;
            return Ok(());
        }
        let is_return = exit.to == 0;
        match flow.around {
            Around::Loop => {}
            Around::In | Around::InFinally => {
                if is_return {
                    self.emit(memory, Step::Turn)?;
                }
                self.drop_loop(memory, flow.around)?;
            }
            Around::Try => self.emit(memory, Step::EndTry)?,
            Around::Finally => {
                if is_return {
                    self.emit_byte(memory, Step::SetLocal, flow.slot)?;
                    self.emit(memory, Step::Drop)?;
                }
                flow.asides = self.go_aside(memory, flow.asides)?;
                self.set_flow(exit.at, flow);
                if is_return {
                    self.emit_byte(memory, Step::Local, flow.slot)?;
                }
            }
        }
        self.state = State::Leaving(Exit { at: flow.outer, ..exit });
        Ok(())
    }

    /// Takes what a loop has on the stack from there.
    fn drop_loop(&mut self, memory: &mut Memory, around: Around) -> Result<(), Raised> {
        if matches!(around, Around::In | Around::InFinally) {
            self.emit(memory, Step::Drop)?;
            self.emit(memory, Step::Drop)?;
        }
        Ok(())
    }

    /// Leaves a `try` without an error, and runs its `finally`.
    fn go_aside(&mut self, memory: &mut Memory, chain: u16) -> Result<u16, Raised> {
        self.emit(memory, Step::EndTry)?;
        self.emit(memory, Step::Undefined)?;
        let chain = self.jump(memory, Step::Aside, chain)?;
        self.emit(memory, Step::Drop)?;
        Ok(chain)
    }

    // Scopes and names.

    /// A token opens a scope: the first time in any case, and the second time if there is anything in it.
    fn open_scope(&mut self, memory: &mut Memory, region: Region) -> Result<bool, Raised> {
        if !self.writer.is_on {
            told(memory, self.tables.open_scope(region, self.at))?;
            return Ok(true);
        }
        let is_there = self.tables.next_scope(self.at) == Some(region);
        if is_there {
            self.enter_scope(memory)?;
        }
        Ok(is_there)
    }

    /// The scope that is open ends. The second time, one that was never there has no end.
    fn close_scope(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if !self.writer.is_on {
            self.tables.close_scope();
            return Ok(());
        }
        if self.leave_scope() {
            self.emit_byte(memory, Step::Leave, 1)?;
            self.count_scope(memory, false)?;
        }
        Ok(())
    }

    /// Whether it was a block of memory.
    fn leave_scope(&mut self) -> bool {
        self.frame.locals = self.tables.pop() as u8;
        self.tables.leave().is_entered
    }

    /// Opens the next scope. [`Self::enter_some`] goes on with it.
    fn enter_scope(&mut self, memory: &Memory) -> Result<(), Raised> {
        self.save(memory, self.frame.locals as u32)?;
        self.entering = Some(Entering { phase: Phase::Places, next: self.tables.enter().names, captured: 0 });
        Ok(())
    }

    /// Does one thing for one name of the scope that opens.
    fn enter_some(&mut self, memory: &mut Memory, mut entering: Entering) -> Result<(), Raised> {
        let mut scope = self.tables.get(self.tables.scope);
        let is_file = scope.region == Region::File;
        if entering.next < scope.names + scope.count {
            let index = entering.next as usize;
            entering.next += 1;
            match entering.phase {
                Phase::Places => {
                    self.give_place(index, is_file, entering.next - scope.names - 1, &mut entering.captured)
                }
                Phase::Tops if self.is_apart => self.emit_half(memory, Step::Declare, NOWHERE)?,
                Phase::Tops => {
                    let is_constant = self.tables.name(index).kind == Kind::Const;
                    self.writer.put(memory, &[u8::MAX, u8::MAX, if is_constant { IS_CONSTANT } else { 0 }])?;
                }
                Phase::Values => self.give_value(memory, index, is_file)?,
                Phase::Functions => {
                    if self.tables.name(index).kind == Kind::Function {
                        self.emit_half(memory, Step::Closure, NOWHERE)?;
                        self.put_first(memory, index)?;
                    }
                }
            }
            self.entering = Some(entering);
            return Ok(());
        }
        let has_table = !self.is_apart && scope.count > 0;
        let phase = match entering.phase {
            Phase::Places if is_file => {
                if has_table {
                    self.emit_half(memory, Step::Names, scope.count)?;
                }
                // Where the name is in the first of the entries or of the steps.
                self.tops = self.writer.here() + self.is_apart as u16;
                Phase::Tops
            }
            Phase::Places => {
                if entering.captured > 0 {
                    scope.is_entered = true;
                    self.emit_half(memory, Step::Enter, entering.captured)?;
                    self.count_scope(memory, true)?;
                }
                Phase::Values
            }
            Phase::Tops => {
                if has_table {
                    self.emit(memory, Step::Publish)?;
                }
                self.frame.body = self.writer.here();
                self.writer.step(memory, self.before, Step::Body, &[0, 0])?;
                Phase::Values
            }
            Phase::Values => {
                // The place of every step from here on can be worked out: they are all on this line.
                self.writer.go_to_line(memory, self.before)?;
                scope.code = self.writer.here();
                Phase::Functions
            }
            Phase::Functions => {
                self.entering = None;
                return Ok(());
            }
        };
        self.tables.set(self.tables.scope, scope);
        self.entering = Some(Entering { phase, next: scope.names, ..entering });
        Ok(())
    }

    fn give_place(&mut self, index: usize, is_file: bool, top: u16, captured: &mut u16) {
        let mut name = self.tables.name(index);
        let is_local = !matches!(name.kind, Kind::Parameter | Kind::Itself);
        if is_file {
            name.slot = top;
        } else if name.is(Name::CAPTURED)
            || name.kind == Kind::Parameter && name.is(Name::EARLY)
            || is_local && self.frame.locals == MOST_LOCALS
        {
            name = name.with(Name::CAPTURED);
            name.slot = *captured;
            *captured += 1;
        } else if is_local {
            name.slot = self.add_local() as u16;
        }
        self.tables.set_name(index, name);
    }

    /// One more name in the frame.
    fn add_local(&mut self) -> u8 {
        let slot = self.frame.locals;
        self.frame.locals = slot.saturating_add(1);
        self.frame.most = self.frame.most.max(self.frame.locals);
        slot
    }

    fn give_value(&mut self, memory: &mut Memory, index: usize, is_file: bool) -> Result<(), Raised> {
        let name = self.tables.name(index);
        match name.kind {
            Kind::Var if if is_file { !self.is_apart } else { name.is(Name::CAPTURED) } => {
                self.emit(memory, Step::Undefined)?;
            }
            Kind::Itself if name.is(Name::CAPTURED) => self.emit(memory, Step::Itself)?,
            Kind::Arguments => self.emit_byte(memory, Step::Rest, 0)?,
            Kind::Let | Kind::Const if name.is(Name::EARLY) && !name.is(Name::CAPTURED) && !is_file => {
                return self.emit_byte(memory, Step::Blank, name.slot as u8);
            }
            _ => return Ok(()),
        }
        self.put_first(memory, index)
    }

    /// Gives a name of the scope that is open its first value, and drops that.
    fn put_first(&mut self, memory: &mut Memory, index: usize) -> Result<(), Raised> {
        let named = self.first(index, 0);
        self.store(memory, named)?;
        self.emit(memory, Step::Drop)
    }

    /// Where a name gets its first value.
    fn first(&self, index: usize, up: u8) -> Named {
        let name = self.tables.name(index);
        let home = if self.is_top(index) {
            if self.is_apart { Home::Global } else { Home::First }
        } else if name.is(Name::CAPTURED) {
            Home::Outer(up)
        } else if name.kind == Kind::Parameter {
            Home::Argument
        } else {
            Home::Local
        };
        Named { home, slot: name.slot, ..Named::GLOBAL }
    }

    fn is_top(&self, index: usize) -> bool {
        let file = self.tables.get(0);
        index >= file.names as usize && index < file.names as usize + file.count as usize
    }

    /// The name of the token is declared here.
    fn declare(&mut self, memory: &mut Memory, lexer: &Lexer, kind: Kind) -> Result<(), Raised> {
        if !self.writer.is_on {
            self.declared = told(memory, self.tables.declare(lexer.hash, kind, Name::PENDING))?;
            return Ok(());
        }
        let Some((index, up, _)) = self.tables.find(lexer.hash) else { return Err(memory.raise(Fault::Changed)) };
        self.declared = index as u16;
        self.declared_place = self.first(index, up as u8);
        if self.is_top(index) {
            let text = self.writer.name(memory, lexer.size)?;
            self.declared_place.text = text;
            let at = self.tops + (index as u16 - self.tables.get(0).names) * NAME as u16;
            self.writer.set(memory, at, &text.to_le_bytes());
        }
        Ok(())
    }

    /// The name that a record is of has its value now.
    fn end_declaration(&mut self, record: u16) {
        if self.writer.is_on {
            let name = self.tables.name(record as usize);
            self.tables.set_name(record as usize, name.with(Name::DONE));
        } else {
            self.tables.end_pending(record);
        }
    }

    /// What the name of the token means where it is used.
    fn look_up(&mut self, memory: &mut Memory, lexer: &Lexer) -> Result<Named, Raised> {
        self.hash = lexer.hash;
        if !self.writer.is_on {
            return Ok(Named::GLOBAL);
        }
        let Some((index, up, is_inside)) = self.tables.find(lexer.hash) else {
            return Ok(Named { text: self.writer.name(memory, lexer.size)?, ..Named::GLOBAL });
        };
        let name = self.tables.name(index);
        let mut named = self.first(index, up as u8);
        match named.home {
            Home::Global => {
                named.text = self.writer.name(memory, lexer.size)?;
                return Ok(named);
            }
            Home::First => named.home = Home::File,
            _ => named.is_early = name.can_be_early() && name.is(Name::EARLY) && (is_inside || !name.is(Name::DONE)),
        }
        if name.kind == Kind::Itself && !name.is(Name::CAPTURED) {
            named.home = Home::Itself;
        }
        named.is_constant = matches!(name.kind, Kind::Const | Kind::Itself);
        if named.is_early || named.is_constant {
            named.text = self.writer.name(memory, lexer.size)?;
        }
        Ok(named)
    }

    fn load(&mut self, memory: &mut Memory, named: Named) -> Result<(), Raised> {
        match named.home {
            Home::Global if named.text == UNDEFINED_NAME => self.emit(memory, Step::Undefined)?,
            Home::Global => self.emit_half(memory, Step::Global, named.text)?,
            Home::Local => self.emit_byte(memory, Step::Local, named.slot as u8)?,
            Home::Argument => self.emit_byte(memory, Step::Argument, named.slot as u8)?,
            Home::Outer(up) => self.emit_outer(memory, Step::Outer, up, named.slot)?,
            Home::File | Home::First => self.emit_half(memory, Step::File, named.slot)?,
            Home::Itself => self.emit(memory, Step::Itself)?,
        }
        if named.is_early { self.emit_half(memory, Step::Check, named.text) } else { Ok(()) }
    }

    fn store(&mut self, memory: &mut Memory, named: Named) -> Result<(), Raised> {
        if named.is_constant {
            return self.emit_half(memory, Step::Constant, named.text);
        }
        match named.home {
            Home::Global => self.emit_half(memory, Step::SetGlobal, named.text),
            Home::Local => self.emit_byte(memory, Step::SetLocal, named.slot as u8),
            Home::Argument => self.emit_byte(memory, Step::SetArgument, named.slot as u8),
            Home::Outer(up) => self.emit_outer(memory, Step::SetOuter, up, named.slot),
            Home::File => self.emit_half(memory, Step::SetFile, named.slot),
            Home::First | Home::Itself => self.emit_half(memory, Step::InitFile, named.slot),
        }
    }

    fn emit_outer(&mut self, memory: &mut Memory, step: Step, up: u8, slot: u16) -> Result<(), Raised> {
        let [a, b] = slot.to_le_bytes();
        self.writer.step(memory, self.before, step, &[up, a, b])
    }

    // Statements.

    /// The body of a loop starts. `breaks` is the jump to its end, and `next` where it goes on.
    fn start_loop(
        &mut self,
        memory: &mut Memory,
        around: Around,
        breaks: u16,
        next: u16,
        has_head: bool,
    ) -> Result<(), Raised> {
        self.start_flow(memory, Flow { around, breaks, nexts: next, ..Flow::NEW })?;
        self.state = State::Statement;
        self.open(memory, Open::Loop, has_head as u8, next)
    }

    /// Ends one of the things that waited for the end of a statement.
    fn end_statement(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let context = self.top();
        match context.open {
            Open::If => self.state = State::AfterIf,
            Open::Try if context.small & IN_FINALLY == 0 => self.state = State::AfterTry,
            Open::Try => {
                self.close();
                self.emit(memory, Step::Back)?;
                self.end_flow();
                self.end_try(memory, context.at)?;
            }
            Open::Else => {
                self.close();
                self.writer.land(memory, context.at);
            }
            Open::Loop => {
                self.close();
                self.emit_half(memory, Step::Jump, context.at)?;
                let flow = self.end_flow();
                self.writer.land(memory, flow.breaks);
                self.drop_loop(memory, flow.around)?;
                if context.small != 0 && self.tables.pop() != 0 {
                    self.close_scope(memory)?;
                }
                self.clear(memory)?;
            }
            _ => self.state = State::Statement,
        }
        Ok(())
    }

    /// A semicolon ends a statement, or what can stand for one: a bracket that closes, the end of the file or of the line.
    fn end_simple(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        let has_semicolon = token == Token::Mark(Mark::Semicolon);
        if self.top().open == Open::ForInit {
            if !has_semicolon {
                return Err(memory.raise(Fault::Syntax));
            }
            self.close();
            self.state = State::ForTest;
        } else {
            if !has_semicolon && !self.is_new_line && !matches!(token, Token::End | Token::Mark(Mark::CloseBrace)) {
                return Err(memory.raise(Fault::Syntax));
            }
            self.state = State::EndStatement;
        }
        Ok(if has_semicolon { Next::Done } else { Next::Again })
    }

    // `try`.

    /// ```text
    /// Try H; Try C; ...; EndTry; Jump N; C: ...; N: EndTry; Undefined; Aside F; Drop; Jump E; H: Aside F; Throw; F: ...; Back; E:
    /// ```
    ///
    /// Without a `finally` it is `Try C; ...; EndTry; Jump E; C: ...; E:`. Which it is has to be known here, so there is a
    /// note.
    fn start_try(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.clear(memory)?;
        let mut note = 0;
        let mut small = CATCHES | ENDS;
        if !self.writer.is_on {
            note = told(memory, self.tables.add_note(self.at))?;
        } else if self.tables.take_note(self.at, Region::Finally) {
            small = ENDS;
        } else if !self.tables.take_note(self.at, Region::CatchFinally) {
            small = CATCHES;
        }
        self.save(memory, self.frame.locals as u32 | (note as u32) << 16)?;
        if small & ENDS != 0 {
            let slot = self.add_local();
            let nexts = self.jump(memory, Step::Try, NOWHERE)?;
            self.start_flow(memory, Flow { around: Around::Finally, nexts, slot, ..Flow::NEW })?;
        }
        if small & CATCHES != 0 {
            let nexts = self.jump(memory, Step::Try, NOWHERE)?;
            self.start_flow(memory, Flow { around: Around::Try, nexts, ..Flow::NEW })?;
        }
        self.state = State::OpenBlock;
        self.open(memory, Open::Try, small, NOWHERE)
    }

    fn after_try(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        let mut context = self.close();
        let is_catch = context.small & IN_CATCH != 0;
        let is_on = self.writer.is_on;
        match token {
            Token::Keyword(Keyword::Catch) if !is_catch => {
                self.emit(memory, Step::EndTry)?;
                context.at = self.jump(memory, Step::Jump, context.at)?;
                let flow = self.end_flow();
                self.writer.land(memory, flow.nexts);
                context.small |= IN_CATCH;
                self.save(memory, context.to_word())?;
                self.state = State::CatchHead;
            }
            Token::Keyword(Keyword::Finally) => {
                if !is_on {
                    if !is_catch {
                        self.end_flow();
                    }
                    let region = if is_catch { Region::CatchFinally } else { Region::Finally };
                    self.tables.end_note((self.tables.below(FLOW) >> 16) as u16, region);
                }
                self.writer.land(memory, context.at);
                let flow = self.end_flow();
                let chain = self.go_aside(memory, flow.asides)?;
                context.at = self.jump(memory, Step::Jump, NOWHERE)?;
                self.writer.land(memory, flow.nexts);
                let chain = self.jump(memory, Step::Aside, chain)?;
                self.emit(memory, Step::Throw)?;
                self.writer.land(memory, chain);
                self.start_flow(memory, Flow { around: Around::InFinally, ..Flow::NEW })?;
                context.small |= IN_FINALLY;
                self.save(memory, context.to_word())?;
                self.state = State::OpenBlock;
            }
            _ if is_catch => {
                if !is_on {
                    self.end_flow();
                    self.tables.end_note((self.tables.below(0) >> 16) as u16, Region::Nothing);
                }
                self.end_try(memory, context.at)?;
                self.state = State::EndStatement;
                return Ok(Next::Again);
            }
            _ => return Err(memory.raise(Fault::Syntax)),
        }
        Ok(Next::Done)
    }

    fn end_try(&mut self, memory: &mut Memory, end: u16) -> Result<(), Raised> {
        self.writer.land(memory, end);
        self.frame.locals = self.tables.pop() as u8;
        self.clear(memory)
    }

    // Expressions.

    fn settle(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        match core::mem::replace(&mut self.place, Place::Value) {
            Place::Value | Place::Arrow => Ok(()),
            Place::Name(named) => {
                self.use_name(memory)?;
                self.load(memory, named)
            }
            Place::Field(name) => self.emit_half(memory, Step::Get, name),
            Place::Index => self.emit(memory, Step::Index),
        }
    }

    fn use_name(&mut self, memory: &Memory) -> Result<(), Raised> {
        if self.writer.is_on { Ok(()) } else { told(memory, self.tables.add_use(self.hash, 0)).map(|_| ()) }
    }

    /// Reads a place that is written afterwards, and says which one it is: the values that stay on the stack, the name of
    /// the field, and where a name is.
    fn settle_for_change(&mut self, memory: &mut Memory, reads: bool) -> Result<(u8, u16, Named), Raised> {
        match core::mem::replace(&mut self.place, Place::Value) {
            Place::Name(named) if named.home != Home::Global || named.text != UNDEFINED_NAME => {
                self.use_name(memory)?;
                if reads || named.is_early {
                    self.load(memory, named)?;
                }
                if !reads && named.is_early {
                    self.emit(memory, Step::Drop)?;
                }
                Ok((0, 0, named))
            }
            Place::Field(name) => {
                if reads {
                    self.emit_half(memory, Step::GetKeep, name)?;
                }
                Ok((1, name, Named::GLOBAL))
            }
            Place::Index => {
                if reads {
                    self.emit(memory, Step::IndexKeep)?;
                }
                Ok((2, 0, Named::GLOBAL))
            }
            _ => Err(memory.raise(Fault::Syntax)),
        }
    }

    fn emit_store(&mut self, memory: &mut Memory, below: u8, name: u16, named: Named) -> Result<(), Raised> {
        match below {
            0 => self.store(memory, named),
            1 => self.emit_half(memory, Step::Set, name),
            _ => self.emit(memory, Step::SetIndex),
        }
    }

    fn emit_count(&mut self, memory: &mut Memory, down: bool, gives_old: bool) -> Result<(), Raised> {
        let (below, name, named) = self.settle_for_change(memory, true)?;
        self.emit_byte(memory, Step::Count, Count { below, down, gives_old }.to_byte())?;
        self.emit_store(memory, below, name, named)?;
        self.emit(memory, Step::Drop)
    }

    fn emit_number(&mut self, memory: &mut Memory, number: f64) -> Result<(), Raised> {
        let whole = number as i64;
        if whole as f64 != number || !Value::fits(whole) {
            self.writer.step(memory, self.before, Step::Float, &number.to_le_bytes())
        } else if let Ok(byte) = u8::try_from(whole) {
            self.emit_byte(memory, Step::Byte, byte)
        } else {
            self.writer.step(memory, self.before, Step::Whole, &(whole as i32).to_le_bytes())
        }
    }

    /// Ends the last of the operations that wait for the value of an expression, if it holds that at least so strong, and
    /// says whether there was one. The token comes again then. Without one, the value is on the stack.
    fn end_operation(&mut self, memory: &mut Memory, least: u8) -> Result<bool, Raised> {
        let (context, place) = (self.top(), self.place);
        match context.open {
            Open::Unary => match place {
                // It is no error that nothing has this name.
                Place::Name(named)
                    if context.small == Step::Typeof as u8
                        && named.home == Home::Global
                        && named.text != UNDEFINED_NAME =>
                {
                    self.use_name(memory)?;
                    self.emit_half(memory, Step::TypeofGlobal, named.text)?;
                }
                _ => {
                    self.settle(memory)?;
                    self.emit(memory, Step::from_byte(context.small))?;
                }
            },
            Open::Count => self.emit_count(memory, context.small != 0, false)?,
            Open::New => {
                self.settle(memory)?;
                self.emit_byte(memory, Step::New, 0)?;
            }
            Open::Binary if level(Step::from_byte(context.small)) >= least => {
                self.settle(memory)?;
                self.emit(memory, Step::from_byte(context.small))?;
            }
            Open::Both if context.small >= least => {
                self.settle(memory)?;
                self.writer.land(memory, context.at);
            }
            Open::Otherwise if least == ANY => {
                self.settle(memory)?;
                self.writer.land(memory, context.at);
            }
            Open::Assign if least == ANY => {
                self.settle(memory)?;
                self.close();
                let named = self.saved_named();
                if context.small & 0x3f != 0 {
                    self.emit(memory, Step::from_byte(Step::Multiply as u8 + (context.small & 0x3f) - 1))?;
                }
                self.emit_store(memory, context.small >> 6, context.at, named)?;
                self.save(memory, context.to_word())?;
            }
            _ => {
                self.settle(memory)?;
                return Ok(false);
            }
        }
        self.close();
        self.place = if place == Place::Arrow { place } else { Place::Value };
        self.state = State::Operator;
        Ok(true)
    }

    // Tokens.

    /// The name that a token is where any word can be one, such as after a dot.
    fn any_name(&mut self, memory: &mut Memory, lexer: &Lexer, token: Token) -> Result<u16, Raised> {
        match token {
            Token::Name | Token::Keyword(_) => self.writer.name(memory, lexer.size),
            _ => Err(memory.raise(Fault::Syntax)),
        }
    }

    /// The name that a token has to be.
    fn expect_name(&self, memory: &Memory, token: Token) -> Result<(), Raised> {
        match token {
            Token::Name => Ok(()),
            Token::Keyword(Keyword::Unsupported) => Err(memory.raise(Fault::Unsupported)),
            _ => Err(memory.raise(Fault::Syntax)),
        }
    }

    fn step(&mut self, memory: &mut Memory, lexer: &Lexer, token: Token) -> Result<Next, Raised> {
        match self.state {
            State::Statement => return self.start_statement(memory, token),
            State::AfterIf => {
                let context = self.close();
                if token == Token::Keyword(Keyword::Else) {
                    let end = self.jump(memory, Step::Jump, NOWHERE)?;
                    self.writer.land(memory, context.at);
                    self.open(memory, Open::Else, 0, end)?;
                    self.state = State::Statement;
                } else {
                    self.writer.land(memory, context.at);
                    self.state = State::EndStatement;
                    return Ok(Next::Again);
                }
            }
            State::AfterTry => return self.after_try(memory, token),
            State::OpenBlock => {
                expect(memory, token, Mark::OpenBrace)?;
                self.state = State::Statement;
                // That of a `catch` has its scope since the name of the error.
                if self.top().open != Open::Block {
                    let has_scope = self.open_scope(memory, Region::Block)?;
                    self.open(memory, Open::Block, has_scope as u8, 0)?;
                }
            }
            State::CatchHead => {
                if token == Token::Mark(Mark::OpenGroup) {
                    let has_scope = self.open_scope(memory, Region::Block)?;
                    self.open(memory, Open::Block, has_scope as u8, 0)?;
                    self.state = State::CatchName;
                } else {
                    self.emit(memory, Step::Drop)?;
                    self.state = State::OpenBlock;
                    return Ok(Next::Again);
                }
            }
            State::CatchName => {
                self.expect_name(memory, token)?;
                self.declare(memory, lexer, Kind::Catch)?;
                self.store(memory, self.declared_place)?;
                self.emit(memory, Step::Drop)?;
                self.end_declaration(self.declared);
                self.state = State::CatchClose;
            }
            State::CatchClose => {
                expect(memory, token, Mark::CloseGroup)?;
                self.state = State::OpenBlock;
            }
            State::Operand => return self.start_operand(memory, lexer, token),
            State::OperandOrClose => match (token, self.top().open) {
                (Token::Mark(Mark::CloseGroup), Open::Call) => self.end_call(memory)?,
                (Token::Mark(Mark::CloseGroup), Open::Group) => {
                    let context = self.close();
                    self.open(memory, Open::Group, context.small | IS_PARAMETERS, 0)?;
                    self.state = State::AfterGroup;
                }
                (Token::Mark(Mark::CloseIndex), Open::List) => {
                    self.close();
                    self.place = Place::Value;
                    self.state = State::Operator;
                }
                _ => return self.start_operand(memory, lexer, token),
            },
            State::Operator => return self.read_operator(memory, token),
            State::AfterGroup => return self.end_group(memory, token),
            State::Member => {
                self.place = Place::Field(self.any_name(memory, lexer, token)?);
                self.state = State::Operator;
            }
            State::Key => match token {
                Token::Mark(Mark::CloseBrace) => {
                    self.place = Place::Value;
                    self.state = State::Operator;
                }
                Token::Text(name) => self.state = State::Colon(name),
                _ => self.state = State::Colon(self.any_name(memory, lexer, token)?),
            },
            State::Colon(name) => {
                expect(memory, token, Mark::Colon)?;
                self.open(memory, Open::Field, 0, name)?;
                self.state = State::Operand;
            }
            State::LetName(kind) => {
                self.expect_name(memory, token)?;
                self.declare(memory, lexer, kind)?;
                self.state = State::Let(kind);
            }
            State::Let(kind) => return self.read_let(memory, token, kind),
            State::Return => {
                self.open(memory, Open::Return, 0, 0)?;
                let is_empty = matches!(token, Token::End | Token::Mark(Mark::Semicolon | Mark::CloseBrace));
                if is_empty || self.is_new_line {
                    self.close();
                    self.emit(memory, Step::Undefined)?;
                    self.start_return(memory)?;
                } else {
                    self.state = State::Operand;
                }
                return Ok(Next::Again);
            }
            State::Throw => {
                if self.is_new_line {
                    return Err(memory.raise(Fault::Syntax));
                }
                self.open(memory, Open::Throw, 0, 0)?;
                self.state = State::Operand;
                return Ok(Next::Again);
            }
            State::Semicolon => return self.end_simple(memory, token),
            State::OpenHead => {
                expect(memory, token, Mark::OpenGroup)?;
                self.state = State::Operand;
            }
            State::OpenFor => {
                expect(memory, token, Mark::OpenGroup)?;
                let has_scope = self.open_scope(memory, Region::Block)?;
                self.save(memory, has_scope as u32)?;
                self.state = State::ForStart;
            }
            State::ForStart => match token {
                Token::Keyword(Keyword::Let) => self.state = State::ForName(Kind::Let),
                Token::Keyword(Keyword::Const) => self.state = State::ForName(Kind::Const),
                Token::Keyword(Keyword::Var) => self.state = State::ForName(Kind::Var),
                Token::Name => {
                    self.before = self.line;
                    self.place = Place::Name(self.look_up(memory, lexer)?);
                    self.state = State::ForOld;
                }
                _ => {
                    self.open(memory, Open::ForInit, 0, 0)?;
                    if token == Token::Mark(Mark::Semicolon) {
                        return self.end_simple(memory, token);
                    }
                    self.open(memory, Open::Statement, 0, 0)?;
                    self.state = State::Operand;
                    return Ok(Next::Again);
                }
            },
            State::ForName(kind) => {
                self.expect_name(memory, token)?;
                self.declare(memory, lexer, kind)?;
                self.state = State::ForLet(kind);
            }
            State::ForLet(kind) => {
                if token == Token::Keyword(Keyword::In) {
                    self.save_named(memory, self.declared_place)?;
                    self.open(memory, Open::WalkHead, 0, self.declared)?;
                    self.state = State::Operand;
                } else {
                    self.open(memory, Open::ForInit, 0, 0)?;
                    self.state = State::Let(kind);
                    return Ok(Next::Again);
                }
            }
            State::ForOld => {
                if token == Token::Keyword(Keyword::In) {
                    let (_, _, named) = self.settle_for_change(memory, false)?;
                    self.save_named(memory, named)?;
                    self.open(memory, Open::WalkHead, 0, NOWHERE)?;
                    self.state = State::Operand;
                } else {
                    self.open(memory, Open::ForInit, 0, 0)?;
                    self.open(memory, Open::Statement, 0, 0)?;
                    self.state = State::Operator;
                    return Ok(Next::Again);
                }
            }
            State::ForTest => {
                self.renew(memory)?;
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
            State::FunctionName { is_statement } => {
                self.has_name = token == Token::Name;
                if is_statement {
                    self.expect_name(memory, token)?;
                    self.declare(memory, lexer, Kind::Function)?;
                    self.end_declaration(self.declared);
                } else if token == Token::Mark(Mark::OpenGroup) {
                    return self.start_function(memory, Region::Expression).map(|()| Next::Done);
                } else {
                    self.expect_name(memory, token)?;
                    self.hash = lexer.hash;
                }
                self.state = State::OpenParams { is_statement };
            }
            State::OpenParams { is_statement } => {
                expect(memory, token, Mark::OpenGroup)?;
                self.start_function(memory, if is_statement { Region::Function } else { Region::Expression })?;
            }
            State::Param => match token {
                Token::Mark(Mark::CloseGroup) => self.end_params(),
                _ => {
                    self.expect_name(memory, token)?;
                    self.declare(memory, lexer, Kind::Parameter)?;
                    self.add_param(memory)?;
                    self.state = State::AfterParam;
                }
            },
            State::AfterParam => match token {
                Token::Mark(Mark::Assign(None)) => {
                    self.frame.has_default = true;
                    let index = self.frame.parameters - 1;
                    self.writer.step(memory, self.before, Step::Given, &[index, u8::MAX, u8::MAX])?;
                    self.save(memory, self.writer.here() as u32 - 2)?;
                    self.open(memory, Open::Default, index, self.declared)?;
                    self.state = State::Operand;
                }
                Token::Mark(Mark::Comma | Mark::CloseGroup) => {
                    self.end_param(memory, self.declared, self.frame.parameters - 1)?;
                    self.state = State::Param;
                    if token == Token::Mark(Mark::CloseGroup) {
                        return Ok(Next::Again);
                    }
                }
                _ => return Err(memory.raise(Fault::Syntax)),
            },
            State::AfterParams => {
                expect(memory, token, Mark::Arrow)?;
                self.state = State::ArrowBody;
            }
            State::OpenBody => {
                expect(memory, token, Mark::OpenBrace)?;
                self.start_body(memory)?;
            }
            State::ArrowBody => {
                if token == Token::Mark(Mark::OpenBrace) {
                    self.start_body(memory)?;
                } else {
                    self.open(memory, Open::Concise, 0, 0)?;
                    self.state = State::Operand;
                    return Ok(Next::Again);
                }
            }
            State::OnlyParam | State::EndStatement | State::EndFunction { .. } | State::Leaving(_) | State::End => {
                return Err(memory.raise(Fault::Syntax));
            }
        }
        Ok(Next::Done)
    }

    fn read_let(&mut self, memory: &mut Memory, token: Token, kind: Kind) -> Result<Next, Raised> {
        if token == Token::Mark(Mark::Assign(None)) {
            self.save_named(memory, self.declared_place)?;
            self.open(memory, Open::Let, kind as u8, self.declared)?;
            self.state = State::Operand;
            return Ok(Next::Done);
        }
        match kind {
            Kind::Const => return Err(memory.raise(Fault::Syntax)),
            Kind::Let => {
                self.emit(memory, Step::Undefined)?;
                self.store(memory, self.declared_place)?;
                self.emit(memory, Step::Drop)?;
            }
            _ => {}
        }
        self.end_declaration(self.declared);
        if token == Token::Mark(Mark::Comma) {
            self.state = State::LetName(kind);
            return Ok(Next::Done);
        }
        self.clear(memory)?;
        self.end_simple(memory, token)
    }

    fn start_statement(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        self.before = self.line;
        // Only where a list of statements goes on, and not after `if` or `while`.
        let can_declare = matches!(self.top().open, Open::File | Open::Block | Open::Function);
        match token {
            Token::Mark(Mark::OpenBrace) => {
                self.clear(memory)?;
                let has_scope = self.open_scope(memory, Region::Block)?;
                self.open(memory, Open::Block, has_scope as u8, 0)?;
            }
            Token::Mark(Mark::CloseBrace) => match self.top().open {
                Open::Block => {
                    if self.close().small != 0 {
                        self.close_scope(memory)?;
                    }
                    self.state = State::EndStatement;
                }
                Open::Function => self.state = State::EndFunction { is_concise: false },
                _ => return Err(memory.raise(Fault::Syntax)),
            },
            Token::Mark(Mark::Semicolon) => self.state = State::EndStatement,
            Token::End => {
                if self.top().open != Open::File {
                    return Err(memory.raise(Fault::Syntax));
                }
                self.close();
                self.emit(memory, Step::End)?;
                self.writer.set(memory, self.frame.body + 2, &[self.frame.most]);
                if self.writer.is_on {
                    self.leave_scope();
                } else {
                    self.tables.close_scope();
                }
                self.state = State::End;
            }
            Token::Keyword(Keyword::Let) if can_declare => self.state = State::LetName(Kind::Let),
            Token::Keyword(Keyword::Const) if can_declare => self.state = State::LetName(Kind::Const),
            Token::Keyword(Keyword::Var) => self.state = State::LetName(Kind::Var),
            Token::Keyword(Keyword::If) => {
                self.open(memory, Open::IfHead, 0, 0)?;
                self.state = State::OpenHead;
            }
            Token::Keyword(Keyword::While) => {
                self.open(memory, Open::WhileHead, 0, self.writer.here())?;
                self.state = State::OpenHead;
            }
            Token::Keyword(Keyword::For) => self.state = State::OpenFor,
            Token::Keyword(Keyword::Function) if can_declare => {
                self.state = State::FunctionName { is_statement: true };
            }
            Token::Keyword(Keyword::Return) => {
                if !self.frame.is_inside {
                    self.emit_byte(memory, Step::Misplaced, 2)?;
                }
                self.state = State::Return;
            }
            Token::Keyword(Keyword::Break | Keyword::Continue) => {
                self.start_jump(memory, token == Token::Keyword(Keyword::Break))?;
            }
            Token::Keyword(Keyword::Try) => self.start_try(memory)?,
            Token::Keyword(Keyword::Throw) => self.state = State::Throw,
            Token::Keyword(Keyword::Let | Keyword::Const | Keyword::Function) => {
                return Err(memory.raise(Fault::Syntax));
            }
            _ => {
                self.open(memory, Open::Statement, 0, 0)?;
                self.state = State::Operand;
                return Ok(Next::Again);
            }
        }
        Ok(Next::Done)
    }

    fn start_operand(&mut self, memory: &mut Memory, lexer: &Lexer, token: Token) -> Result<Next, Raised> {
        self.place = Place::Value;
        self.state = State::Operator;
        // The line of an operand is its own.
        self.before = self.line;
        let unary = match token {
            Token::Name => {
                self.place = Place::Name(self.look_up(memory, lexer)?);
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
            Token::Keyword(Keyword::Constant(value)) => {
                self.emit(
                    memory,
                    match value {
                        Value::TRUE => Step::True,
                        Value::FALSE => Step::False,
                        _ => Step::Null,
                    },
                )?;
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::Function) => {
                self.state = State::FunctionName { is_statement: false };
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::New) => {
                self.open(memory, Open::New, 0, 0)?;
                self.state = State::Operand;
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
                if self.writer.is_on && self.tables.next_scope(self.at) == Some(Region::Arrow) {
                    self.has_name = false;
                    self.start_function(memory, Region::Arrow)?;
                    return Ok(Next::Done);
                }
                let has_scope = self.open_scope(memory, Region::Group)?;
                self.open(memory, Open::Group, if has_scope { HAS_SCOPE } else { 0 }, 0)?;
                self.state = State::OperandOrClose;
                return Ok(Next::Done);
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
        if self.place == Place::Arrow {
            return self.end_operand(memory, token);
        }
        if let Place::Name(_) = self.place {
            let top = self.top();
            match token {
                Token::Mark(Mark::Arrow) if !self.is_new_line && top.open <= Open::Assign => {
                    self.place = Place::Value;
                    self.has_name = true;
                    self.start_function(memory, Region::Arrow)?;
                    return Ok(Next::Done);
                }
                Token::Mark(mark @ (Mark::Comma | Mark::CloseGroup | Mark::Assign(None)))
                    if top.open == Open::Group && !self.writer.is_on =>
                {
                    let is_assigned = mark == Mark::Assign(None);
                    let flags = Name::CANDIDATE | if is_assigned { Name::PENDING } else { 0 };
                    let index = told(memory, self.tables.add_use(self.hash, flags))?;
                    self.close();
                    let has_default = if is_assigned { HAS_DEFAULT } else { 0 };
                    self.open(memory, Open::Group, top.small | FITS | has_default, 0)?;
                    self.place = Place::Value;
                    if is_assigned {
                        self.save(memory, NOWHERE as u32)?;
                        self.open(memory, Open::Default, 0, index)?;
                        return Ok(Next::Done);
                    }
                }
                _ => {}
            }
        }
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
                let is_new = self.top().open == Open::New;
                match self.place {
                    _ if is_new => {
                        self.close();
                        self.settle(memory)?;
                    }
                    Place::Field(name) => self.emit_half(memory, Step::Method, name)?,
                    Place::Index => self.emit(memory, Step::MethodIndex)?,
                    _ => {
                        self.settle(memory)?;
                        self.emit(memory, Step::Under)?;
                    }
                }
                self.open(memory, Open::Call, 0, is_new as u16)?;
                self.state = State::OperandOrClose;
            }
            Token::Mark(Mark::Count { down }) if !self.is_new_line => {
                self.emit_count(memory, down, true)?;
                self.state = State::Operator;
            }
            Token::Mark(Mark::Binary(step)) => return self.start_binary(memory, step),
            Token::Keyword(Keyword::InstanceOf) => return self.start_binary(memory, Step::InstanceOf),
            Token::Mark(mark @ (Mark::And | Mark::Or)) => {
                let (step, level) = if mark == Mark::And { (Step::And, AND) } else { (Step::Or, OR) };
                if self.end_operation(memory, level)? {
                    return Ok(Next::Again);
                }
                let end = self.jump(memory, step, NOWHERE)?;
                self.open(memory, Open::Both, level, end)?;
            }
            Token::Mark(Mark::Question) => {
                if self.end_operation(memory, OR)? {
                    return Ok(Next::Again);
                }
                let other = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.open(memory, Open::Choice, 0, other)?;
            }
            Token::Mark(Mark::Assign(step)) => {
                if self.top().open > Open::Assign {
                    return Err(memory.raise(Fault::Syntax));
                }
                let (below, name, named) = self.settle_for_change(memory, step.is_some())?;
                let step = step.map_or(0, |step| step as u8 - Step::Multiply as u8 + 1);
                self.save_named(memory, named)?;
                self.open(memory, Open::Assign, below << 6 | step, name)?;
            }
            _ => return self.end_operand(memory, token),
        }
        Ok(Next::Done)
    }

    fn start_binary(&mut self, memory: &mut Memory, step: Step) -> Result<Next, Raised> {
        if self.end_operation(memory, level(step))? {
            return Ok(Next::Again);
        }
        self.open(memory, Open::Binary, step as u8, 0)?;
        self.state = State::Operand;
        Ok(Next::Done)
    }

    /// The expression ends here, and what it stands in goes on.
    fn end_operand(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        if self.end_operation(memory, ANY)? {
            return Ok(Next::Again);
        }
        let context = self.top();
        match (context.open, token) {
            (Open::Statement | Open::ForStep, Token::Mark(Mark::Comma)) => {
                self.emit(memory, Step::Drop)?;
                self.state = State::Operand;
            }
            (Open::Statement, _) => {
                self.discard(memory)?;
                self.close();
                return self.end_simple(memory, token);
            }
            (Open::Let, _) => {
                self.close();
                let named = self.saved_named();
                self.store(memory, named)?;
                self.discard(memory)?;
                self.end_declaration(context.at);
                if token == Token::Mark(Mark::Comma) {
                    self.state = State::LetName(match context.small {
                        kind if kind == Kind::Const as u8 => Kind::Const,
                        kind if kind == Kind::Var as u8 => Kind::Var,
                        _ => Kind::Let,
                    });
                } else {
                    return self.end_simple(memory, token);
                }
            }
            (Open::Return, _) => {
                self.close();
                self.start_return(memory)?;
                return Ok(Next::Again);
            }
            (Open::Throw, _) => {
                self.close();
                self.emit(memory, Step::Throw)?;
                return self.end_simple(memory, token);
            }
            (Open::Concise, _) => {
                self.emit(memory, Step::Return)?;
                self.close();
                self.state = State::EndFunction { is_concise: true };
                return Ok(Next::Again);
            }
            (Open::Default, Token::Mark(Mark::Comma | Mark::CloseGroup)) => {
                self.close();
                let over = self.tables.pop() as u16;
                if self.top().open == Open::Group {
                    self.end_declaration(context.at);
                    self.state = State::Operator;
                } else {
                    self.emit_byte(memory, Step::SetArgument, context.small)?;
                    self.emit(memory, Step::Drop)?;
                    self.writer.land(memory, over);
                    self.declared = context.at;
                    self.state = State::AfterParam;
                }
                return Ok(Next::Again);
            }
            (Open::Group, Token::Mark(Mark::Comma | Mark::CloseGroup)) => {
                self.close();
                let is_value = if context.small & FITS == 0 { IS_VALUE } else { 0 };
                self.open(memory, Open::Group, context.small & !FITS | is_value, 0)?;
                if token == Token::Mark(Mark::Comma) {
                    self.emit(memory, Step::Drop)?;
                    self.state = State::OperandOrClose;
                } else {
                    self.state = State::AfterGroup;
                }
            }
            (Open::Call, Token::Mark(Mark::Comma | Mark::CloseGroup)) => {
                self.close();
                let count = context.small.checked_add(1).ok_or_else(|| memory.raise(Fault::TooLarge))?;
                self.open(memory, Open::Call, count, context.at)?;
                self.state = State::OperandOrClose;
                if token == Token::Mark(Mark::CloseGroup) {
                    self.end_call(memory)?;
                }
            }
            (Open::Index, Token::Mark(Mark::CloseIndex)) => {
                self.close();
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
                self.close();
                self.state = if token == Token::Mark(Mark::Comma) { State::Key } else { State::Operator };
            }
            (Open::IfHead, Token::Mark(Mark::CloseGroup)) => {
                self.close();
                self.clear(memory)?;
                let other = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.open(memory, Open::If, 0, other)?;
                self.state = State::Statement;
            }
            (Open::WhileHead, Token::Mark(Mark::CloseGroup)) => {
                self.close();
                let end = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.start_loop(memory, Around::Loop, end, context.at, false)?;
            }
            (Open::ForTest, Token::Mark(Mark::Semicolon)) => {
                self.close();
                let end = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.start_step(memory, end, context.at)?;
            }
            (Open::ForStep, Token::Mark(Mark::CloseGroup)) => {
                self.emit(memory, Step::Drop)?;
                self.end_step(memory)?;
            }
            (Open::WalkHead, Token::Mark(Mark::CloseGroup)) => {
                self.close();
                let named = self.saved_named();
                if context.at != NOWHERE {
                    self.end_declaration(context.at);
                }
                self.emit(memory, Step::Walk)?;
                let next = self.writer.here();
                let end = self.jump(memory, Step::NextKey, NOWHERE)?;
                self.renew(memory)?;
                self.store(memory, named)?;
                self.emit(memory, Step::Drop)?;
                self.start_loop(memory, Around::In, end, next, true)?;
            }
            (Open::Choice, Token::Mark(Mark::Colon)) => {
                self.close();
                let end = self.jump(memory, Step::Jump, NOWHERE)?;
                self.writer.land(memory, context.at);
                self.open(memory, Open::Otherwise, 0, end)?;
                self.state = State::Operand;
            }
            _ => return Err(memory.raise(Fault::Syntax)),
        }
        Ok(Next::Done)
    }

    /// After a bracket. An arrow makes it the parameters of a function.
    fn end_group(&mut self, memory: &mut Memory, token: Token) -> Result<Next, Raised> {
        let small = self.close().small;
        if token == Token::Mark(Mark::Arrow) {
            // The second time it was known before.
            if self.writer.is_on || self.is_new_line || small & IS_VALUE != 0 || self.top().open > Open::Assign {
                return Err(memory.raise(Fault::Syntax));
            }
            told(memory, self.tables.become_arrow())?;
            self.save_function(memory, Region::Arrow)?;
            self.frame.has_default = small & HAS_DEFAULT != 0;
            self.state = State::ArrowBody;
            return Ok(Next::Done);
        }
        if small & IS_PARAMETERS != 0 {
            return Err(memory.raise(Fault::Syntax));
        }
        if small & HAS_SCOPE != 0 {
            self.close_scope(memory)?;
        }
        self.place = Place::Value;
        self.state = State::Operator;
        Ok(Next::Again)
    }

    fn end_call(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let context = self.close();
        self.emit_byte(memory, if context.at != 0 { Step::New } else { Step::Call }, context.small)?;
        self.place = Place::Value;
        self.state = State::Operator;
        Ok(())
    }

    /// The next turn of a `for` has names of its own, if something keeps them.
    fn renew(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let is_entered = self.tables.below(0) != 0 && self.tables.get(self.tables.scope).is_entered;
        if is_entered { self.emit(memory, Step::Renew) } else { Ok(()) }
    }

    /// The step of a `for` stands before its body, and runs after it.
    fn start_step(&mut self, memory: &mut Memory, end: u16, test: u16) -> Result<(), Raised> {
        let body = self.jump(memory, Step::Jump, NOWHERE)?;
        let step = self.writer.here();
        self.renew(memory)?;
        self.save(memory, end as u32)?;
        self.save(memory, body as u32 | (step as u32) << 16)?;
        self.open(memory, Open::ForStep, 0, test)?;
        self.state = State::ForStep;
        Ok(())
    }

    fn end_step(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let test = self.close().at;
        let places = self.tables.pop();
        let (body, step) = (places as u16, (places >> 16) as u16);
        let end = self.tables.pop() as u16;
        self.emit_half(memory, Step::Jump, test)?;
        self.writer.land(memory, body);
        self.start_loop(memory, Around::Loop, end, step, true)
    }

    // Functions.

    /// The token opens the parameters of a function, or is the arrow after the only one.
    fn start_function(&mut self, memory: &mut Memory, region: Region) -> Result<(), Raised> {
        if region == Region::Function {
            self.save_named(memory, self.declared_place)?;
        }
        let name = self.hash;
        if self.writer.is_on {
            if self.tables.next_scope(self.at) != Some(region) {
                return Err(memory.raise(Fault::Changed));
            }
            self.save_function(memory, region)?;
        } else {
            told(memory, self.tables.open_scope(region, self.at))?;
            self.save_function(memory, region)?;
        }
        self.state = State::Param;
        if !self.has_name || region == Region::Function {
            return Ok(());
        }
        if region == Region::Expression {
            if !self.writer.is_on {
                told(memory, self.tables.declare(name, Kind::Itself, 0))?;
            }
            return Ok(());
        }
        if self.writer.is_on {
            let Some((index, _, _)) = self.tables.find(name) else { return Err(memory.raise(Fault::Changed)) };
            self.declared = index as u16;
        } else {
            self.declared = told(memory, self.tables.declare(name, Kind::Parameter, Name::PENDING))?;
        }
        self.state = State::OnlyParam;
        Ok(())
    }

    /// Puts away what is known about the function around this one, whose code begins.
    fn save_function(&mut self, memory: &mut Memory, region: Region) -> Result<(), Raised> {
        let end = match region {
            Region::Function => self.jump(memory, Step::Jump, NOWHERE)?,
            Region::Arrow => self.jump(memory, Step::Arrow, NOWHERE)?,
            _ => self.jump(memory, Step::Function, NOWHERE)?,
        };
        if self.writer.is_on && region == Region::Function {
            self.write_closure(memory);
        }
        self.save_frame(memory)?;
        let flow = self.frame.flow;
        self.frame = Frame { body: self.writer.here(), is_inside: true, flow, ..Frame::default() };
        self.writer.step(memory, self.before, Step::Body, &[0, 0])?;
        if self.writer.is_on {
            self.enter_scope(memory)?;
        }
        let small = match region {
            Region::Function => IS_STATEMENT,
            Region::Arrow => IS_ARROW,
            _ => 0,
        };
        self.open(memory, Open::Function, small, end)
    }

    /// The function that was declared starts here. It is made where its scope starts.
    fn write_closure(&mut self, memory: &mut Memory) {
        let scope = self.tables.get(self.tables.scope);
        let mut at = scope.code;
        for index in scope.names..self.declared {
            let name = self.tables.name(index as usize);
            self.tables.work += 1;
            if name.kind == Kind::Function {
                at += 4 + self.first_size(index);
            }
        }
        self.writer.set(memory, at + 1, &self.writer.here().to_le_bytes());
        if self.is_apart && self.is_top(self.declared as usize) {
            self.writer.set(memory, at + 4, &self.declared_place.text.to_le_bytes());
        }
    }

    /// The bytes of the step that gives a name its first value.
    fn first_size(&self, index: u16) -> u16 {
        match self.first(index as usize, 0).home {
            Home::Outer(_) => 1 + Step::SetOuter.size() as u16,
            Home::Local => 1 + Step::SetLocal.size() as u16,
            _ => 1 + Step::InitFile.size() as u16,
        }
    }

    fn add_param(&mut self, memory: &Memory) -> Result<(), Raised> {
        let index = self.frame.parameters;
        self.frame.parameters = index.checked_add(1).ok_or_else(|| memory.raise(Fault::TooLarge))?;
        if self.writer.is_on {
            let mut name = self.tables.name(self.declared as usize);
            if name.kind == Kind::Parameter && !name.is(Name::CAPTURED) {
                name.slot = index as u16;
                self.tables.set_name(self.declared as usize, name);
            }
        }
        Ok(())
    }

    /// A parameter has its value, and goes to where it lives.
    fn end_param(&mut self, memory: &mut Memory, record: u16, index: u8) -> Result<(), Raised> {
        if self.writer.is_on {
            let name = self.tables.name(record as usize);
            if name.kind == Kind::Parameter && name.is(Name::CAPTURED) {
                self.emit_byte(memory, Step::Argument, index)?;
                self.put_first(memory, record as usize)?;
            }
        }
        self.end_declaration(record);
        Ok(())
    }

    fn end_params(&mut self) {
        self.state = if self.top().small & IS_ARROW != 0 { State::AfterParams } else { State::OpenBody };
    }

    fn start_body(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.frame.has_default {
            // The context of the function has to stay on the top.
            let context = self.close();
            self.open_scope(memory, Region::Body)?;
            self.save(memory, context.to_word())?;
        }
        self.state = State::Statement;
        Ok(())
    }

    fn end_function(&mut self, memory: &mut Memory, is_concise: bool) -> Result<(), Raised> {
        let is_on = self.writer.is_on;
        if self.tables.get(self.tables.scope).region == Region::Body {
            if is_on {
                let context = self.close();
                self.leave_scope();
                self.save(memory, context.to_word())?;
            } else {
                self.tables.close_scope();
            }
            return Ok(());
        }
        if !is_concise {
            self.before = self.line;
            self.emit(memory, Step::Undefined)?;
            self.emit(memory, Step::Return)?;
        }
        self.writer.set(memory, self.frame.body + 1, &[self.frame.parameters, self.frame.most]);
        let context = self.close();
        if is_on {
            self.leave_scope();
        } else {
            self.tables.close_scope();
        }
        self.restore_frame();
        self.writer.land(memory, context.at);
        if context.small & IS_STATEMENT != 0 {
            let named = self.saved_named();
            if !self.frame.is_inside {
                self.load(memory, named)?;
                self.emit(memory, Step::Result)?;
            }
            self.state = State::EndStatement;
        } else {
            self.place = if context.small & IS_ARROW != 0 { Place::Arrow } else { Place::Value };
            self.state = State::Operator;
        }
        Ok(())
    }
}
