// SPDX-License-Identifier: GPL-3.0-only

//! Functions: their parameters, and what is around their code.

use super::pattern::Whose;
use super::*;
use crate::code::Function;

// What a function is, in its context.
const IS_STATEMENT: u8 = 1;
const IS_ARROW: u8 = 2;

impl<G: Grammar> Parser<'_, G> {
    pub(super) fn read_function(&mut self, memory: &mut Memory, token: Token) -> Turn {
        match self.state {
            State::FunctionWord { is_statement, kind } => {
                let is_generator = token == Token::Mark(Mark::Binary(Step::Multiply));
                let kind = if is_generator { kind | Function::GENERATOR } else { kind };
                self.state = State::FunctionName { is_statement, kind };
                return Ok(if is_generator { Next::Done } else { Next::Again });
            }
            State::FunctionName { is_statement, kind } => {
                self.state = State::OpenParams { is_statement, kind };
                self.has_name = !is_statement && matches!(token, Token::Name(_));
                if !matches!(token, Token::Name(_)) {
                    if is_statement {
                        self.declare_default(memory, Kind::Function)?;
                    }
                    return Ok(Next::Again);
                }
                if is_statement {
                    self.declare(memory, Kind::Function)?;
                    self.end_declaration(self.declared);
                }
                self.hash = self.word;
                self.hint = (self.token_text(memory)?, NOWHERE);
            }
            State::OpenParams { is_statement, kind } => {
                if self.starts_args(memory, token)? {
                    return Ok(Next::Done);
                }
                expect(memory, token, Mark::OpenGroup)?;
                self.start_function(memory, if is_statement { Region::Function } else { Region::Expression }, kind)?;
            }
            State::Param => match token {
                Token::Mark(Mark::CloseGroup) => {
                    self.state = State::EndParams;
                    return Ok(Next::Again);
                }
                Token::Mark(Mark::Spread) => self.state = State::RestParam,
                // It only says what `this` is.
                Token::Keyword(Keyword::This) if G::HAS_TYPES && self.frame.parameters == 0 => {
                    self.state = State::EndParam;
                }
                Token::Keyword(Keyword::Access) | Token::Name(Soft::Readonly | Soft::Override)
                    if self.can_have_properties() =>
                {
                    self.member = Member::default();
                    self.start_param_word(memory, token)?;
                }
                _ => {
                    if self.starts_pattern(memory, token, Whose::Parameter, Kind::Bound)? {
                        self.frame.flags |= Frame::HAS_DEFAULT;
                        return self.count_param(memory).map(|()| Next::Done);
                    }
                    self.expect_name(memory, token)?;
                    self.declare_param(memory, false)?;
                }
            },
            State::ParamWord if G::HAS_TYPES => {
                let Member { name, is_short, is_plain, .. } = self.member;
                match token {
                    Token::Keyword(Keyword::Access) | Token::Name(Soft::Readonly | Soft::Override) => {
                        self.member.is_plain = true;
                        self.start_param_word(memory, token)?;
                    }
                    Token::Name(_) => self.declare_param(memory, true)?,
                    _ if is_short => {
                        // The last of the words was the name.
                        (self.word, self.text) = (self.hash, name);
                        self.declare_param(memory, is_plain)?;
                        return Ok(Next::Again);
                    }
                    _ => return wrong(memory),
                }
            }
            State::AfterParam => {
                let index = self.frame.parameters - 1;
                if token == Token::Mark(Mark::Assign(None)) {
                    self.start_parameter_default(memory, index)?;
                    self.open(memory, Open::Default, index, self.declared)?;
                    self.next_hint = (self.declared_place.text, self.declared);
                    self.state = State::Operand;
                } else if token == Token::Mark(Mark::Question) && G::HAS_TYPES {
                    // It says nothing to who is called.
                } else if !self.starts_type(memory, token)? {
                    self.end_param(memory, self.declared, index)?;
                    self.end_parameter();
                    return Ok(Next::Again);
                }
            }
            State::EndParam => {
                if self.starts_type(memory, token)? {
                    return Ok(Next::Done);
                }
                self.state = State::Param;
                if token != Token::Mark(Mark::Comma) {
                    expect(memory, token, Mark::CloseGroup)?;
                    return Ok(Next::Again);
                }
            }
            State::RestParam => {
                if self.starts_pattern(memory, token, Whose::Rest, Kind::Bound)? {
                    return Ok(Next::Done);
                }
                self.expect_name(memory, token)?;
                self.declare(memory, Kind::Bound)?;
                self.emit_byte(memory, Step::Rest, self.frame.parameters)?;
                self.store(memory, self.declared_place)?;
                self.emit(memory, Step::Drop)?;
                self.end_declaration(self.declared);
                self.state = State::EndParams;
            }
            State::EndParams => {
                if self.starts_type(memory, token)? {
                    return Ok(Next::Done);
                }
                expect(memory, token, Mark::CloseGroup)?;
                // Below the frame of the function around it, and in the second read the names of that.
                let member = self.below(4 + self.writer.is_on as usize);
                if member.open == Open::Method && !self.has_right_parameters(member.small) {
                    return wrong(memory);
                }
                self.state = if self.top().small & IS_ARROW != 0 { State::AfterParams } else { State::OpenBody };
            }
            State::AsyncArrow => {
                self.expect_arrow(memory, token)?;
                self.has_name = true;
                self.start_function(memory, Region::Arrow, Function::ASYNC)?;
            }
            State::AfterParams => {
                if self.starts_type(memory, token)? {
                    return Ok(Next::Done);
                }
                self.expect_arrow(memory, token)?;
                self.state = State::ArrowBody;
            }
            State::OpenBody => {
                if self.starts_type(memory, token)? {
                    return Ok(Next::Done);
                }
                expect(memory, token, Mark::OpenBrace)?;
                self.start_body(memory)?;
            }
            _ => {
                self.frame.flags |= Frame::IN_BODY;
                if token != Token::Mark(Mark::OpenBrace) {
                    self.open(memory, Open::Concise, 0, 0)?;
                    self.state = State::Operand;
                    return Ok(Next::Again);
                }
                self.start_body(memory)?;
            }
        }
        Ok(Next::Done)
    }

    fn expect_arrow(&self, memory: &Memory, token: Token) -> Result<(), Raised> {
        if self.spot.is_new_line { wrong(memory) } else { expect(memory, token, Mark::Arrow) }
    }

    /// The token opens the parameters of a function, or is the arrow after the only one.
    pub(super) fn start_function(&mut self, memory: &mut Memory, region: Region, kind: u8) -> Result<(), Raised> {
        if region == Region::Function {
            self.save_named(memory, self.declared_place)?;
        }
        let name = self.hash;
        if !self.writer.is_on {
            told(memory, self.tables.open_scope(region, self.spot.at))?;
        } else if self.tables.next_scope(self.spot.at) != Some(region) {
            return Err(memory.raise(Fault::Changed));
        }
        self.save_function(memory, region, kind)?;
        self.state = State::Param;
        if self.has_name && region == Region::Arrow {
            self.declare_as(memory, name, Kind::Parameter, Name::PENDING)?;
            self.state = State::OnlyParam;
        } else if self.has_name && !self.writer.is_on {
            told(memory, self.tables.declare(name, Kind::Itself, 0))?;
        }
        Ok(())
    }

    /// Puts away what is known about the function around this one, whose code begins.
    pub(super) fn save_function(&mut self, memory: &mut Memory, region: Region, kind: u8) -> Result<(), Raised> {
        let is_constructor = kind & Function::CONSTRUCTOR != 0;
        let step = match region {
            // It is made at another place.
            Region::Function => Step::Jump,
            _ if is_constructor => Step::Jump,
            Region::Arrow => Step::Arrow,
            _ => Step::Function,
        };
        let end = self.jump(memory, step, NOWHERE)?;
        if is_constructor {
            self.write_constructor(memory);
        } else if self.writer.is_on && region == Region::Function {
            self.write_first(memory, self.writer.here());
        }
        let (name, record) = self.hint;
        if !self.writer.is_on && record != NOWHERE {
            self.tables.give_name(record);
        }
        let flags = if region == Region::Arrow {
            self.frame.flags & (Frame::HAS_HOME | Frame::HAS_PARENT | Frame::HAS_TARGET)
        } else if kind & Function::DERIVED != 0 {
            Frame::HAS_HOME | Frame::HAS_PARENT | Frame::HAS_TARGET
        } else if kind & (Function::METHOD | Function::CONSTRUCTOR) != 0 {
            Frame::HAS_HOME | Frame::HAS_TARGET
        } else {
            Frame::HAS_TARGET
        };
        self.start_frame(memory, Frame { name, kind, flags: flags | Frame::IS_INSIDE, ..Frame::default() })?;
        self.write_body(memory)?;
        if kind & (Function::ASYNC | Function::GENERATOR) == Function::ASYNC {
            self.emit(memory, Step::Start)?;
        }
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

    /// The code of a function starts, or that of the file.
    pub(super) fn write_body(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        // The step can be a line further down.
        self.writer.go_to_line(memory, self.before)?;
        self.frame.body = self.writer.here();
        self.writer.step(memory, self.before, Step::Body, &[0; 6])
    }

    /// Fills in what is known of a function when it ends.
    pub(super) fn write_frame(&mut self, memory: &mut Memory) {
        let Frame { body, name, parameters, most, length, kind, .. } = self.frame;
        let [a, b] = name.to_le_bytes();
        self.writer.set(memory, body + 1, &[parameters, most, kind, length, a, b]);
    }

    /// Fills in the step at the start of the scope that gives the name its first value: where its function starts, or the
    /// text of a `#name`.
    pub(super) fn write_first(&mut self, memory: &mut Memory, first: u16) {
        let scope = self.tables.get(self.tables.scope);
        let mut at = scope.code;
        for index in scope.names..self.declared {
            let name = self.tables.name(index as usize);
            self.tables.work += 1;
            if matches!(name.kind, Kind::Function | Kind::Private) {
                at += 4 + self.first_size(index);
            }
        }
        self.writer.set(memory, at + 1, &first.to_le_bytes());
        if self.is_apart && self.is_top(self.declared as usize) {
            self.writer.set(memory, at + 4, &self.declared_place.text.to_le_bytes());
        }
    }

    /// The bytes of the step that gives a name its first value.
    fn first_size(&self, index: u16) -> u16 {
        1 + match self.first(index as usize, 0).home {
            Home::Outer(_) => Step::SetOuter,
            Home::Local => Step::SetLocal,
            _ => Step::InitFile,
        }
        .size() as u16
    }

    // Parameters.

    /// Whether the parameters can be fields. Only the second read knows which method is the constructor.
    fn can_have_properties(&self) -> bool {
        let kind = if self.writer.is_on { Function::CONSTRUCTOR } else { Function::METHOD | Function::CONSTRUCTOR };
        G::HAS_TYPES && self.frame.kind & kind != 0
    }

    /// A word that makes a parameter a field, if it is not the name of it.
    fn start_param_word(&mut self, memory: &mut Memory, token: Token) -> Result<(), Raised> {
        self.member.is_short = matches!(token, Token::Name(_));
        self.member.name = self.token_text(memory)?;
        self.hash = self.word;
        self.state = State::ParamWord;
        Ok(())
    }

    fn declare_param(&mut self, memory: &mut Memory, is_field: bool) -> Result<(), Raised> {
        self.declare(memory, Kind::Parameter)?;
        self.add_param(memory)?;
        if is_field && self.writer.is_on {
            let name = self.token_text(memory)?;
            self.add_property(memory, name)?;
        }
        self.state = State::AfterParam;
        Ok(())
    }

    fn count_param(&mut self, memory: &Memory) -> Result<(), Raised> {
        self.frame.parameters = self.frame.parameters.checked_add(1).ok_or_else(|| memory.raise(Fault::TooLarge))?;
        Ok(())
    }

    fn add_param(&mut self, memory: &Memory) -> Result<(), Raised> {
        if self.writer.is_on {
            let mut name = self.tables.name(self.declared as usize);
            if name.kind == Kind::Parameter && !name.is(Name::CAPTURED) {
                name.slot = self.frame.parameters as u16;
                self.tables.set_name(self.declared as usize, name);
            }
        }
        self.count_param(memory)
    }

    /// `=` after a parameter. The value is passed over when there is an argument.
    pub(super) fn start_parameter_default(&mut self, memory: &mut Memory, index: u8) -> Result<(), Raised> {
        self.frame.flags |= Frame::HAS_DEFAULT | Frame::HAS_VALUE;
        self.writer.step(memory, self.before, Step::Given, &[index, u8::MAX, u8::MAX])?;
        self.save(memory, self.writer.here() as u32 - 2)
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

    pub(super) fn end_parameter(&mut self) {
        if !self.frame.is(Frame::HAS_VALUE) {
            self.frame.length = self.frame.parameters;
        }
        self.state = State::EndParam;
    }

    /// The name before an arrow is its parameter.
    pub(super) fn read_only_param(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.add_param(memory)?;
        self.end_param(memory, self.declared, 0)?;
        self.end_parameter();
        self.state = State::ArrowBody;
        Ok(())
    }

    // The block.

    fn start_body(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.writer.is_on || self.frame.is(Frame::HAS_DEFAULT) {
            // The context of the function has to stay on the top.
            let context = self.close();
            self.open_scope(memory, Region::Body)?;
            self.save(memory, context.to_word())?;
        }
        if self.frame.kind & Function::GENERATOR != 0 {
            self.emit(memory, Step::Start)?;
        }
        self.frame.flags |= Frame::IN_BODY;
        self.state = State::Statement;
        if self.frame.kind & (Function::CONSTRUCTOR | Function::DERIVED) == Function::CONSTRUCTOR {
            self.start_properties(memory, false)?;
        }
        Ok(())
    }

    pub(super) fn end_function(&mut self, memory: &mut Memory, is_concise: bool) -> Result<(), Raised> {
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
            self.before = self.spot.line;
            self.emit(memory, Step::Undefined)?;
            self.emit(memory, Step::Return)?;
        }
        self.write_frame(memory);
        let context = self.close();
        if is_on {
            self.leave_scope();
        } else {
            self.tables.close_scope();
        }
        let super_flag = self.frame.flags & Frame::USES_SUPER;
        self.restore_frame();
        self.writer.land(memory, context.at);
        if context.small & IS_STATEMENT != 0 {
            let named = self.saved_named();
            if !self.frame.is(Frame::IS_INSIDE) {
                self.load(memory, named)?;
                self.emit(memory, Step::Result)?;
            }
            self.export_field(memory, named)?;
            self.state = State::EndStatement;
        } else if self.top().open == Open::Method {
            self.end_method(memory, super_flag != 0)?;
        } else {
            self.place = Place::Value;
            if context.small & IS_ARROW != 0 {
                self.place = Place::Arrow;
                // It has the one of the function around it.
                self.frame.flags |= super_flag;
            }
            self.is_wrapped = false;
            self.state = State::Operator;
        }
        Ok(())
    }
}
