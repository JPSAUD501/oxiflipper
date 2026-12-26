// SPDX-License-Identifier: GPL-3.0-only

//! Statements, and how a jump leaves them.

use super::pattern::Whose;
use super::*;
use crate::code::Function;
use crate::fault::Missing;

// Of a statement: it has only started.
pub(super) const START: u8 = 1;

// Of the cases of a `switch`.
const HAS_SCOPE: u8 = 1;
const HAS_CASE: u8 = 2;
const HAS_DEFAULT: u8 = 4;

// Of a `try`: what there is, and which block is read.
const CATCHES: u8 = 1;
const ENDS: u8 = 2;
const IN_CATCH: u8 = 4;
const IN_FINALLY: u8 = 8;

// Of the head of a `for`.
const IS_AWAIT: u32 = 2;

// Of the loops over many values.
pub(super) const IN: u8 = 0;
pub(super) const OF: u8 = 1;
pub(super) const AWAIT_OF: u8 = 2;
const IS_PATTERN: u8 = 4;

/// What a jump can leave, or go to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Around {
    Loop,
    /// With what is left of the keys on the stack.
    In,
    /// With the iterator on the stack.
    Of,
    AwaitOf,
    /// With the value on the stack.
    Switch,
    Label,
    /// Where an error goes to a `catch`.
    Try,
    /// Where everything goes to a `finally`.
    Finally,
    /// In the `finally`, with an error and the way back on the stack.
    InFinally,
}

const AROUND: [Around; 9] = [
    Around::Loop,
    Around::In,
    Around::Of,
    Around::AwaitOf,
    Around::Switch,
    Around::Label,
    Around::Try,
    Around::Finally,
    Around::InFinally,
];

/// Something around the statements that are read, in four words of the stack.
#[derive(Clone, Copy)]
struct Flow {
    around: Around,
    /// The scopes that were entered since.
    scopes: u8,
    /// The chain of jumps to the end, and how many are in it. The ones after them jump to the last of those.
    breaks: u16,
    break_count: u8,
    /// Where `continue` goes, or a chain of jumps as well. Of a `try`, the place to fill in where an error goes.
    nexts: u16,
    next_count: u8,
    /// The one around it.
    outer: u16,
    /// Of a `finally`: where the value of a `return` waits.
    slot: u8,
    /// What a label is known by. Of a `finally`, the chain of jumps to it.
    label: u32,
}

const FLOW: usize = 4;
/// How many jumps are in a chain at most. The token that ends the loop fills them all in.
const MOST_JUMPS: u8 = 254;
/// The place is known, and no chain.
const KNOWN: u8 = 255;

impl Flow {
    const NEW: Self = Self {
        around: Around::Loop,
        scopes: 0,
        breaks: NOWHERE,
        break_count: 0,
        nexts: NOWHERE,
        next_count: 0,
        outer: 0,
        slot: 0,
        label: NOWHERE as u32,
    };

    fn to_words(self) -> [u32; FLOW] {
        [
            u32::from_le_bytes([self.around as u8, self.scopes, self.break_count, self.next_count]),
            self.breaks as u32 | (self.nexts as u32) << 16,
            self.outer as u32 | (self.slot as u32) << 16,
            self.label,
        ]
    }

    fn from_words([first, places, outer, label]: [u32; FLOW]) -> Self {
        let [around, scopes, break_count, next_count] = first.to_le_bytes();
        Self {
            around: AROUND.get(around as usize).copied().unwrap_or(Around::Loop),
            scopes,
            breaks: places as u16,
            break_count,
            nexts: (places >> 16) as u16,
            next_count,
            outer: outer as u16,
            slot: (outer >> 16) as u8,
            label,
        }
    }

    fn is_loop(self) -> bool {
        matches!(self.around, Around::Loop | Around::In | Around::Of | Around::AwaitOf)
    }
}

/// A jump out of one [`Flow`] after the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Exit {
    /// The next one, and the one that it goes to. A `return` leaves them all.
    at: u16,
    to: u16,
    is_break: bool,
}

impl<G: Grammar> Parser<'_, G> {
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
    pub(super) fn count_scope(&mut self, memory: &Memory, is_entered: bool) -> Result<(), Raised> {
        if self.flow == 0 {
            return Ok(());
        }
        let mut flow = self.flow(self.flow);
        let scopes = if is_entered { flow.scopes.checked_add(1) } else { flow.scopes.checked_sub(1) };
        flow.scopes = scopes.ok_or_else(|| memory.raise(Fault::TooLarge))?;
        self.set_flow(self.flow, flow);
        Ok(())
    }

    /// Where a `break` or a `continue` goes, if there is anything.
    fn find_flow(&mut self, memory: &Memory, label: Option<u32>, is_break: bool) -> Result<u16, Raised> {
        let (mut at, mut inner) = (self.flow, 0);
        while at != 0 {
            let flow = self.flow(at);
            self.tables.work += 1;
            match label {
                None if flow.is_loop() || is_break && flow.around == Around::Switch => return Ok(at),
                Some(label) if flow.around == Around::Label && flow.label == label => {
                    // Only a loop has a next turn.
                    return if is_break {
                        Ok(at)
                    } else if inner != 0 {
                        Ok(inner)
                    } else {
                        wrong(memory)
                    };
                }
                _ => {}
            }
            if flow.is_loop() {
                inner = at;
            } else if flow.around != Around::Label {
                inner = 0;
            }
            at = flow.outer;
        }
        if label.is_some() { wrong(memory) } else { Ok(0) }
    }

    fn start_jump(&mut self, memory: &mut Memory, label: Option<u32>, is_break: bool) -> Result<(), Raised> {
        let to = self.find_flow(memory, label, is_break)?;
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
    pub(super) fn start_return(&mut self, memory: &mut Memory, has_value: bool) -> Result<(), Raised> {
        const WAITS: u8 = Function::ASYNC | Function::GENERATOR;
        if has_value && self.frame.kind & WAITS == WAITS {
            self.emit(memory, Step::Await)?;
        }
        self.state = State::Semicolon;
        let mut at = self.flow;
        while at != 0 {
            let flow = self.flow(at);
            self.tables.work += 1;
            if matches!(flow.around, Around::Of | Around::AwaitOf | Around::Finally) {
                self.state = State::Leaving(Exit { at: self.flow, to: 0, is_break: false });
                return Ok(());
            }
            at = flow.outer;
        }
        self.emit(memory, Step::Return)
    }

    /// Leaves one of the things around a jump, or gets there.
    pub(super) fn leave_some(&mut self, memory: &mut Memory, exit: Exit) -> Result<(), Raised> {
        if exit.at == 0 {
            self.state = State::Semicolon;
            return self.emit(memory, Step::Return);
        }
        let mut flow = self.flow(exit.at);
        if flow.scopes > 0 {
            self.emit_byte(memory, Step::Leave, flow.scopes)?;
        }
        if exit.at == exit.to {
            let (chain, count) =
                if exit.is_break { (flow.breaks, flow.break_count) } else { (flow.nexts, flow.next_count) };
            if count == KNOWN {
                self.emit_half(memory, Step::Jump, chain)?;
            } else if count == MOST_JUMPS {
                self.emit_half(memory, Step::Jump, chain.wrapping_sub(1))?;
            } else {
                let chain = self.jump(memory, Step::Jump, chain)?;
                if exit.is_break {
                    (flow.breaks, flow.break_count) = (chain, count + 1);
                } else {
                    (flow.nexts, flow.next_count) = (chain, count + 1);
                }
                self.set_flow(exit.at, flow);
            }
            self.state = State::Semicolon;
            return Ok(());
        }
        let is_return = exit.to == 0;
        let is_pair = matches!(flow.around, Around::In | Around::Of | Around::AwaitOf | Around::InFinally);
        if is_return && is_pair {
            self.emit(memory, Step::Turn)?;
        }
        match flow.around {
            Around::Loop | Around::Label => {}
            Around::In | Around::Of | Around::AwaitOf | Around::InFinally => self.drop_loop(memory, flow.around)?,
            Around::Switch => {
                if is_return {
                    self.emit(memory, Step::Swap)?;
                }
                self.emit(memory, Step::Drop)?;
            }
            Around::Try => self.emit(memory, Step::EndTry)?,
            Around::Finally => {
                if is_return {
                    self.emit_byte(memory, Step::SetLocal, flow.slot)?;
                    self.emit(memory, Step::Drop)?;
                }
                flow.label = self.go_aside(memory, flow.label as u16)? as u32;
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
        match around {
            Around::In | Around::InFinally => {
                self.emit(memory, Step::Drop)?;
                self.emit(memory, Step::Drop)
            }
            Around::Of => self.emit(memory, Step::CloseIterator),
            Around::AwaitOf => {
                self.emit(memory, Step::CloseAsync)?;
                self.emit(memory, Step::Await)?;
                self.emit(memory, Step::Closed)
            }
            _ => Ok(()),
        }
    }

    /// Leaves a `try` without an error, and runs its `finally`.
    fn go_aside(&mut self, memory: &mut Memory, chain: u16) -> Result<u16, Raised> {
        self.emit(memory, Step::EndTry)?;
        self.emit(memory, Step::Undefined)?;
        let chain = self.jump(memory, Step::Aside, chain)?;
        self.emit(memory, Step::Drop)?;
        Ok(chain)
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
        self.start_flow(memory, Flow { around, breaks, nexts: next, next_count: KNOWN, ..Flow::NEW })?;
        self.state = State::Statement;
        self.open(memory, Open::Loop, has_head as u8, next)
    }

    /// Ends one of the things that waited for the end of a statement.
    pub(super) fn end_statement(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let context = self.top();
        match context.open {
            Open::If => self.state = State::AfterIf,
            Open::Do => self.state = State::AfterDo,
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
            Open::Label => {
                self.close();
                let flow = self.end_flow();
                self.writer.land(memory, flow.breaks);
            }
            Open::Loop => {
                self.close();
                self.emit_half(memory, Step::Jump, context.at)?;
                let flow = self.end_flow();
                self.writer.land(memory, flow.breaks);
                self.drop_loop(memory, flow.around)?;
                if context.small != 0 && self.tables.pop() & 1 != 0 {
                    self.close_scope(memory)?;
                }
                self.clear(memory)?;
            }
            open => {
                if matches!(open, Open::File | Open::Space) {
                    self.exports = Exports::No;
                }
                self.state = State::Statement;
            }
        }
        Ok(())
    }

    pub(super) fn can_declare(&self) -> bool {
        // Only where a list of statements goes on, and not after `if` or `while`.
        self.top().open <= Open::StaticBlock
    }

    fn start_statement(&mut self, memory: &mut Memory, token: Token) -> Turn {
        self.before = self.spot.line;
        let can_declare = self.can_declare();
        let top = self.top();
        if top.open == Open::Switch {
            let is_label = matches!(token, Token::Keyword(Keyword::Case | Keyword::Default));
            if is_label || token == Token::Mark(Mark::CloseBrace) {
                return self.end_case(memory, token);
            } else if top.small & HAS_CASE == 0 {
                return wrong(memory);
            }
        }
        if self.starts_erased(memory, token)? {
            return Ok(Next::Done);
        }
        let is_plain = matches!(
            token,
            Token::Mark(Mark::CloseBrace | Mark::Semicolon) | Token::Keyword(Keyword::Import | Keyword::Export)
        );
        if top.open == Open::Space && !(is_plain && self.exports == Exports::No) {
            self.add_flags(0, super::space::HAS_CODE);
        }
        match token {
            Token::Mark(Mark::OpenBrace) => {
                self.clear(memory)?;
                self.open_block(memory)?;
            }
            Token::Mark(Mark::CloseBrace) => match top.open {
                Open::Block => {
                    if self.close().small != 0 {
                        self.close_scope(memory)?;
                    }
                    self.state = State::EndStatement;
                }
                Open::StaticBlock => self.end_static_block(memory)?,
                Open::Space => self.state = State::EndSpace,
                Open::Function => self.state = State::EndFunction { is_concise: false },
                _ => return wrong(memory),
            },
            Token::Mark(Mark::Semicolon) => self.state = State::EndStatement,
            Token::End => {
                if top.open != Open::File {
                    return wrong(memory);
                }
                self.close();
                self.emit(memory, Step::End)?;
                self.end_file(memory)?;
                self.state = State::End;
            }
            Token::Keyword(Keyword::Let) if can_declare => self.state = State::LetName(Kind::Let),
            Token::Keyword(Keyword::Const) if can_declare => self.state = State::LetName(Kind::Const),
            Token::Keyword(Keyword::Var) => self.state = State::LetName(Kind::Var),
            Token::Keyword(Keyword::Class) if can_declare => self.state = State::ClassName { is_statement: true },
            Token::Keyword(Keyword::Function) if can_declare => {
                self.state = State::FunctionWord { is_statement: true, kind: 0 };
            }
            Token::Keyword(Keyword::Import) => self.state = State::Import,
            Token::Keyword(Keyword::Export)
                if matches!(top.open, Open::File | Open::Space) && self.exports == Exports::No =>
            {
                self.state = State::Export;
            }
            Token::Keyword(Keyword::Enum) if G::HAS_TYPES && can_declare => {
                self.state = State::SpaceName { is_enum: true, is_inside: false };
            }
            Token::Keyword(Keyword::If) => {
                self.open(memory, Open::IfHead, 0, 0)?;
                self.state = State::OpenHead;
            }
            Token::Keyword(Keyword::While) => {
                self.open(memory, Open::WhileHead, 0, self.writer.here())?;
                self.state = State::OpenHead;
            }
            Token::Keyword(Keyword::Do) => {
                self.start_flow(memory, Flow::NEW)?;
                self.open(memory, Open::Do, 0, self.writer.here())?;
            }
            Token::Keyword(Keyword::For) => self.state = State::AfterFor,
            Token::Keyword(Keyword::Switch) => {
                self.open(memory, Open::SwitchHead, 0, 0)?;
                self.state = State::OpenHead;
            }
            Token::Keyword(Keyword::Try) => self.start_try(memory)?,
            Token::Keyword(Keyword::Throw) => {
                self.open(memory, Open::Throw, 0, 0)?;
                self.state = State::Operand;
            }
            Token::Keyword(Keyword::Return) => {
                if !self.frame.is(Frame::IS_INSIDE) {
                    self.emit_byte(memory, Step::Misplaced, 2)?;
                } else if self.frame.body == 0 {
                    // The code of a class is no function.
                    return wrong(memory);
                }
                self.state = State::Return;
            }
            Token::Keyword(word @ (Keyword::Break | Keyword::Continue)) => {
                self.state = State::JumpLabel(word == Keyword::Break);
            }
            Token::Keyword(Keyword::Debugger) => self.state = State::Semicolon,
            Token::Keyword(Keyword::With) => return Err(memory.raise(Fault::Unsupported(Missing::With))),
            Token::Mark(Mark::At) => return Err(memory.raise(Fault::Unsupported(Missing::Decorator))),
            Token::Keyword(Keyword::Let | Keyword::Const | Keyword::Function | Keyword::Class) => return wrong(memory),
            _ => {
                self.open(memory, Open::Statement, START, 0)?;
                self.state = State::Operand;
                return Ok(Next::Again);
            }
        }
        Ok(Next::Done)
    }

    fn open_block(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let has_scope = self.open_scope(memory, Region::Block)?;
        self.state = State::Statement;
        self.open(memory, Open::Block, has_scope as u8, 0)
    }

    fn end_file(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.write_frame(memory);
        if self.writer.is_on {
            self.leave_scope();
        } else {
            self.tables.close_scope();
        }
        Ok(())
    }

    /// `name:` at the start of a statement.
    pub(super) fn start_label(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.close();
        let label = self.hash.short();
        let mut at = self.flow;
        while at != 0 {
            let flow = self.flow(at);
            self.tables.work += 1;
            if flow.around == Around::Label && flow.label == label {
                return wrong(memory);
            }
            at = flow.outer;
        }
        self.start_flow(memory, Flow { around: Around::Label, label, ..Flow::NEW })?;
        self.place = Place::Value;
        self.state = State::Statement;
        self.open(memory, Open::Label, 0, 0)
    }

    pub(super) fn read_statement(&mut self, memory: &mut Memory, token: Token) -> Turn {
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
            State::AfterDo => {
                let context = self.top();
                if token != Token::Keyword(Keyword::While) {
                    return wrong(memory);
                }
                self.writer.land(memory, self.flow(self.flow).nexts);
                self.set_top(Context { open: Open::DoHead, ..context });
                self.state = State::OpenHead;
            }
            State::EndDo => {
                self.state = State::EndStatement;
                return Ok(if token == Token::Mark(Mark::Semicolon) { Next::Done } else { Next::Again });
            }
            State::AfterTry => return self.after_try(memory, token),
            State::OpenBlock => {
                expect(memory, token, Mark::OpenBrace)?;
                if self.top().open == Open::Block {
                    // That of a `catch` has its scope since the name of the error.
                    self.state = State::Statement;
                } else {
                    self.open_block(memory)?;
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
                if self.starts_pattern(memory, token, Whose::Catch, Kind::Let)? {
                    return Ok(Next::Done);
                }
                self.expect_name(memory, token)?;
                self.declare(memory, Kind::Catch)?;
                self.store(memory, self.declared_place)?;
                self.emit(memory, Step::Drop)?;
                self.end_declaration(self.declared);
                self.state = State::CatchClose;
            }
            State::CatchClose => {
                if self.starts_type(memory, token)? {
                    return Ok(Next::Done);
                }
                expect(memory, token, Mark::CloseGroup)?;
                self.state = State::OpenBlock;
            }
            State::OpenCases => {
                expect(memory, token, Mark::OpenBrace)?;
                self.start_flow(memory, Flow { around: Around::Switch, ..Flow::NEW })?;
                let has_scope = self.open_scope(memory, Region::Switch)?;
                self.save(memory, NOWHERE as u32)?;
                self.open(memory, Open::Switch, if has_scope { HAS_SCOPE } else { 0 }, NOWHERE)?;
                self.state = State::Statement;
            }
            State::CaseColon => {
                expect(memory, token, Mark::Colon)?;
                self.state = State::Statement;
            }
            State::JumpLabel(is_break) => {
                if matches!(token, Token::Name(_)) && !self.spot.is_new_line {
                    self.start_jump(memory, Some(self.word.short()), is_break)?;
                } else {
                    self.start_jump(memory, None, is_break)?;
                    return Ok(Next::Again);
                }
            }
            State::Semicolon => return self.end_simple(memory, token),
            State::OpenHead => {
                expect(memory, token, Mark::OpenGroup)?;
                self.state = State::Operand;
            }
            State::LetName(kind) => {
                if self.starts_pattern(memory, token, Whose::Let, kind)? {
                    return Ok(Next::Done);
                }
                let is_enum = G::HAS_TYPES && kind == Kind::Const && token == Token::Keyword(Keyword::Enum);
                if is_enum && self.can_declare() {
                    self.state = State::SpaceName { is_enum, is_inside: false };
                    return Ok(Next::Done);
                }
                self.expect_name(memory, token)?;
                self.declare(memory, kind)?;
                self.state = if self.top().open == Open::ForHead { State::ForLet(kind) } else { State::Let(kind) };
            }
            State::Let(kind) => return self.read_let(memory, token, kind),
            State::Return => {
                self.open(memory, Open::Return, 0, 0)?;
                let is_empty = matches!(token, Token::End | Token::Mark(Mark::Semicolon | Mark::CloseBrace));
                if is_empty || self.spot.is_new_line {
                    self.close();
                    self.emit(memory, Step::Undefined)?;
                    self.start_return(memory, false)?;
                } else {
                    self.state = State::Operand;
                }
                return Ok(Next::Again);
            }
            _ => return self.read_for(memory, token),
        }
        Ok(Next::Done)
    }

    fn read_let(&mut self, memory: &mut Memory, token: Token, kind: Kind) -> Turn {
        // `let a!: number`
        if self.starts_type(memory, token)? || G::HAS_TYPES && token == Token::Mark(Mark::Not) {
            return Ok(Next::Done);
        }
        if token == Token::Mark(Mark::Assign(None)) {
            self.save_named(memory, self.declared_place)?;
            self.open(memory, Open::Let, kind as u8, self.declared)?;
            self.next_hint = (self.declared_place.text, self.declared);
            self.state = State::Operand;
            return Ok(Next::Done);
        }
        match kind {
            Kind::Const => return wrong(memory),
            // Of a `namespace`: the object gets no field yet.
            Kind::Let if !matches!(self.declared_place.home, Home::Member(_)) => {
                self.emit(memory, Step::Undefined)?;
                self.store(memory, self.declared_place)?;
                self.emit(memory, Step::Drop)?;
            }
            _ => {}
        }
        self.end_declaration(self.declared);
        if token != Token::Mark(Mark::Comma) {
            self.clear(memory)?;
        }
        self.end_let(memory, token, kind)
    }

    /// A name of a `let` has its value, and another one can follow.
    pub(super) fn end_let(&mut self, memory: &mut Memory, token: Token, kind: Kind) -> Turn {
        if token != Token::Mark(Mark::Comma) {
            return self.end_simple(memory, token);
        }
        let top = self.top();
        if top.open == Open::ForHead {
            self.set_top(Context { small: 1, ..top });
        }
        self.state = State::LetName(kind);
        Ok(Next::Done)
    }

    // `switch`.

    /// Before `case`, `default` or the end. The tests stand between the statements, each of which jumps over the next one.
    fn end_case(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let mut top = self.top();
        match token {
            Token::Keyword(Keyword::Case) => {
                let mut over = NOWHERE;
                if top.small & HAS_CASE != 0 {
                    over = self.jump(memory, Step::Jump, NOWHERE)?;
                    self.writer.land(memory, top.at);
                }
                top.small |= HAS_CASE;
                self.set_top(top);
                self.emit(memory, Step::Copy)?;
                self.open(memory, Open::Case, 0, over)?;
                self.state = State::Operand;
            }
            Token::Keyword(_) => {
                if top.small & HAS_DEFAULT != 0 {
                    return wrong(memory);
                }
                if top.small & HAS_CASE == 0 {
                    top.at = self.jump(memory, Step::Jump, NOWHERE)?;
                }
                top.small |= HAS_CASE | HAS_DEFAULT;
                self.close();
                self.tables.pop();
                self.save(memory, self.writer.here() as u32)?;
                self.save(memory, top.to_word())?;
                self.state = State::CaseColon;
            }
            _ => {
                self.close();
                let default = self.tables.pop() as u16;
                if default != NOWHERE {
                    let end = self.jump(memory, Step::Jump, NOWHERE)?;
                    self.writer.land(memory, top.at);
                    self.emit_half(memory, Step::Jump, default)?;
                    self.writer.land(memory, end);
                } else {
                    self.writer.land(memory, top.at);
                }
                if top.small & HAS_SCOPE != 0 {
                    // The scope is one of those that the jumps leave, so this comes before they land.
                    self.close_scope(memory)?;
                }
                let flow = self.end_flow();
                self.writer.land(memory, flow.breaks);
                self.emit(memory, Step::Drop)?;
                self.clear(memory)?;
                self.state = State::EndStatement;
            }
        }
        Ok(Next::Done)
    }

    /// The value of a `case` is on the stack.
    pub(super) fn end_case_value(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let over = self.close().at;
        self.emit(memory, Step::Equal)?;
        let next = self.jump(memory, Step::JumpUnless, NOWHERE)?;
        self.writer.land(memory, over);
        let top = self.top();
        self.set_top(Context { at: next, ..top });
        self.state = State::Statement;
        Ok(())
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
            note = told(memory, self.tables.add_note(self.spot.at))?;
        } else if self.tables.take_note(self.spot.at, Region::Finally) {
            small = ENDS;
        } else if !self.tables.take_note(self.spot.at, Region::CatchFinally) {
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

    fn after_try(&mut self, memory: &mut Memory, token: Token) -> Turn {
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
                let chain = self.go_aside(memory, flow.label as u16)?;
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
            _ => return wrong(memory),
        }
        Ok(Next::Done)
    }

    fn end_try(&mut self, memory: &mut Memory, end: u16) -> Result<(), Raised> {
        self.writer.land(memory, end);
        self.frame.locals = self.tables.pop() as u8;
        self.clear(memory)
    }

    // `for`.

    fn read_for(&mut self, memory: &mut Memory, token: Token) -> Turn {
        match self.state {
            State::AfterFor => {
                let is_await = token == Token::Keyword(Keyword::Await);
                if is_await && !self.can_wait() {
                    return wrong(memory);
                }
                self.save(memory, if is_await { IS_AWAIT } else { 0 })?;
                self.state = State::OpenFor;
                return Ok(if is_await { Next::Done } else { Next::Again });
            }
            State::OpenFor => {
                expect(memory, token, Mark::OpenGroup)?;
                let is_await = self.tables.pop();
                let has_scope = self.open_scope(memory, Region::Block)?;
                self.save(memory, has_scope as u32 | is_await)?;
                self.state = State::ForStart;
            }
            State::ForStart => {
                self.before = self.spot.line;
                let kind = match token {
                    Token::Keyword(Keyword::Let) => Kind::Let,
                    Token::Keyword(Keyword::Const) => Kind::Const,
                    Token::Keyword(Keyword::Var) => Kind::Var,
                    _ => {
                        if self.writer.is_on && self.tables.take_note(self.spot.at, Region::Each) {
                            self.start_owned(memory, Whose::Each)?;
                            self.start_target(memory)?;
                            return Ok(Next::Again);
                        }
                        let note =
                            if self.writer.is_on { 0 } else { told(memory, self.tables.add_note(self.spot.at))? };
                        self.open(memory, Open::ForHead, 0, note)?;
                        self.state = State::Operand;
                        if token != Token::Mark(Mark::Semicolon) {
                            return Ok(Next::Again);
                        }
                        self.end_head_note();
                        return self.end_simple(memory, token);
                    }
                };
                self.open(memory, Open::ForHead, 0, 0)?;
                self.state = State::LetName(kind);
            }
            State::ForLet(kind) => {
                if self.starts_type(memory, token)? {
                    return Ok(Next::Done);
                }
                if self.top().small == 0
                    && let Some(each) = self.each_word(token)
                {
                    self.close();
                    self.save_named(memory, self.declared_place)?;
                    return self.start_each(memory, each, self.declared);
                }
                self.state = State::Let(kind);
                return Ok(Next::Again);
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
            _ => {
                if token == Token::Mark(Mark::CloseGroup) {
                    self.end_step(memory)?;
                } else {
                    self.state = State::Operand;
                    return Ok(Next::Again);
                }
            }
        }
        Ok(Next::Done)
    }

    /// Which loop a word behind the first name makes of a `for`.
    pub(super) fn each_word(&self, token: Token) -> Option<u8> {
        match token {
            Token::Keyword(Keyword::In) => Some(IN),
            Token::Name(Soft::Of) => Some(OF),
            _ => None,
        }
    }

    /// The first part of a `for` is no pattern and no place, but an expression.
    pub(super) fn end_head_note(&mut self) {
        let top = self.top();
        if !self.writer.is_on && top.open == Open::ForHead && top.at != 0 {
            self.tables.end_note(top.at, Region::Nothing);
            self.set_top(Context { at: 0, ..top });
        }
    }

    /// `of` or `in` after an expression. The second read goes another way when it is more than a name.
    pub(super) fn start_each_cover(&mut self, memory: &mut Memory, each: u8, is_name: bool, named: Named) -> Turn {
        let note = self.close().at;
        if !self.writer.is_on {
            self.tables.end_note(note, if is_name { Region::Nothing } else { Region::Each });
        }
        self.save_named(memory, named)?;
        self.start_each(memory, each, NOWHERE)
    }

    /// `of` or `in`, after what each value goes to. That is saved already.
    pub(super) fn start_each(&mut self, memory: &mut Memory, mut each: u8, record: u16) -> Turn {
        let is_pattern = self.top().open == Open::Owner;
        // Below the pattern or the name, which are two words each.
        if self.tables.below(2) & IS_AWAIT != 0 {
            if each != OF {
                return wrong(memory);
            }
            each = AWAIT_OF;
        }
        self.open(memory, Open::EachHead, each | if is_pattern { IS_PATTERN } else { 0 }, record)?;
        self.state = State::Operand;
        Ok(Next::Done)
    }

    /// The values of the loop are known.
    pub(super) fn end_each_head(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let context = self.close();
        let is_pattern = context.small & IS_PATTERN != 0;
        if is_pattern {
            self.end_pattern_names();
        } else if context.at != NOWHERE {
            self.end_declaration(context.at);
        }
        let each = context.small & !IS_PATTERN;
        match each {
            IN => self.emit(memory, Step::Walk)?,
            _ => self.emit_byte(memory, Step::Iterate, (each == AWAIT_OF) as u8)?,
        }
        let next = self.writer.here();
        let (around, step) = match each {
            IN => (Around::In, Step::NextKey),
            OF => (Around::Of, Step::Next),
            _ => {
                self.emit(memory, Step::NextPromise)?;
                self.emit(memory, Step::Await)?;
                (Around::AwaitOf, Step::NextResult)
            }
        };
        let end = self.jump(memory, step, NOWHERE)?;
        // The names of each turn are its own before one of them is written.
        self.renew_below(memory, 2)?;
        if is_pattern {
            self.use_pattern(memory)?;
        } else {
            let named = self.saved_named();
            self.store(memory, named)?;
        }
        self.emit(memory, Step::Drop)?;
        self.start_loop(memory, around, end, next, true)
    }

    /// The next turn of a `for` has names of its own, if something keeps them.
    fn renew(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.renew_below(memory, 0)
    }

    fn renew_below(&mut self, memory: &mut Memory, words: usize) -> Result<(), Raised> {
        let has_scope = self.tables.below(words) & 1 != 0;
        let is_entered = has_scope && self.tables.get(self.tables.scope).is_entered;
        if is_entered { self.emit(memory, Step::Renew) } else { Ok(()) }
    }

    /// The step of a `for` stands before its body, and runs after it.
    pub(super) fn start_step(&mut self, memory: &mut Memory, end: u16, test: u16) -> Result<(), Raised> {
        let body = self.jump(memory, Step::Jump, NOWHERE)?;
        let step = self.writer.here();
        self.renew(memory)?;
        self.save(memory, end as u32)?;
        self.save(memory, body as u32 | (step as u32) << 16)?;
        self.open(memory, Open::ForStep, 0, test)?;
        self.state = State::ForStep;
        Ok(())
    }

    pub(super) fn end_step(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let test = self.close().at;
        let places = self.tables.pop();
        let (body, step) = (places as u16, (places >> 16) as u16);
        let end = self.tables.pop() as u16;
        self.emit_half(memory, Step::Jump, test)?;
        self.writer.land(memory, body);
        self.start_loop(memory, Around::Loop, end, step, true)
    }

    /// The value in one of the heads that a statement has is known.
    pub(super) fn end_head(&mut self, memory: &mut Memory, open: Open) -> Result<(), Raised> {
        match open {
            Open::IfHead => {
                self.close();
                self.clear(memory)?;
                let other = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.open(memory, Open::If, 0, other)?;
                self.state = State::Statement;
            }
            Open::WhileHead => {
                let start = self.close().at;
                let end = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.start_loop(memory, Around::Loop, end, start, false)?;
            }
            Open::DoHead => {
                let start = self.close().at;
                let flow = self.end_flow();
                let end = self.jump(memory, Step::JumpUnless, flow.breaks)?;
                self.emit_half(memory, Step::Jump, start)?;
                self.writer.land(memory, end);
                self.clear(memory)?;
                self.state = State::EndDo;
            }
            _ => {
                self.close();
                self.state = State::OpenCases;
            }
        }
        Ok(())
    }
}
