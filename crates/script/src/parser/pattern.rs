// SPDX-License-Identifier: GPL-3.0-only

//! Patterns: `{a, b: [c]}` where a name could be.
//!
//! The value of a pattern stands behind it in the file, and has to be there first. So the code of a pattern is jumped over,
//! and the one of the value jumps back to it:
//!
//! ```text
//! Jump D; P: ...; Jump E; D: the value; Jump P; E:
//! ```
//!
//! The code of a pattern finds the value on the stack, and leaves it there.

use super::expression::Goal;
use super::*;

/// Whose a pattern is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(super) enum Whose {
    /// Another pattern's.
    Nested,
    Let,
    Parameter,
    Rest,
    /// It is written, as in `[a, b] = [b, a]`.
    Assign,
    /// Of a `for`, for names that are there already.
    Each,
    Catch,
}

const WHOSE: [Whose; 7] =
    [Whose::Nested, Whose::Let, Whose::Parameter, Whose::Rest, Whose::Assign, Whose::Each, Whose::Catch];

// What an element takes.
/// The next value of the iterator.
const NEXT: u8 = 0;
/// A list of all that are left.
const OTHERS: u8 = 1;
const KEY: u8 = 2;
/// The key is on the stack.
const COMPUTED: u8 = 3;
/// An object of all fields that are left.
const FIELDS: u8 = 4;
/// The value itself.
const WHOLE: u8 = 5;

/// How the names of a pattern are declared, in the low bits of its context. The number of keys on the stack is above.
const KINDS: [Kind; 5] = [Kind::Use, Kind::Let, Kind::Const, Kind::Var, Kind::Bound];
const KIND: u8 = 7;
const ONE_KEY: u8 = 8;
/// Nothing comes after the element that takes the rest, in the number of names.
pub(super) const IS_WHOLE: u16 = 0x8000;

fn kind_of(pattern: Context) -> Kind {
    KINDS.get((pattern.small & KIND) as usize).copied().unwrap_or(Kind::Use)
}

impl<G: Grammar> Parser<'_, G> {
    /// Starts a pattern if there is one.
    pub(super) fn starts_pattern(
        &mut self,
        memory: &mut Memory,
        token: Token,
        whose: Whose,
        kind: Kind,
    ) -> Result<bool, Raised> {
        let is_list = token == Token::Mark(Mark::OpenIndex);
        if !is_list && token != Token::Mark(Mark::OpenBrace) {
            return Ok(false);
        }
        self.start_owned(memory, whose)?;
        // For whoever goes on after it.
        let more = match whose {
            Whose::Let => kind as u32,
            _ => self.frame.parameters as u32,
        };
        let owner = self.tables.pop();
        let over = self.tables.pop();
        self.save(memory, over | more << 16)?;
        self.save(memory, owner)?;
        self.start_pattern(memory, is_list, kind)?;
        Ok(true)
    }

    /// The code of a pattern starts here, and is jumped over.
    pub(super) fn start_owned(&mut self, memory: &mut Memory, whose: Whose) -> Result<(), Raised> {
        let over = self.jump(memory, Step::Jump, NOWHERE)?;
        self.save(memory, over as u32)?;
        self.open(memory, Open::Owner, whose as u8, self.writer.here())
    }

    pub(super) fn start_pattern(&mut self, memory: &mut Memory, is_list: bool, kind: Kind) -> Result<(), Raised> {
        if self.writer.is_on {
            // The first read did not know that it is one, or that nothing has to be known of it.
            self.tables.take_note(self.spot.at, Region::Pattern);
        }
        let small = KINDS.iter().position(|other| *other == kind).unwrap_or(0) as u8;
        if is_list {
            self.emit(memory, Step::Copy)?;
            self.emit_byte(memory, Step::Iterate, 0)?;
            self.state = State::PatternElement;
            self.open(memory, Open::ListPattern, small, 0)
        } else {
            self.emit(memory, Step::Some)?;
            self.state = State::PatternKey;
            self.open(memory, Open::ObjectPattern, small, 0)
        }
    }

    /// Everything that a value goes to in a `for` is read like an element of a pattern.
    pub(super) fn start_target(&mut self, memory: &Memory) -> Result<(), Raised> {
        self.start_element(memory, WHOLE, 0)
    }

    fn start_element(&mut self, memory: &Memory, what: u8, name: u16) -> Result<(), Raised> {
        self.state = State::PatternTarget;
        self.open(memory, Open::Element, what, name)
    }

    /// Puts what an element takes on the stack, above so many values that its goal has there.
    fn take_element(&mut self, memory: &mut Memory, above: u8) -> Result<(), Raised> {
        let element = self.close();
        let pattern = self.top();
        let keys = pattern.small / ONE_KEY;
        if matches!(element.small, OTHERS | FIELDS) {
            self.set_top(Context { at: pattern.at | IS_WHOLE, ..pattern });
        }
        match element.small {
            NEXT => self.emit_byte(memory, Step::Element, above),
            OTHERS => self.emit_byte(memory, Step::Others, above),
            KEY if keys + above == 0 => self.emit_half(memory, Step::GetKeep, element.at),
            KEY => {
                self.emit_byte(memory, Step::Reach, keys + above)?;
                self.emit_half(memory, Step::Get, element.at)
            }
            COMPUTED if keys == 1 && above == 0 => self.emit(memory, Step::IndexKeep),
            COMPUTED => {
                self.emit_byte(memory, Step::Reach, keys + above)?;
                self.emit_byte(memory, Step::Reach, above + 1)?;
                self.emit(memory, Step::Index)
            }
            FIELDS => {
                for _ in 0..=keys {
                    self.emit_byte(memory, Step::Reach, keys + above)?;
                }
                for index in (1..=pattern.at as usize).rev() {
                    let name = self.tables.below(index) as u16;
                    self.emit_half(memory, Step::Literal, name)?;
                }
                let count = u8::try_from(keys as u16 + pattern.at).map_err(|_| memory.raise(Fault::TooLarge))?;
                self.emit_byte(memory, Step::FieldsBut, count)
            }
            _ => self.emit_byte(memory, Step::Reach, above),
        }
    }

    /// It is known where an element goes.
    fn bind(&mut self, memory: &mut Memory, goal: Goal) -> Result<(), Raised> {
        self.take_element(memory, goal.below())?;
        self.state = State::PatternBind;
        self.open_goal(memory, Open::Bind, goal, 0)
    }

    fn end_bind(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.next_hint = NO_HINT;
        let (goal, _) = self.close_goal();
        self.emit_store(memory, goal)?;
        self.emit(memory, Step::Drop)?;
        if self.top().open == Open::Owner { self.end_owned(memory) } else { self.go_next() }
    }

    fn go_next(&mut self) -> Result<(), Raised> {
        self.state = State::PatternNext;
        Ok(())
    }

    /// The expression that an element goes to has ended.
    pub(super) fn end_target(&mut self, memory: &mut Memory) -> Turn {
        let goal = self.settle_for_change(memory, false)?;
        self.close();
        self.bind(memory, goal)?;
        Ok(Next::Again)
    }

    /// A key is on the stack.
    pub(super) fn add_pattern_key(&mut self, memory: &Memory) -> Result<(), Raised> {
        let pattern = self.top();
        let small = pattern.small.checked_add(ONE_KEY).ok_or_else(|| memory.raise(Fault::TooLarge))?;
        self.set_top(Context { small, ..pattern });
        self.member = Member { flags: Member::COMPUTED, ..Member::default() };
        self.state = State::PatternAfterKey;
        Ok(())
    }

    fn end_pattern(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let pattern = self.close();
        self.tables.depth -= (pattern.at & !IS_WHOLE) as usize;
        if pattern.open == Open::ListPattern {
            self.emit(memory, Step::CloseIterator)?;
        }
        for _ in 0..pattern.small / ONE_KEY {
            self.emit(memory, Step::Drop)?;
        }
        self.end_owned(memory)
    }

    /// The code of a pattern ends here.
    fn end_owned(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let owner = self.close();
        let word = self.tables.pop();
        let end = self.jump(memory, Step::Jump, NOWHERE)?;
        self.writer.land(memory, word as u16);
        self.save(memory, end as u32 | word & 0xffff_0000)?;
        self.save(memory, owner.to_word())?;
        self.state = State::AfterPattern;
        Ok(())
    }

    /// The value is on the stack, and the pattern takes it apart. It gives what was kept for later.
    pub(super) fn use_pattern(&mut self, memory: &mut Memory) -> Result<u16, Raised> {
        let owner = self.close();
        let word = self.tables.pop();
        self.emit_half(memory, Step::Jump, owner.at)?;
        self.writer.land(memory, word as u16);
        Ok((word >> 16) as u16)
    }

    /// The names of a pattern have their values now.
    pub(super) fn end_pattern_names(&mut self) {
        if self.writer.is_on {
            self.tables.end_all_marked();
        } else {
            self.tables.end_all_pending();
        }
    }

    fn end_nested(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.use_pattern(memory)?;
        self.emit(memory, Step::Drop)?;
        self.go_next()
    }

    /// The value for when there is none is on the stack.
    pub(super) fn end_pattern_default(&mut self, memory: &mut Memory) -> Turn {
        if self.top().open == Open::Owner {
            self.end_nested(memory)?;
        } else {
            self.end_bind(memory)?;
        }
        Ok(Next::Again)
    }

    /// `=` after an element. `depth` is how far below the pattern is.
    fn start_pattern_default(&mut self, memory: &mut Memory, depth: usize) -> Turn {
        let pattern = self.below(depth);
        if pattern.open == Open::Owner || pattern.at & IS_WHOLE != 0 {
            return wrong(memory);
        }
        let over = self.jump(memory, Step::Defined, NOWHERE)?;
        self.open(memory, Open::PatternDefault, 0, over)?;
        self.state = State::Operand;
        Ok(Next::Done)
    }

    /// The value behind a pattern is on the stack.
    pub(super) fn end_owner_value(&mut self, memory: &mut Memory, token: Token) -> Turn {
        match self.whose() {
            Whose::Let => {
                let kind = self.use_pattern(memory)?;
                self.discard(memory)?;
                self.end_pattern_names();
                self.end_let(memory, token, Kind::from_byte(kind as u8))
            }
            Whose::Parameter => {
                let index = (self.tables.below(1) >> 16) as u8;
                self.emit_byte(memory, Step::SetArgument, index)?;
                self.emit(memory, Step::Drop)?;
                // Where to go when it is given is below the pattern.
                let owner = self.tables.pop();
                let word = self.tables.pop();
                let over = self.tables.pop() as u16;
                self.save(memory, word)?;
                self.save(memory, owner)?;
                self.writer.land(memory, over);
                self.use_parameter(memory)?;
                Ok(Next::Again)
            }
            _ => {
                self.use_pattern(memory)?;
                self.place = Place::Value;
                self.is_wrapped = false;
                self.state = State::Operator;
                Ok(Next::Again)
            }
        }
    }

    fn whose(&self) -> Whose {
        WHOSE.get(self.top().small as usize).copied().unwrap_or(Whose::Nested)
    }

    fn use_parameter(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let index = (self.tables.below(1) >> 16) as u8;
        self.emit_byte(memory, Step::Argument, index)?;
        self.use_pattern(memory)?;
        self.emit(memory, Step::Drop)?;
        self.end_pattern_names();
        self.end_parameter();
        Ok(())
    }

    fn after_pattern(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let has_value = token == Token::Mark(Mark::Assign(None));
        let whose = self.whose();
        let can_have_type = !matches!(whose, Whose::Nested | Whose::Assign | Whose::Each);
        if can_have_type && self.starts_type(memory, token)? {
            return Ok(Next::Done);
        }
        match whose {
            Whose::Parameter if G::HAS_TYPES && token == Token::Mark(Mark::Question) => return Ok(Next::Done),
            Whose::Nested if has_value => return self.start_pattern_default(memory, 2),
            Whose::Nested => self.end_nested(memory)?,
            Whose::Let | Whose::Assign | Whose::Parameter if has_value => {
                if whose == Whose::Parameter {
                    let owner = self.tables.pop();
                    let word = self.tables.pop();
                    self.start_parameter_default(memory, (word >> 16) as u8)?;
                    self.save(memory, word)?;
                    self.save(memory, owner)?;
                }
                self.open(memory, Open::OwnerValue, 0, 0)?;
                self.state = State::Operand;
                return Ok(Next::Done);
            }
            Whose::Let | Whose::Each => {
                let Some(each) = self.each_word(token) else { return wrong(memory) };
                if whose == Whose::Let {
                    let owner = self.tables.pop();
                    let word = self.tables.pop();
                    let head = self.close();
                    if head.open != Open::ForHead || head.small != 0 {
                        return wrong(memory);
                    }
                    self.save(memory, word)?;
                    self.save(memory, owner)?;
                }
                return self.start_each(memory, each, NOWHERE);
            }
            Whose::Parameter => self.use_parameter(memory)?,
            Whose::Rest => {
                let index = (self.tables.below(1) >> 16) as u8;
                self.emit_byte(memory, Step::Rest, index)?;
                self.use_pattern(memory)?;
                self.emit(memory, Step::Drop)?;
                self.end_pattern_names();
                self.state = State::EndParams;
            }
            Whose::Catch => {
                self.use_pattern(memory)?;
                self.emit(memory, Step::Drop)?;
                self.end_pattern_names();
                self.state = State::CatchClose;
            }
            Whose::Assign => return wrong(memory),
        }
        Ok(Next::Again)
    }

    pub(super) fn read_pattern(&mut self, memory: &mut Memory, token: Token) -> Turn {
        match self.state {
            State::PatternElement => {
                self.before = self.spot.line;
                match token {
                    Token::Mark(Mark::CloseIndex) => self.end_pattern(memory)?,
                    Token::Mark(Mark::Comma) => {
                        self.emit_byte(memory, Step::Element, 0)?;
                        self.emit(memory, Step::Drop)?;
                    }
                    Token::Mark(Mark::Spread) => self.start_element(memory, OTHERS, 0)?,
                    _ => {
                        self.start_element(memory, NEXT, 0)?;
                        return Ok(Next::Again);
                    }
                }
            }
            State::PatternKey => {
                self.before = self.spot.line;
                match token {
                    Token::Mark(Mark::CloseBrace) => self.end_pattern(memory)?,
                    Token::Mark(Mark::Spread) => self.start_element(memory, FIELDS, 0)?,
                    Token::Mark(Mark::OpenIndex) => {
                        self.open(memory, Open::PatternKey, 0, 0)?;
                        self.state = State::Operand;
                    }
                    Token::Number(_) => {
                        self.emit_key(memory, token)?;
                        self.add_pattern_key(memory)?;
                    }
                    _ => {
                        let name = match token {
                            Token::Text(name) => self.text_key(memory, name)?,
                            _ => self.any_name(memory, token)?,
                        };
                        self.hash = self.word;
                        let is_short = matches!(token, Token::Name(_));
                        self.member = Member { name, is_short, ..Member::default() };
                        self.state = State::PatternAfterKey;
                    }
                }
            }
            State::PatternAfterKey => {
                let Member { name, is_short, .. } = self.member;
                let is_computed = self.member.is(Member::COMPUTED);
                if !is_computed {
                    // The rest does not have it.
                    let pattern = self.close();
                    self.save(memory, name as u32)?;
                    self.save(memory, Context { at: pattern.at + 1, ..pattern }.to_word())?;
                }
                self.start_element(memory, if is_computed { COMPUTED } else { KEY }, name)?;
                if token != Token::Mark(Mark::Colon) {
                    if !is_short {
                        return wrong(memory);
                    }
                    (self.word, self.text) = (self.hash, name);
                    self.bind_name(memory)?;
                    return Ok(Next::Again);
                }
            }
            State::PatternTarget => return self.read_target(memory, token),
            State::PatternBind => {
                if token == Token::Mark(Mark::Assign(None)) {
                    return self.start_pattern_default(memory, 3);
                }
                self.end_bind(memory)?;
                return Ok(Next::Again);
            }
            State::PatternNext => match (self.top().open, token) {
                (_, Token::Mark(Mark::Comma)) if self.top().at & IS_WHOLE != 0 => return wrong(memory),
                (Open::ListPattern, Token::Mark(Mark::Comma)) => self.state = State::PatternElement,
                (Open::ObjectPattern, Token::Mark(Mark::Comma)) => self.state = State::PatternKey,
                (Open::ListPattern, Token::Mark(Mark::CloseIndex))
                | (Open::ObjectPattern, Token::Mark(Mark::CloseBrace)) => self.end_pattern(memory)?,
                _ => return wrong(memory),
            },
            _ => return self.after_pattern(memory, token),
        }
        Ok(Next::Done)
    }

    /// An element goes to the name of the token.
    fn bind_name(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let kind = kind_of(self.below(1));
        if kind == Kind::Use {
            self.place = Place::Name(self.look_up(memory)?);
            let goal = self.settle_for_change(memory, false)?;
            return self.bind(memory, goal);
        }
        self.declare(memory, kind)?;
        if self.writer.is_on && kind != Kind::Var {
            let name = self.tables.name(self.declared as usize);
            self.tables.set_name(self.declared as usize, name.with(Name::PENDING));
        }
        self.next_hint = (self.declared_place.text, self.declared);
        self.bind(memory, Goal::to_name(self.declared_place))
    }

    fn read_target(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let around = self.below(1);
        let kind = if around.open == Open::Owner { Kind::Use } else { kind_of(around) };
        let is_list = token == Token::Mark(Mark::OpenIndex);
        let is_expression =
            kind == Kind::Use && self.writer.is_on && self.tables.next_scope(self.spot.at) == Some(Region::Value);
        if !is_expression && (is_list || token == Token::Mark(Mark::OpenBrace)) {
            if self.top().small == FIELDS {
                return wrong(memory);
            } else if around.open == Open::Owner {
                self.close();
            } else {
                self.take_element(memory, 0)?;
                self.start_owned(memory, Whose::Nested)?;
            }
            self.start_pattern(memory, is_list, kind)?;
        } else if kind == Kind::Use {
            self.open(memory, Open::Target, 0, 0)?;
            self.state = State::Operand;
            return Ok(Next::Again);
        } else {
            self.expect_name(memory, token)?;
            self.bind_name(memory)?;
        }
        Ok(Next::Done)
    }
}
