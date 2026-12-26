// SPDX-License-Identifier: GPL-3.0-only

//! What TypeScript has beside types and gives code: `enum`, `namespace` and `import a = b`.
//!
//! An `enum` and a block of a `namespace` are a function that runs at once and gets an object, as TypeScript writes them:
//!
//! ```text
//! (function (owner) { ... })(N || (N = {}))
//! ```
//!
//! The object is the first name in the scope of that function. What the block exports is a field of it, wherever that is
//! used: in the block, and in every other one with the same name.
//!
//! Only at its end is it known whether a `namespace` has anything but types. So the first read declares the name there, and
//! the second one goes over a block that gives no code.

use super::*;
use crate::code::known_word;
use crate::word::Word;

// What a block is.
const IS_ENUM: u8 = 1;
/// It is a field of the block around it.
const IS_FIELD: u8 = 2;
/// `A.B`: the one around it ends in the same place.
const IS_INSIDE: u8 = 4;
/// There is more in it than types.
pub(super) const HAS_CODE: u8 = 8;

impl<G: Grammar> Parser<'_, G> {
    pub(super) fn read_space(&mut self, memory: &mut Memory, token: Token) -> Turn {
        match self.state {
            State::SpaceName { is_enum, is_inside } => {
                self.expect_name(memory, token)?;
                let small = if is_enum { IS_ENUM | HAS_CODE } else { 0 } | if is_inside { IS_INSIDE } else { 0 };
                return self.start_space(memory, small);
            }
            State::SpaceNext => {
                let is_enum = self.top().small & IS_ENUM != 0;
                if token == Token::Mark(Mark::Dot) && !is_enum {
                    self.exports = Exports::Fields;
                    self.state = State::SpaceName { is_enum, is_inside: true };
                    return Ok(Next::Done);
                }
                expect(memory, token, Mark::OpenBrace)?;
                self.state = State::Statement;
                if is_enum {
                    // One less than the first value.
                    self.emit_byte(memory, Step::Byte, 1)?;
                    self.emit(memory, Step::Negate)?;
                    self.state = State::EnumKey;
                }
            }
            State::EnumKey => {
                if token == Token::Mark(Mark::CloseBrace) {
                    self.state = State::EndSpace;
                    return Ok(Next::Done);
                }
                self.before = self.spot.line;
                let name = if let Token::Text(name) = token {
                    name
                } else {
                    self.declare_as(memory, self.word, Kind::Member, 0)?;
                    self.any_name(memory, token)?
                };
                self.member = Member { name, ..Member::default() };
                self.state = State::EnumNext;
            }
            State::EnumNext => {
                let name = self.member.name;
                if token == Token::Mark(Mark::Assign(None)) {
                    self.emit(memory, Step::Drop)?;
                    self.open(memory, Open::EnumValue, 0, name)?;
                    self.state = State::Operand;
                    return Ok(Next::Done);
                }
                self.emit_byte(memory, Step::Byte, 1)?;
                self.emit(memory, Step::Add)?;
                self.end_enum_value(memory, name, true)?;
                return Ok(Next::Again);
            }
            _ => match token {
                Token::Mark(Mark::Comma) => self.state = State::EnumKey,
                Token::Mark(Mark::CloseBrace) => self.state = State::EndSpace,
                _ => return wrong(memory),
            },
        }
        Ok(Next::Done)
    }

    /// The value of a member is on the stack, and stays there for the next one. A number gives the name of the member too.
    pub(super) fn end_enum_value(&mut self, memory: &mut Memory, name: u16, is_number: bool) -> Result<(), Raised> {
        let owner = self.owner();
        self.emit(memory, Step::Copy)?;
        self.load(memory, owner)?;
        self.emit(memory, Step::Swap)?;
        self.emit_half(memory, Step::Set, name)?;
        let mut over = NOWHERE;
        if !is_number {
            self.emit(memory, Step::Copy)?;
            self.emit(memory, Step::Typeof)?;
            self.emit_half(memory, Step::Literal, known_word(Word::String))?;
            self.emit(memory, Step::NotEqual)?;
            over = self.jump(memory, Step::JumpUnless, NOWHERE)?;
        }
        self.load(memory, owner)?;
        self.emit(memory, Step::Swap)?;
        self.emit_half(memory, Step::Literal, name)?;
        self.emit(memory, Step::SetIndex)?;
        self.writer.land(memory, over);
        self.emit(memory, Step::Drop)?;
        self.state = State::EnumComma;
        Ok(())
    }

    // The function around it.

    /// The token is the name.
    fn start_space(&mut self, memory: &mut Memory, small: u8) -> Turn {
        if self.writer.is_on && self.tables.take_types(self.spot.at) {
            return self.skip_space(memory);
        }
        let is_field = self.are_fields();
        if self.writer.is_on {
            self.declare(memory, Kind::Space)?;
            self.end_declaration(self.declared);
            self.save_named(memory, self.declared_place)?;
        } else {
            self.word.to_words().into_iter().try_for_each(|word| self.save(memory, word))?;
        }
        self.save(memory, self.exports.to_word())?;
        self.exports = Exports::No;
        let mut at = self.jump(memory, Step::Function, NOWHERE)?;
        if !self.writer.is_on {
            told(memory, self.tables.open_space(self.spot.at, self.word, is_field))?;
            at = self.tables.scope;
        } else if self.tables.next_scope(self.spot.at) != Some(Region::Space) {
            return Err(memory.raise(Fault::Changed));
        }
        let flags = Frame::IS_INSIDE | Frame::IN_BODY;
        self.start_frame(memory, Frame { name: NOWHERE, parameters: 1, length: 1, flags, ..Frame::default() })?;
        self.write_body(memory)?;
        if self.writer.is_on {
            self.enter_scope(memory)?;
        }
        self.state = State::StartSpace;
        self.open(memory, Open::Space, small | if is_field { IS_FIELD } else { 0 }, at)?;
        Ok(Next::Done)
    }

    /// The scope is open, and the object goes there.
    pub(super) fn end_space_head(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.state = State::SpaceNext;
        self.emit_byte(memory, Step::Argument, 0)?;
        self.store(memory, self.owner())?;
        self.emit(memory, Step::Drop)
    }

    /// The object of the block that is read.
    fn owner(&self) -> Named {
        if self.writer.is_on { self.first(self.tables.get(self.tables.scope).names as usize, 0) } else { Named::GLOBAL }
    }

    pub(super) fn end_space(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let context = self.close();
        self.before = self.spot.line;
        if context.small & IS_ENUM != 0 {
            self.emit(memory, Step::Drop)?;
        }
        self.emit(memory, Step::Undefined)?;
        self.emit(memory, Step::Return)?;
        self.write_frame(memory);
        if self.writer.is_on {
            self.leave_scope();
        } else {
            self.tables.close_space(context.small & HAS_CODE != 0);
        }
        self.restore_frame();
        self.state = State::AfterSpace;
        self.save(memory, context.to_word())
    }

    /// The scope around it is open again, and the function gets the object.
    pub(super) fn after_space(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let Context { small, at, .. } = self.close();
        self.exports = Exports::from_word(self.tables.pop());
        self.state = if small & IS_INSIDE != 0 { State::EndSpace } else { State::EndStatement };
        if !self.writer.is_on {
            let short = self.tables.pop();
            let hash = Hash::from_words([self.tables.pop(), short]);
            if small & HAS_CODE != 0 {
                let flags = if small & IS_FIELD != 0 { Name::EXPORTED } else { 0 };
                told(memory, self.tables.declare_space(hash, at, flags))?;
                if self.top().open == Open::Space {
                    self.add_flags(0, HAS_CODE);
                }
            }
            return Ok(());
        }
        let named = self.saved_named();
        self.writer.land(memory, at);
        self.emit(memory, Step::Under)?;
        let owner = self.owner();
        if small & IS_FIELD != 0 {
            self.load(memory, owner)?;
            self.emit_half(memory, Step::Get, named.text)?;
        } else {
            self.load(memory, named)?;
        }
        let over = self.jump(memory, Step::Or, NOWHERE)?;
        self.emit(memory, Step::Object)?;
        if small & IS_FIELD != 0 {
            self.load(memory, owner)?;
            self.emit(memory, Step::Swap)?;
            self.emit_half(memory, Step::Set, named.text)?;
            self.writer.land(memory, over);
            self.store(memory, named)?;
        } else {
            self.store(memory, named)?;
            self.writer.land(memory, over);
        }
        self.emit_byte(memory, Step::Call, 1)?;
        self.discard(memory)
    }

    /// Whether what is declared here belongs to a block that exports it.
    pub(super) fn are_fields(&self) -> bool {
        G::HAS_TYPES && self.exports == Exports::Fields && self.tables.get(self.tables.scope).region == Region::Space
    }

    /// A function or a class of a block is there, and becomes a field too if it is exported.
    pub(super) fn export_field(&mut self, memory: &mut Memory, named: Named) -> Result<(), Raised> {
        if !self.writer.is_on || !self.are_fields() {
            return Ok(());
        }
        self.load(memory, self.owner())?;
        self.load(memory, named)?;
        self.emit_half(memory, Step::Set, named.text)?;
        self.emit(memory, Step::Drop)
    }

    // `import a = b`

    /// The token is the `=`. A name that only types use is left out.
    pub(super) fn start_alias(&mut self, memory: &mut Memory) -> Turn {
        (self.word, self.text) = (self.hash, self.member.name);
        if self.writer.is_on && self.tables.find(self.word).is_none() {
            return self.skip_alias(memory);
        }
        self.declare(memory, Kind::Alias)?;
        if !self.writer.is_on && self.exports != Exports::No {
            self.tables.give_name(self.declared);
        }
        self.save_named(memory, self.declared_place)?;
        self.open(memory, Open::Let, Kind::Const as u8, self.declared)?;
        self.next_hint = (self.declared_place.text, self.declared);
        self.state = State::Operand;
        Ok(Next::Done)
    }
}
