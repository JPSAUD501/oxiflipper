// SPDX-License-Identifier: GPL-3.0-only

//! Expressions: operands, what goes on with them, and what holds them.
//!
//! In the first read a list, an object and a bracket can all turn out to be something else than a value. What they can
//! still be is in the flags of their context, and every element that ends takes some of it away.

use super::pattern::Whose;
use super::statement::START as START_OF_STATEMENT;
use super::*;
use crate::code::{EMPTY_NAME, Function};
use crate::fault::Missing;

// What a list, an object or a bracket can be.
/// Not names that are declared, because there is a field in it.
pub(super) const NO_NAMES: u8 = 1;
/// Nor what a value can be written to.
pub(super) const NO_PLACES: u8 = 2;
/// Nothing else, because there is `{a = 1}` in it.
pub(super) const NO_VALUE: u8 = 4;
/// It stands where a parameter of an arrow would.
pub(super) const IN_PARAMETERS: u8 = 8;
/// Its parameters would have a scope of their own.
pub(super) const HAS_DEFAULT: u8 = 16;
/// It is empty, or ends with a comma or with `...`.
pub(super) const NO_GROUP: u8 = 32;
/// `async` stands before the bracket.
const IS_ASYNC: u8 = 64;
/// There was a comma.
const HAS_SEVERAL: u8 = 128;
/// In the second read, where only this and the one before mean something: something in the bracket has a scope.
const HAS_SCOPE: u8 = 1;

// How a field gets its name.
pub(super) const NAMED: u8 = 0;
pub(super) const COMPUTED: u8 = 1;
pub(super) const PROTO: u8 = 2;

// What a call calls.
const PLAIN: u16 = 0;
const NEW: u16 = 1;
const PARENT: u16 = 2;
const IMPORT: u16 = 3;
const WHAT: u16 = 3;
/// The arguments are in a list.
const IS_GATHERED: u16 = 4;
/// Something in the brackets has a scope.
const CALL_SCOPE: u16 = 8;

/// The most values that a template text joins at a time.
const MOST_JOINED: u8 = 250;

/// How strong a step holds its two sides.
fn level(step: Step) -> u8 {
    match step {
        Step::Power => POWER,
        Step::Multiply | Step::Divide | Step::Remainder => 10,
        Step::Add | Step::Subtract => 9,
        Step::ShiftLeft | Step::ShiftRight | Step::ShiftRightZero => 8,
        Step::Equal | Step::NotEqual | Step::LooseEqual | Step::LooseNotEqual => 6,
        Step::BitAnd => 5,
        Step::BitXor => 4,
        Step::BitOr => 3,
        _ => COMPARED,
    }
}

const POWER: u8 = 11;
pub(super) const COMPARED: u8 = 7;
const AND: u8 = 2;
const OR: u8 = 1;
/// Also what is no operation of two values, up to what the expression stands in.
const ANY: u8 = 0;

// How a place is written, and how many values it has on the stack.
const TO_NAME: u8 = 0;
const TO_FIELD: u8 = 1;
const TO_INDEX: u8 = 2;
const TO_PRIVATE: u8 = 3;
const TO_SUPER: u8 = 4;
const HOW: u8 = 7;

/// A place that is going to be written.
#[derive(Clone, Copy)]
pub(super) struct Goal {
    how: u8,
    /// The name of a field.
    name: u16,
    named: Named,
}

impl Goal {
    /// How many values it has on the stack.
    pub fn below(self) -> u8 {
        match self.how {
            TO_NAME => 0,
            TO_FIELD | TO_SUPER => 1,
            _ => 2,
        }
    }

    pub fn to_name(named: Named) -> Self {
        Self { how: TO_NAME, name: 0, named }
    }
}

impl Place {
    /// Whether a value can be written to it.
    fn is_written(self) -> bool {
        matches!(self, Self::Name(_) | Self::Field(_) | Self::Index | Self::Private | Self::Super)
    }
}

impl Parser<'_> {
    /// Whether an arrow or an assignment can start here, which no operation can hold.
    fn is_at_start(&self) -> bool {
        self.top().open <= Open::Yield
    }

    pub(super) fn can_wait(&self) -> bool {
        self.frame.kind & Function::ASYNC != 0 && self.frame.is(Frame::IN_BODY) || !self.frame.is(Frame::IS_INSIDE)
    }

    // Places.

    pub(super) fn settle(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        match core::mem::replace(&mut self.place, Place::Value) {
            Place::Value | Place::Arrow | Place::Noted => Ok(()),
            Place::Name(named) => {
                self.use_name(memory)?;
                self.load(memory, named)
            }
            Place::Field(name) => self.emit_half(memory, Step::Get, name),
            Place::Index => self.emit(memory, Step::Index),
            Place::Private => self.emit(memory, Step::GetPrivate),
            Place::Super => self.emit(memory, Step::GetSuper),
            Place::Cover(flags, note) => {
                self.tables.end_note(note, Region::Nothing);
                if flags & NO_VALUE != 0 { wrong(memory) } else { Ok(()) }
            }
        }
    }

    pub(super) fn use_name(&mut self, memory: &Memory) -> Result<u16, Raised> {
        if self.writer.is_on { Ok(NOWHERE) } else { told(memory, self.tables.add_use(self.hash, 0)) }
    }

    /// Reads a place that is written afterwards, and says which one it is.
    pub(super) fn settle_for_change(&mut self, memory: &mut Memory, reads: bool) -> Result<Goal, Raised> {
        let mut goal = Goal::to_name(Named::GLOBAL);
        match core::mem::replace(&mut self.place, Place::Value) {
            Place::Name(named) if !self.hash.is_taken() => {
                let record = self.use_name(memory)?;
                self.next_hint = (named.text, record);
                goal.named = named;
                if reads || named.is_early {
                    self.load(memory, named)?;
                }
                if !reads && named.is_early {
                    self.emit(memory, Step::Drop)?;
                }
            }
            Place::Field(name) => {
                (goal.how, goal.name) = (TO_FIELD, name);
                if reads {
                    self.emit_half(memory, Step::GetKeep, name)?;
                }
            }
            Place::Index => {
                goal.how = TO_INDEX;
                if reads {
                    self.emit(memory, Step::IndexKeep)?;
                }
            }
            Place::Private => {
                goal.how = TO_PRIVATE;
                if reads {
                    self.emit(memory, Step::GetPrivateKeep)?;
                }
            }
            Place::Super => {
                goal.how = TO_SUPER;
                if reads {
                    self.emit(memory, Step::Copy)?;
                    self.emit(memory, Step::GetSuper)?;
                }
            }
            _ => return wrong(memory),
        }
        Ok(goal)
    }

    pub(super) fn emit_store(&mut self, memory: &mut Memory, goal: Goal) -> Result<(), Raised> {
        match goal.how {
            TO_NAME => self.store(memory, goal.named),
            TO_FIELD => self.emit_half(memory, Step::Set, goal.name),
            TO_INDEX => self.emit(memory, Step::SetIndex),
            TO_PRIVATE => self.emit(memory, Step::SetPrivate),
            _ => self.emit(memory, Step::SetSuper),
        }
    }

    /// Puts a goal in two words and a context, with something of the context's own in the bits that are left.
    pub(super) fn open_goal(&mut self, memory: &Memory, open: Open, goal: Goal, more: u8) -> Result<(), Raised> {
        self.save_named(memory, goal.named)?;
        self.open(memory, open, goal.how | more << 3, goal.name)
    }

    pub(super) fn close_goal(&mut self) -> (Goal, u8) {
        let context = self.close();
        let named = self.saved_named();
        (Goal { how: context.small & HOW, name: context.at, named }, context.small >> 3)
    }

    fn emit_count(&mut self, memory: &mut Memory, down: bool, gives_old: bool) -> Result<(), Raised> {
        let goal = self.settle_for_change(memory, true)?;
        self.emit_byte(memory, Step::Count, Count { below: goal.below(), down, gives_old }.to_byte())?;
        self.emit_store(memory, goal)?;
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

    pub(super) fn emit_key(&mut self, memory: &mut Memory, token: Token) -> Result<(), Raised> {
        match token {
            Token::Number(number) => self.emit_number(memory, number),
            _ => wrong(memory),
        }
    }

    fn emit_delete(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        match self.place {
            Place::Name(_) | Place::Private => return wrong(memory),
            Place::Field(name) => {
                self.emit_half(memory, Step::Literal, name)?;
                self.emit(memory, Step::Delete)?;
            }
            Place::Index => self.emit(memory, Step::Delete)?,
            _ => {
                self.settle(memory)?;
                self.emit(memory, Step::Drop)?;
                self.emit(memory, Step::True)?;
            }
        }
        self.place = Place::Value;
        Ok(())
    }

    // Operations.

    /// Ends the last of the operations that wait for the value of an expression, if it holds that at least so strong, and
    /// says whether there was one. The token comes again then. Without one, the value is on the stack.
    pub(super) fn end_operation(&mut self, memory: &mut Memory, least: u8) -> Result<bool, Raised> {
        let (context, place) = (self.top(), self.place);
        match context.open {
            Open::Unary => {
                let step = Step::from_byte(context.small);
                match place {
                    // It is no error that nothing has this name.
                    Place::Name(named)
                        if step == Step::Typeof && named.home == Home::Global && named.text != UNDEFINED_NAME =>
                    {
                        self.use_name(memory)?;
                        self.emit_half(memory, Step::TypeofGlobal, named.text)?;
                    }
                    _ if step == Step::Delete => self.emit_delete(memory)?,
                    _ => {
                        self.settle(memory)?;
                        self.emit(memory, step)?;
                    }
                }
            }
            Open::Count => self.emit_count(memory, context.small != 0, false)?,
            Open::New => {
                self.settle(memory)?;
                self.emit_byte(memory, Step::New, 0)?;
            }
            Open::Chain => {
                let around = self.below(1);
                let is_deleted = around.open == Open::Unary && around.small == Step::Delete as u8;
                if is_deleted && matches!(place, Place::Field(_) | Place::Index) {
                    self.emit_delete(memory)?;
                    let end = self.jump(memory, Step::Jump, NOWHERE)?;
                    self.writer.land(memory, context.at);
                    self.emit(memory, Step::Drop)?;
                    self.emit(memory, Step::True)?;
                    self.writer.land(memory, end);
                    self.close();
                } else {
                    self.settle(memory)?;
                    self.writer.land(memory, context.at);
                }
            }
            Open::Binary if level(Step::from_byte(context.small)) >= least => {
                self.settle(memory)?;
                self.emit(memory, Step::from_byte(context.small))?;
            }
            Open::Both if context.small >> 1 >= least => {
                self.settle(memory)?;
                self.writer.land(memory, context.at);
            }
            Open::Otherwise if least == ANY => {
                self.settle(memory)?;
                self.writer.land(memory, context.at);
            }
            Open::Yield if least == ANY => {
                self.settle(memory)?;
                self.emit_yield(memory, context.small != 0)?;
            }
            Open::Assign if least == ANY => {
                self.settle(memory)?;
                let (goal, step) = self.close_goal();
                if step != 0 {
                    self.emit(memory, Step::from_byte(Step::Multiply as u8 + step - 1))?;
                }
                self.emit_store(memory, goal)?;
                self.save(memory, 0)?;
            }
            Open::AssignIf if least == ANY => {
                self.settle(memory)?;
                let (goal, _) = self.close_goal();
                let over = self.tables.pop() as u16;
                self.emit_store(memory, goal)?;
                if goal.below() == 0 {
                    self.writer.land(memory, over);
                } else {
                    // What was there already is above what it was read from.
                    let end = self.jump(memory, Step::Jump, NOWHERE)?;
                    self.writer.land(memory, over);
                    self.emit(memory, if goal.below() == 1 { Step::Swap } else { Step::Turn })?;
                    for _ in 0..goal.below() {
                        self.emit(memory, Step::Drop)?;
                    }
                    self.writer.land(memory, end);
                }
                self.save(memory, 0)?;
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

    /// Whether the last of the operations holds the value at least so strong, without one that jumps over it.
    pub(super) fn ends_before(&self, least: u8) -> bool {
        let top = self.top();
        match top.open {
            Open::Unary | Open::Count | Open::New | Open::Chain => true,
            Open::Binary => level(Step::from_byte(top.small)) >= least,
            _ => false,
        }
    }

    fn emit_yield(&mut self, memory: &mut Memory, is_all: bool) -> Result<(), Raised> {
        if is_all {
            return self.emit(memory, Step::YieldAll);
        }
        if self.frame.kind & Function::ASYNC != 0 {
            self.emit(memory, Step::Await)?;
        }
        self.emit(memory, Step::Yield)
    }

    // Operands.

    /// The token is a value, and what can go on with one follows.
    fn end_value(&mut self) -> Turn {
        self.place = Place::Value;
        self.state = State::Operator;
        Ok(Next::Done)
    }

    pub(super) fn start_operand(&mut self, memory: &mut Memory, token: Token) -> Turn {
        self.place = Place::Value;
        self.is_wrapped = false;
        self.state = State::Operator;
        self.hint = core::mem::replace(&mut self.next_hint, NO_HINT);
        // The line of an operand is its own.
        self.before = self.spot.line;
        let unary = match token {
            Token::Name(soft) => {
                self.place = Place::Name(self.look_up(memory)?);
                self.is_async = soft == Soft::Async;
                return Ok(Next::Done);
            }
            Token::Private => {
                self.look_up_private(memory)?;
                self.state = State::PrivateIn;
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
            Token::Regex { text, flags } => {
                let ([a, b], [c, d]) = (text.to_le_bytes(), flags.to_le_bytes());
                self.writer.step(memory, self.before, Step::Regex, &[a, b, c, d])?;
                return Ok(Next::Done);
            }
            Token::Template { text, is_last: true, .. } => {
                self.emit_half(memory, Step::Literal, text)?;
                return Ok(Next::Done);
            }
            Token::Template { .. } => {
                self.open(memory, Open::Template, 0, 0)?;
                self.state = State::Template;
                return Ok(Next::Again);
            }
            Token::Keyword(Keyword::This) => {
                self.emit(memory, Step::This)?;
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::Constant(value)) => {
                let step = match value {
                    Value::TRUE => Step::True,
                    Value::FALSE => Step::False,
                    _ => Step::Null,
                };
                self.emit(memory, step)?;
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::Function) => {
                self.state = State::FunctionWord { is_statement: false, kind: 0 };
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::Class) => {
                self.state = State::ClassName { is_statement: false };
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::New) => {
                self.open(memory, Open::New, 0, 0)?;
                self.state = State::AfterNew;
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::Super) => {
                self.state = State::AfterSuper;
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::Import) => {
                self.state = State::AfterImport;
                return Ok(Next::Done);
            }
            Token::Keyword(Keyword::Yield) => {
                let can_yield = self.frame.kind & Function::GENERATOR != 0 && self.frame.is(Frame::IN_BODY);
                if !can_yield || !self.is_at_start() {
                    return wrong(memory);
                }
                self.state = State::AfterYield;
                return Ok(Next::Done);
            }
            Token::Mark(Mark::OpenIndex | Mark::OpenBrace) => {
                self.start_literal(memory, token == Token::Mark(Mark::OpenIndex))?;
                return Ok(Next::Done);
            }
            Token::Mark(Mark::OpenGroup) => {
                if self.writer.is_on && self.tables.next_scope(self.spot.at) == Some(Region::Arrow) {
                    self.has_name = false;
                    self.start_function(memory, Region::Arrow, 0)?;
                    return Ok(Next::Done);
                }
                let has_scope = self.open_scope(memory, Region::Group)?;
                let small = if !self.writer.is_on { IN_PARAMETERS } else { has_scope as u8 * HAS_SCOPE };
                self.open(memory, Open::Group, small, self.hint.1)?;
                // A function in brackets has the name too.
                self.next_hint = self.hint;
                self.state = State::GroupElement;
                return Ok(Next::Done);
            }
            Token::Mark(Mark::Count { down }) => {
                self.open(memory, Open::Count, down as u8, 0)?;
                self.state = State::Operand;
                return Ok(Next::Done);
            }
            Token::Mark(Mark::Binary(Step::Add)) => Step::Plus,
            Token::Mark(Mark::Binary(Step::Subtract)) => Step::Negate,
            Token::Mark(Mark::Not) => Step::Not,
            Token::Mark(Mark::BitNot) => Step::BitNot,
            Token::Keyword(Keyword::Typeof) => Step::Typeof,
            Token::Keyword(Keyword::Void) => Step::Void,
            Token::Keyword(Keyword::Delete) => Step::Delete,
            Token::Keyword(Keyword::Await) if self.can_wait() => {
                if !self.frame.is(Frame::IS_INSIDE) {
                    self.frame.kind |= Function::ASYNC;
                }
                Step::Await
            }
            Token::Mark(Mark::Binary(Step::Less)) if self.is_typed => {
                self.next_hint = self.hint;
                return self.start_args(memory, State::Operand);
            }
            Token::Mark(Mark::Binary(Step::Less)) => return Err(memory.raise(Fault::Unsupported(Missing::Jsx))),
            _ => return wrong(memory),
        };
        if self.top().open == Open::Extends {
            return wrong(memory);
        }
        self.open(memory, Open::Unary, unary as u8, 0)?;
        self.state = State::Operand;
        Ok(Next::Done)
    }

    /// Whether what starts here is in the place of a parameter, if the bracket around it turns out to be those of an arrow.
    fn is_in_parameters(&self) -> bool {
        let around = match self.top().open {
            Open::Field | Open::Spread => self.below(1),
            _ => self.top(),
        };
        matches!(around.open, Open::Group | Open::List | Open::Object) && around.small & IN_PARAMETERS != 0
    }

    /// `[` or `{`
    fn start_literal(&mut self, memory: &mut Memory, is_list: bool) -> Result<(), Raised> {
        let (mut small, mut note) = (0, 0);
        if !self.writer.is_on {
            small = if self.is_in_parameters() { IN_PARAMETERS } else { 0 };
            note = told(memory, self.tables.add_note(self.spot.at))?;
        } else if self.tables.take_note(self.spot.at, Region::Pattern) {
            self.start_owned(memory, Whose::Assign)?;
            return self.start_pattern(memory, is_list, Kind::Use);
        } else {
            self.tables.take_note(self.spot.at, Region::Value);
        }
        if is_list {
            self.emit(memory, Step::Array)?;
            self.state = State::Element;
            self.open(memory, Open::List, small, note)
        } else {
            self.emit(memory, Step::Object)?;
            self.state = State::MemberKey;
            self.open(memory, Open::Object, small, note)
        }
    }

    fn end_literal(&mut self) {
        let context = self.close();
        self.place = if self.writer.is_on { Place::Value } else { Place::Cover(context.small, context.at) };
        self.is_wrapped = false;
        self.state = State::Operator;
    }

    // The first read of what can be a pattern.

    pub(super) fn add_flags(&mut self, depth: usize, flags: u8) {
        let context = self.below(depth);
        let word = Context { small: context.small | flags, ..context }.to_word();
        self.tables.set_at(self.tables.depth - depth, word);
    }

    /// An element of a list, an object or a bracket ends, or gets a value for when it is not there. This says what the
    /// whole can still be, and gives the record of the name that the element is.
    pub(super) fn note_element(&mut self, memory: &mut Memory, depth: usize, is_default: bool) -> Result<u16, Raised> {
        let around = self.below(depth);
        let mut record = NOWHERE;
        let mut flags = match core::mem::replace(&mut self.place, Place::Noted) {
            Place::Noted => return Ok(record),
            Place::Name(_) => {
                let is_plain = !self.is_wrapped && !self.hash.is_taken();
                if is_plain && around.small & IN_PARAMETERS != 0 {
                    let flags = if is_default { Name::PENDING } else { 0 };
                    let is_apart = around.open != Open::Group || self.top().open == Open::Spread;
                    record = told(memory, self.tables.add_candidate(self.hash, flags, is_apart))?;
                } else {
                    record = self.use_name(memory)?;
                }
                match (is_plain, self.hash.is_taken()) {
                    (true, _) => 0,
                    (_, true) => NO_NAMES | NO_PLACES,
                    _ => NO_NAMES,
                }
            }
            Place::Cover(flags, note) => {
                self.tables.end_note(note, if is_default { Region::Pattern } else { Region::Nothing });
                flags & (NO_NAMES | NO_PLACES | NO_VALUE) | HAS_DEFAULT
            }
            place if place.is_written() => NO_NAMES,
            _ => NO_NAMES | NO_PLACES,
        };
        if is_default {
            if flags & NO_PLACES != 0 {
                return wrong(memory);
            }
            // It is an assignment as well, and nothing in it is a value then.
            flags = flags & !NO_VALUE | HAS_DEFAULT;
        }
        self.add_flags(depth, flags);
        Ok(record)
    }

    /// `{a = 1}`, or `{a: b = 1}` and `[a = 1]`, which can also be assignments.
    pub(super) fn start_cover_default(&mut self, memory: &mut Memory, depth: usize) -> Turn {
        let record = self.note_element(memory, depth, true)?;
        self.open(memory, Open::CoverDefault, 0, record)?;
        self.next_hint = (NOWHERE, record);
        self.state = State::Operand;
        Ok(Next::Done)
    }

    /// How far below what holds the last operand is, if that is one of its elements.
    fn element_depth(&self) -> Option<usize> {
        match self.top().open {
            Open::List | Open::Group => Some(0),
            Open::Field => Some(1),
            Open::Spread => (self.below(1).open != Open::Call).then_some(1),
            _ => None,
        }
    }

    // What goes on with an operand.

    pub(super) fn read_operator(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let is_async = core::mem::take(&mut self.is_async);
        self.state = State::Operand;
        let top = self.top();
        let is_more = self.is_typed
            && matches!(token, Token::Mark(Mark::Not | Mark::Binary(Step::Less)) | Token::Keyword(Keyword::Implements));
        if top.open == Open::Extends
            && !is_more
            && (self.place == Place::Arrow
                || !matches!(
                    token,
                    Token::Mark(Mark::Dot | Mark::Optional | Mark::OpenIndex | Mark::OpenGroup | Mark::OpenBrace)
                        | Token::Template { .. }
                ))
        {
            return wrong(memory);
        }
        let ends_element =
            matches!(token, Token::Mark(Mark::Comma | Mark::CloseGroup | Mark::CloseIndex | Mark::CloseBrace));
        if self.place == Place::Arrow {
            if !self.writer.is_on
                && ends_element
                && let Some(depth) = self.element_depth()
            {
                self.note_element(memory, depth, false)?;
            }
            return self.end_operand(memory, token);
        }
        if let Place::Name(_) = self.place
            && !self.is_wrapped
        {
            match token {
                Token::Mark(Mark::Arrow) if !self.spot.is_new_line && self.is_at_start() => {
                    self.place = Place::Value;
                    self.has_name = true;
                    self.start_function(memory, Region::Arrow, 0)?;
                    return Ok(Next::Done);
                }
                Token::Mark(Mark::Colon) if top.open == Open::Statement && top.small == START_OF_STATEMENT => {
                    self.start_label(memory)?;
                    return Ok(Next::Done);
                }
                _ if is_async && !self.spot.is_new_line => {
                    if let Some(turn) = self.after_async(memory, token)? {
                        return Ok(turn);
                    }
                }
                _ => {}
            }
        }
        if self.is_typed
            && let Some(turn) = self.read_typed(memory, token, is_async)?
        {
            return Ok(turn);
        }
        if top.open == Open::Target
            && (ends_element || token == Token::Mark(Mark::Assign(None)) || self.each_word(token).is_some())
        {
            return self.end_target(memory);
        }
        let is_alone = top.open == Open::Group && top.small & (HAS_SEVERAL | IS_ASYNC) == 0;
        if is_alone && token == Token::Mark(Mark::CloseGroup) && self.place.is_written() {
            // A place in brackets is still one.
            if !self.writer.is_on {
                let place = self.place;
                self.note_element(memory, 0, false)?;
                self.place = place;
            }
            self.is_wrapped = true;
            self.state = State::AfterGroup;
            return Ok(Next::Done);
        }
        if !self.writer.is_on {
            if let Some(depth) = self.element_depth() {
                if token == Token::Mark(Mark::Assign(None)) && top.open != Open::Spread {
                    return self.start_cover_default(memory, depth);
                } else if ends_element {
                    self.note_element(memory, depth, false)?;
                }
            }
            if let Place::Cover(flags, note) = self.place {
                self.read_cover(memory, token, flags, note)?;
            }
        }
        if top.open == Open::ForHead
            && top.small == 0
            && (self.place.is_written() || matches!(self.place, Place::Cover(..)))
            && let Some(each) = self.each_word(token)
        {
            let is_name = matches!(self.place, Place::Name(_));
            let named = if let Place::Cover(_, note) = self.place {
                self.tables.end_note(note, Region::Nothing);
                Named::GLOBAL
            } else {
                self.settle_for_change(memory, false)?.named
            };
            self.next_hint = NO_HINT;
            return self.start_each_cover(memory, each, is_name, named);
        }
        match token {
            Token::Mark(Mark::Dot) => {
                self.settle(memory)?;
                self.state = State::Member;
            }
            Token::Mark(Mark::Optional) => {
                if self.top().open == Open::New {
                    return wrong(memory);
                }
                self.state = State::AfterOptional;
            }
            Token::Mark(Mark::OpenIndex) => {
                self.settle(memory)?;
                self.open(memory, Open::Index, 0, 0)?;
            }
            Token::Mark(Mark::OpenGroup) => self.start_call(memory)?,
            Token::Template { .. } => {
                if top.open == Open::Chain {
                    return wrong(memory);
                }
                self.settle_callee(memory)?;
                let texts = self.jump(memory, Step::Tagged, NOWHERE)?;
                self.save(memory, texts as u32)?;
                self.open(memory, Open::Tagged, 1, 0)?;
                self.state = State::Template;
                return Ok(Next::Again);
            }
            Token::Mark(Mark::Count { down }) if !self.spot.is_new_line && top.open != Open::Chain => {
                self.emit_count(memory, down, true)?;
                self.next_hint = NO_HINT;
                self.state = State::Operator;
            }
            Token::Mark(Mark::Binary(step)) => return self.start_binary(memory, step),
            Token::Keyword(Keyword::In) => return self.start_binary(memory, Step::In),
            Token::Keyword(Keyword::InstanceOf) => return self.start_binary(memory, Step::InstanceOf),
            Token::Mark(mark @ (Mark::And | Mark::Or | Mark::Nullish)) => {
                let (step, level) = match mark {
                    Mark::And => (Step::And, AND),
                    Mark::Or => (Step::Or, OR),
                    _ => (Step::Nullish, OR),
                };
                let small = level << 1 | (mark == Mark::Nullish) as u8;
                if top.open == Open::Both && (top.small ^ small) & 1 != 0 {
                    // What comes first is not clear without brackets.
                    return wrong(memory);
                }
                if self.end_operation(memory, level)? {
                    return Ok(Next::Again);
                }
                let end = self.jump(memory, step, NOWHERE)?;
                self.open(memory, Open::Both, small, end)?;
            }
            Token::Mark(Mark::Question) => return self.start_choice(memory),
            Token::Mark(Mark::Assign(step)) => {
                if !self.is_at_start() {
                    return wrong(memory);
                }
                if let Place::Cover(..) = self.place {
                    // It was looked at above.
                    self.place = Place::Value;
                    return self.open_assign(memory, Goal::to_name(Named::GLOBAL), 0);
                }
                let goal = self.settle_for_change(memory, step.is_some())?;
                if step.is_some() {
                    self.next_hint = NO_HINT;
                }
                return self.open_assign(memory, goal, step.map_or(0, |step| step as u8 - Step::Multiply as u8 + 1));
            }
            Token::Mark(Mark::AssignIf(step)) => {
                if !self.is_at_start() {
                    return wrong(memory);
                }
                let goal = self.settle_for_change(memory, true)?;
                let over = self.jump(memory, step, NOWHERE)?;
                self.save(memory, over as u32)?;
                self.open_goal(memory, Open::AssignIf, goal, 0)?;
            }
            _ => return self.end_operand(memory, token),
        }
        Ok(Next::Done)
    }

    /// `?` after a value.
    pub(super) fn start_choice(&mut self, memory: &mut Memory) -> Turn {
        if self.end_operation(memory, OR)? {
            return Ok(Next::Again);
        }
        let other = self.jump(memory, Step::JumpUnless, NOWHERE)?;
        self.open(memory, Open::Choice, 0, other)?;
        self.state = State::Operand;
        Ok(Next::Done)
    }

    fn open_assign(&mut self, memory: &Memory, goal: Goal, step: u8) -> Turn {
        self.open_goal(memory, Open::Assign, goal, step)?;
        Ok(Next::Done)
    }

    /// `export = a` is `module.exports = a`.
    pub(super) fn start_whole(&mut self, memory: &mut Memory) -> Turn {
        let module = self.name_of(memory, "module")?;
        let name = self.name_of(memory, "exports")?;
        self.emit_half(memory, Step::Global, module)?;
        self.open(memory, Open::Statement, 0, 0)?;
        self.state = State::Operand;
        self.open_assign(memory, Goal { how: TO_FIELD, name, named: Named::GLOBAL }, 0)
    }

    /// In the first read: what follows a list or an object says what it is.
    fn read_cover(&mut self, memory: &mut Memory, token: Token, flags: u8, note: u16) -> Result<(), Raised> {
        match token {
            Token::Mark(Mark::Assign(None)) => {
                if flags & NO_PLACES != 0 {
                    return wrong(memory);
                }
                self.tables.end_note(note, Region::Pattern);
            }
            Token::Mark(Mark::Dot | Mark::Optional | Mark::OpenIndex | Mark::OpenGroup) | Token::Template { .. }
                if flags & NO_VALUE == 0 && (self.element_depth().is_some() || self.top().open == Open::ForHead) =>
            {
                self.tables.end_note(note, Region::Value);
                self.place = Place::Value;
            }
            _ if self.top().open == Open::ForHead && self.each_word(token).is_some() => {
                if flags & NO_PLACES != 0 {
                    return wrong(memory);
                }
            }
            _ => self.settle(memory)?,
        }
        Ok(())
    }

    /// `async` was no name if a function follows.
    fn after_async(&mut self, memory: &mut Memory, token: Token) -> Result<Option<Next>, Raised> {
        let top = self.top();
        match token {
            Token::Keyword(Keyword::Function) => {
                let is_statement =
                    top.open == Open::Statement && top.small == START_OF_STATEMENT || top.open == Open::ExportDefault;
                self.place = Place::Value;
                if is_statement {
                    self.close();
                    if !self.can_declare() {
                        return wrong(memory);
                    }
                }
                self.state = State::FunctionWord { is_statement, kind: Function::ASYNC };
            }
            Token::Name(_) if self.is_at_start() => {
                // The scope opens at the arrow.
                self.hash = self.word;
                self.place = Place::Value;
                self.state = State::AsyncArrow;
            }
            Token::Mark(Mark::OpenGroup) => {
                if self.writer.is_on && self.tables.next_scope(self.spot.at) == Some(Region::Arrow) {
                    self.place = Place::Value;
                    self.has_name = false;
                    self.start_function(memory, Region::Arrow, Function::ASYNC)?;
                    return Ok(Some(Next::Done));
                }
                self.settle(memory)?;
                self.emit(memory, Step::Under)?;
                let has_scope = self.open_scope(memory, Region::Group)?;
                if self.writer.is_on {
                    self.open(memory, Open::Call, 0, if has_scope { CALL_SCOPE } else { 0 })?;
                    self.state = State::Argument;
                } else {
                    self.open(memory, Open::Group, IN_PARAMETERS | IS_ASYNC, self.hint.1)?;
                    self.state = State::GroupElement;
                }
            }
            _ => return Ok(None),
        }
        Ok(Some(Next::Done))
    }

    fn start_binary(&mut self, memory: &mut Memory, step: Step) -> Turn {
        if step == Step::Power {
            // `-a ** b` could be two things, so it is neither.
            if self.top().open == Open::Unary {
                return wrong(memory);
            }
            if self.end_operation(memory, POWER + 1)? {
                return Ok(Next::Again);
            }
        } else if self.end_operation(memory, level(step))? {
            return Ok(Next::Again);
        }
        self.open(memory, Open::Binary, step as u8, 0)?;
        self.state = State::Operand;
        Ok(Next::Done)
    }

    // Calls.

    /// The function on the stack, with its `this` below.
    fn settle_callee(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        match core::mem::replace(&mut self.place, Place::Value) {
            Place::Field(name) => self.emit_half(memory, Step::Method, name),
            Place::Index => self.emit(memory, Step::MethodIndex),
            Place::Private => self.emit(memory, Step::MethodPrivate),
            Place::Super => self.emit(memory, Step::MethodSuper),
            place => {
                self.place = place;
                self.settle(memory)?;
                self.emit(memory, Step::Under)
            }
        }
    }

    /// `(` after an operand.
    fn start_call(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let what = if self.top().open == Open::New {
            self.close();
            self.settle(memory)?;
            NEW
        } else {
            self.settle_callee(memory)?;
            PLAIN
        };
        self.state = State::Argument;
        self.open(memory, Open::Call, 0, what)
    }

    fn end_call(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let Context { small: count, at, .. } = self.close();
        let is_gathered = at & IS_GATHERED != 0;
        match at & WHAT {
            PLAIN if is_gathered => self.emit(memory, Step::CallAll)?,
            PLAIN => self.emit_byte(memory, Step::Call, count)?,
            NEW if is_gathered => self.emit(memory, Step::NewAll)?,
            NEW => self.emit_byte(memory, Step::New, count)?,
            PARENT if is_gathered => self.emit(memory, Step::SuperCallAll)?,
            PARENT => self.emit_byte(memory, Step::SuperCall, count)?,
            _ => {
                if is_gathered || count == 0 || count > 2 {
                    return wrong(memory);
                }
                if count == 2 {
                    self.emit(memory, Step::Drop)?;
                }
                self.emit(memory, Step::ImportCall)?;
            }
        }
        if at & CALL_SCOPE != 0 {
            self.close_scope(memory)?;
        }
        self.place = Place::Value;
        self.is_wrapped = false;
        self.state = State::Operator;
        if at & WHAT == PARENT {
            self.start_properties(memory, true)?;
        }
        Ok(())
    }

    // What holds expressions.

    /// The expression ends here, and what it stands in goes on.
    pub(super) fn end_operand(&mut self, memory: &mut Memory, token: Token) -> Turn {
        if self.end_operation(memory, ANY)? {
            return Ok(Next::Again);
        }
        self.state = State::Operand;
        let context = self.top();
        match (context.open, token) {
            (Open::Statement | Open::ForHead | Open::ForStep | Open::EachHead, Token::Mark(Mark::Comma)) => {
                if context.open == Open::EachHead && context.small & 3 != super::statement::IN {
                    return wrong(memory);
                }
                self.end_head_note();
                if context.open != Open::EachHead && context.open != Open::ForStep {
                    let small = if context.open == Open::Statement { 0 } else { 1 };
                    let top = self.top();
                    self.set_top(Context { small, ..top });
                }
                self.emit(memory, Step::Drop)?;
            }
            // A comma where only one value can stand.
            (
                Open::Return
                | Open::Throw
                | Open::Index
                | Open::SuperIndex
                | Open::Template
                | Open::Tagged
                | Open::IfHead
                | Open::WhileHead
                | Open::DoHead
                | Open::SwitchHead
                | Open::Case
                | Open::ForTest,
                Token::Mark(Mark::Comma),
            ) => self.emit(memory, Step::Drop)?,
            (Open::Statement, _) => {
                self.discard(memory)?;
                self.close();
                return self.end_simple(memory, token);
            }
            (Open::ForHead, Token::Mark(Mark::Semicolon)) => {
                self.discard(memory)?;
                self.end_head_note();
                return self.end_simple(memory, token);
            }
            (Open::Let, _) => {
                self.close();
                let named = self.saved_named();
                self.store(memory, named)?;
                self.discard(memory)?;
                self.end_declaration(context.at);
                return self.end_let(memory, token, Kind::from_byte(context.small));
            }
            (Open::EnumValue, Token::Mark(Mark::Comma | Mark::CloseBrace)) => {
                self.close();
                self.end_enum_value(memory, context.at, false)?;
                return Ok(Next::Again);
            }
            (Open::OwnerValue, _) => {
                self.close();
                return self.end_owner_value(memory, token);
            }
            (Open::PatternDefault, _) => {
                self.close();
                self.writer.land(memory, context.at);
                return self.end_pattern_default(memory);
            }
            (Open::PatternKey, Token::Mark(Mark::CloseIndex)) => {
                self.close();
                self.add_pattern_key(memory)?;
            }
            (Open::Return, _) => {
                self.close();
                self.start_return(memory)?;
                return Ok(Next::Again);
            }
            (Open::Throw, _) => {
                self.emit(memory, Step::Throw)?;
                self.close();
                return self.end_simple(memory, token);
            }
            (Open::Concise, _) => {
                self.close();
                if self.frame.kind & Function::GENERATOR != 0 {
                    return wrong(memory);
                }
                self.emit(memory, Step::Return)?;
                self.state = State::EndFunction { is_concise: true };
                return Ok(Next::Again);
            }
            (Open::Default, Token::Mark(Mark::Comma | Mark::CloseGroup)) => {
                self.close();
                let over = self.tables.pop() as u16;
                self.emit_byte(memory, Step::SetArgument, context.small)?;
                self.emit(memory, Step::Drop)?;
                self.writer.land(memory, over);
                self.declared = context.at;
                self.state = State::AfterParam;
                return Ok(Next::Again);
            }
            (Open::CoverDefault, Token::Mark(Mark::Comma | Mark::CloseGroup | Mark::CloseIndex | Mark::CloseBrace)) => {
                self.close();
                if context.at != NOWHERE {
                    self.end_declaration(context.at);
                }
                self.place = Place::Noted;
                self.state = if self.top().open == Open::Object { State::ObjectNext } else { State::Operator };
                return Ok(Next::Again);
            }
            (Open::Group, Token::Mark(Mark::Comma | Mark::CloseGroup)) => {
                if token == Token::Mark(Mark::Comma) {
                    self.add_flags(0, HAS_SEVERAL);
                    self.emit(memory, Step::Drop)?;
                    self.state = State::GroupElement;
                } else {
                    self.state = State::AfterGroup;
                }
                self.is_wrapped = false;
            }
            (Open::Call, Token::Mark(Mark::Comma | Mark::CloseGroup)) => {
                if context.at & IS_GATHERED != 0 {
                    self.emit(memory, Step::Append)?;
                } else {
                    let small = context.small.checked_add(1).ok_or_else(|| memory.raise(Fault::TooLarge))?;
                    self.set_top(Context { small, ..context });
                }
                self.state = State::Argument;
                if token == Token::Mark(Mark::CloseGroup) {
                    self.end_call(memory)?;
                }
            }
            (Open::Index | Open::SuperIndex, Token::Mark(Mark::CloseIndex)) => {
                self.close();
                self.place = if context.open == Open::Index { Place::Index } else { Place::Super };
                self.is_wrapped = false;
                self.state = State::Operator;
            }
            (Open::List, Token::Mark(Mark::Comma | Mark::CloseIndex)) => {
                self.emit(memory, Step::Append)?;
                self.state = State::Element;
                if token == Token::Mark(Mark::CloseIndex) {
                    return Ok(Next::Again);
                }
            }
            (Open::Spread, Token::Mark(Mark::Comma | Mark::CloseIndex | Mark::CloseBrace | Mark::CloseGroup)) => {
                self.close();
                let around = self.top().open;
                self.emit(memory, if around == Open::Object { Step::Fields } else { Step::AppendAll })?;
                self.state = match around {
                    Open::Object => State::ObjectNext,
                    Open::List => State::Element,
                    Open::Group => State::GroupElement,
                    _ => State::Argument,
                };
                if token != Token::Mark(Mark::Comma) || around == Open::Object {
                    return Ok(Next::Again);
                } else if around == Open::Group {
                    self.add_flags(0, if self.writer.is_on { HAS_SEVERAL } else { HAS_SEVERAL | NO_GROUP });
                }
                if !self.writer.is_on && around != Open::Call {
                    // Nothing comes after the rest.
                    self.add_flags(0, NO_NAMES | NO_PLACES);
                }
            }
            (Open::Field, Token::Mark(Mark::Comma | Mark::CloseBrace)) => {
                match context.small {
                    NAMED => self.emit_half(memory, Step::Field, context.at)?,
                    COMPUTED => self.emit(memory, Step::FieldIndex)?,
                    _ => self.emit(memory, Step::Proto)?,
                }
                self.close();
                self.state = State::ObjectNext;
                return Ok(Next::Again);
            }
            (Open::Key, Token::Mark(Mark::CloseIndex)) => {
                self.close();
                self.end_computed_key(context.small);
            }
            (Open::Extends, Token::Mark(Mark::OpenBrace)) => {
                self.close();
                self.state = State::OpenClass;
                return Ok(Next::Again);
            }
            (Open::ClassField, _) => {
                self.close();
                self.end_field(memory, context)?;
                return self.end_class_line(memory, token);
            }
            (Open::IfHead | Open::WhileHead | Open::DoHead | Open::SwitchHead, Token::Mark(Mark::CloseGroup)) => {
                self.end_head(memory, context.open)?;
            }
            (Open::Case, Token::Mark(Mark::Colon)) => self.end_case_value(memory)?,
            (Open::ForTest, Token::Mark(Mark::Semicolon)) => {
                self.close();
                let end = self.jump(memory, Step::JumpUnless, NOWHERE)?;
                self.start_step(memory, end, context.at)?;
            }
            (Open::ForStep, Token::Mark(Mark::CloseGroup)) => {
                self.emit(memory, Step::Drop)?;
                self.end_step(memory)?;
            }
            (Open::EachHead, Token::Mark(Mark::CloseGroup)) => self.end_each_head(memory)?,
            (Open::ExportDefault, _) => {
                self.close();
                self.end_default(memory)?;
                return self.end_simple(memory, token);
            }
            (Open::Choice, Token::Mark(Mark::Colon)) => {
                self.close();
                let end = self.jump(memory, Step::Jump, NOWHERE)?;
                self.writer.land(memory, context.at);
                self.open(memory, Open::Otherwise, 0, end)?;
            }
            (Open::Template | Open::Tagged, Token::Mark(Mark::CloseBrace)) => {
                let mut small = context.small.checked_add(1).ok_or_else(|| memory.raise(Fault::TooLarge))?;
                if context.open == Open::Template && small >= MOST_JOINED {
                    self.emit_byte(memory, Step::Join, small)?;
                    small = 1;
                }
                self.set_top(Context { small, ..context });
                self.state = State::Template;
            }
            _ => return wrong(memory),
        }
        Ok(Next::Done)
    }

    /// `...`, before an argument, an element or the fields of another object.
    pub(super) fn start_spread(&mut self, memory: &Memory) -> Turn {
        self.open(memory, Open::Spread, 0, 0)?;
        self.state = State::Operand;
        Ok(Next::Done)
    }

    pub(super) fn read_expression(&mut self, memory: &mut Memory, token: Token) -> Turn {
        match self.state {
            State::Element => match token {
                Token::Mark(Mark::CloseIndex) => self.end_literal(),
                Token::Mark(Mark::Comma) => {
                    self.emit(memory, Step::Nothing)?;
                    self.emit(memory, Step::Append)?;
                }
                Token::Mark(Mark::Spread) => return self.start_spread(memory),
                _ => return self.start_operand(memory, token),
            },
            State::GroupElement => match token {
                Token::Mark(Mark::CloseGroup) => {
                    self.add_flags(0, NO_GROUP);
                    self.state = State::AfterGroup;
                }
                Token::Mark(Mark::Spread) => return self.start_spread(memory),
                _ => return self.start_operand(memory, token),
            },
            State::Argument => match token {
                Token::Mark(Mark::CloseGroup) => self.end_call(memory)?,
                Token::Mark(Mark::Spread) => {
                    let context = self.top();
                    if context.at & IS_GATHERED == 0 {
                        self.emit_byte(memory, Step::Gather, context.small)?;
                        self.set_top(Context { at: context.at | IS_GATHERED, ..context });
                    }
                    return self.start_spread(memory);
                }
                _ => return self.start_operand(memory, token),
            },
            State::AfterGroup => return self.end_group(memory, token),
            State::Member => {
                self.is_wrapped = false;
                self.state = State::Operator;
                self.place = if token == Token::Private {
                    self.look_up_private(memory)?;
                    Place::Private
                } else {
                    Place::Field(self.any_name(memory, token)?)
                };
            }
            State::AfterOptional => return self.after_optional(memory, token),
            State::AfterNew => {
                if token == Token::Mark(Mark::Dot) {
                    self.close();
                    self.state = State::NewTarget;
                } else {
                    self.state = State::Operand;
                    return Ok(Next::Again);
                }
            }
            State::NewTarget => {
                if token != Token::Name(Soft::Target) || !self.frame.is(Frame::HAS_TARGET) {
                    return wrong(memory);
                }
                self.emit(memory, Step::NewTarget)?;
                return self.end_value();
            }
            State::AfterSuper if !self.frame.is(Frame::HAS_HOME) => return wrong(memory),
            State::AfterSuper => match token {
                Token::Mark(Mark::Dot) => self.state = State::SuperMember,
                Token::Mark(Mark::OpenIndex) => {
                    self.frame.flags |= Frame::USES_SUPER;
                    self.open(memory, Open::SuperIndex, 0, 0)?;
                    self.state = State::Operand;
                }
                Token::Mark(Mark::OpenGroup)
                    if self.top().open != Open::New && (self.frame.is(Frame::HAS_PARENT) || !self.writer.is_on) =>
                {
                    self.open(memory, Open::Call, 0, PARENT)?;
                    self.state = State::Argument;
                }
                _ => return wrong(memory),
            },
            State::SuperMember => {
                self.frame.flags |= Frame::USES_SUPER;
                let name = self.any_name(memory, token)?;
                self.emit_half(memory, Step::Literal, name)?;
                self.place = Place::Super;
                self.state = State::Operator;
            }
            State::AfterImport => match token {
                Token::Mark(Mark::Dot) => self.state = State::ImportMeta,
                Token::Mark(Mark::OpenGroup) if self.top().open != Open::New => {
                    self.open(memory, Open::Call, 0, IMPORT)?;
                    self.state = State::Argument;
                }
                _ => return wrong(memory),
            },
            State::ImportMeta => {
                if token != Token::Name(Soft::Meta) {
                    return wrong(memory);
                }
                self.is_module = true;
                self.emit(memory, Step::ImportMeta)?;
                return self.end_value();
            }
            State::PrivateIn => {
                let top = self.top();
                let is_weaker = match top.open {
                    Open::Binary => level(Step::from_byte(top.small)) < COMPARED,
                    open => open <= Open::Yield || open == Open::Both,
                };
                if token != Token::Keyword(Keyword::In) || !is_weaker {
                    return wrong(memory);
                }
                self.open(memory, Open::Binary, Step::HasPrivate as u8, 0)?;
                self.state = State::Operand;
            }
            State::AfterYield => {
                let is_alone = self.spot.is_new_line
                    || matches!(
                        token,
                        Token::End
                            | Token::Keyword(Keyword::In)
                            | Token::Mark(
                                Mark::CloseGroup
                                    | Mark::CloseIndex
                                    | Mark::CloseBrace
                                    | Mark::Comma
                                    | Mark::Semicolon
                                    | Mark::Colon
                            )
                    );
                if is_alone {
                    self.emit(memory, Step::Undefined)?;
                    self.emit_yield(memory, false)?;
                    self.place = Place::Arrow;
                    self.state = State::Operator;
                    return Ok(Next::Again);
                }
                let is_all = token == Token::Mark(Mark::Binary(Step::Multiply));
                self.open(memory, Open::Yield, is_all as u8, 0)?;
                self.state = State::Operand;
                return Ok(if is_all { Next::Done } else { Next::Again });
            }
            State::Template => return self.read_template(memory, token),
            _ => match token {
                Token::Mark(Mark::Comma) => self.state = State::MemberKey,
                Token::Mark(Mark::CloseBrace) => self.end_literal(),
                _ => return wrong(memory),
            },
        }
        Ok(Next::Done)
    }

    /// The end of an object that ends with a comma or has nothing in it.
    pub(super) fn end_object(&mut self) -> Turn {
        self.end_literal();
        Ok(Next::Done)
    }

    /// After `?.`
    fn after_optional(&mut self, memory: &mut Memory, token: Token) -> Turn {
        if self.starts_args(memory, token)? {
            return Ok(Next::Done);
        }
        let is_call = token == Token::Mark(Mark::OpenGroup);
        if is_call {
            self.settle_callee(memory)?;
        } else {
            self.settle(memory)?;
        }
        if self.top().open != Open::Chain {
            self.open(memory, Open::Chain, 0, NOWHERE)?;
        }
        let chain = self.close().at;
        let chain = self.jump(memory, if is_call { Step::OptionalCall } else { Step::Optional }, chain)?;
        self.open(memory, Open::Chain, 0, chain)?;
        match token {
            Token::Mark(Mark::OpenGroup) => {
                self.open(memory, Open::Call, 0, PLAIN)?;
                self.state = State::Argument;
            }
            Token::Mark(Mark::OpenIndex) => {
                self.open(memory, Open::Index, 0, 0)?;
                self.state = State::Operand;
            }
            _ => {
                self.state = State::Member;
                return Ok(Next::Again);
            }
        }
        Ok(Next::Done)
    }

    /// After a bracket. An arrow makes it the parameters of a function.
    fn end_group(&mut self, memory: &mut Memory, token: Token) -> Turn {
        if token == Token::Mark(Mark::Colon) && self.starts_return(memory)? {
            return Ok(Next::Done);
        }
        let context = self.close();
        let small = context.small;
        if token == Token::Mark(Mark::Arrow) {
            // The second time it was known before.
            if self.writer.is_on || self.spot.is_new_line || small & NO_NAMES != 0 || !self.is_at_start() {
                return wrong(memory);
            }
            told(memory, self.tables.become_arrow())?;
            self.hint = (NOWHERE, context.at);
            self.place = Place::Value;
            self.save_function(memory, Region::Arrow, if small & IS_ASYNC != 0 { Function::ASYNC } else { 0 })?;
            if small & HAS_DEFAULT != 0 {
                self.frame.flags |= Frame::HAS_DEFAULT;
            }
            self.state = State::ArrowBody;
            return Ok(Next::Done);
        }
        if !self.writer.is_on {
            if small & NO_VALUE != 0 || small & NO_GROUP != 0 && small & IS_ASYNC == 0 {
                return wrong(memory);
            }
            self.close_scope(memory)?;
        } else if small & HAS_SCOPE != 0 {
            self.close_scope(memory)?;
        }
        if !self.is_wrapped {
            self.place = Place::Value;
        }
        self.state = State::Operator;
        Ok(Next::Again)
    }

    fn read_template(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let Token::Template { text, raw, is_last } = token else { return wrong(memory) };
        let mut context = self.close();
        if context.open == Open::Template {
            if text != EMPTY_NAME {
                self.emit_half(memory, Step::Literal, text)?;
                context.small += 1;
            }
            if is_last {
                self.emit_byte(memory, Step::Join, context.small)?;
            }
        } else {
            self.save(memory, text as u32 | (raw as u32) << 16)?;
            context.at += 1;
            if is_last {
                self.emit_byte(memory, Step::Call, context.small)?;
                let over = self.jump(memory, Step::Jump, NOWHERE)?;
                let list = self.writer.here();
                self.emit_byte(memory, Step::Texts, context.at as u8)?;
                for index in (0..context.at as usize).rev() {
                    let texts = self.tables.below(index);
                    self.writer.put(memory, &texts.to_le_bytes())?;
                }
                self.tables.depth -= context.at as usize;
                let place = self.tables.pop() as u16;
                self.writer.set(memory, place, &list.to_le_bytes());
                self.writer.land(memory, over);
            }
        }
        if is_last {
            self.is_wrapped = false;
            return self.end_value();
        }
        self.save(memory, context.to_word())?;
        self.state = State::Operand;
        Ok(Next::Done)
    }
}
