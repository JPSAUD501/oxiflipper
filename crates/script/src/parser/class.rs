// SPDX-License-Identifier: GPL-3.0-only

//! Classes, and the members that they share with objects.
//!
//! A class is on the stack with its prototype, and every method goes there where it stands. What runs later, which is the
//! values of the fields, stands between them and is jumped over. The parts are a chain, and two functions at the end of the
//! class run it: one for each new object, and one for the class.

use super::expression::{self, NO_NAMES, NO_PLACES, NO_VALUE};
use super::*;
use crate::code::{BYTE_NAMES, Function, GETTER, METHOD, SETTER, TEXT_HEAD, known_name};
use crate::fault::Missing;

/// A member of a class, of an object or of a pattern, as far as it is read.
#[derive(Clone, Copy, Default)]
pub(super) struct Member {
    pub name: u16,
    pub flags: u8,
    /// Its flags, if what looks like its name turns out to be the word before it.
    pub next: u8,
    /// It can also stand for a value.
    pub is_short: bool,
    /// The word before it only says something to TypeScript.
    pub is_plain: bool,
}

impl Member {
    const STATIC: u8 = 1;
    const GET: u8 = 2;
    const SET: u8 = 4;
    const ASYNC: u8 = 8;
    const GENERATOR: u8 = 16;
    const PRIVATE: u8 = 32;
    /// Its key is on the stack.
    pub const COMPUTED: u8 = 64;
    const CONSTRUCTOR: u8 = 128;
    /// Of a field: its value has a scope.
    const HAS_SCOPE: u8 = Self::CONSTRUCTOR;
    /// Of the word before it.
    const ACCESSOR: u8 = Self::CONSTRUCTOR;

    pub fn is(self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

// What a class is.
const IS_STATEMENT: u8 = 1;
const IS_DERIVED: u8 = 2;
const HAS_SCOPE: u8 = 4;

/// Code that runs later: where its first part starts, and the jump at the end of its last one.
type Chain = [u16; 2];
const EMPTY: Chain = [NOWHERE; 2];

// Which chain.
/// The private methods of each new object, which are there before its fields.
const FIRST: usize = 0;
/// The fields that the parameters of the constructor are. They get their values in the constructor.
const PARAMETERS: usize = 1;
const OWN: usize = 2;
const SHARED: usize = 3;

/// In a part of those: where the name of the field is, and the next part.
const PROPERTY_NAME: u16 = 3;
const PROPERTY_NEXT: u16 = 7;

/// The class that is read, in words of the stack below its context.
#[derive(Clone, Copy)]
struct Class {
    chains: [Chain; 4],
    /// The step that makes the constructor, as long as there is none.
    closure: u16,
    /// Its name inside of itself.
    record: u16,
    name: u16,
    /// The class around it.
    outer: u16,
    /// The names that the frames of the two functions have.
    most: [u8; 2],
    flags: u8,
}

const CLASS: usize = 7;

impl Class {
    fn to_words(self) -> [u32; CLASS] {
        let pair = |[low, high]: [u16; 2]| low as u32 | (high as u32) << 16;
        let [first, parameters, own, shared] = self.chains.map(pair);
        let [a, b] = self.most;
        let last = u32::from_le_bytes([a, b, self.flags, 0]);
        let (places, name) = (pair([self.closure, self.record]), pair([self.name, self.outer]));
        [first, parameters, own, shared, places, name, last]
    }

    fn from_words([first, parameters, own, shared, places, name, last]: [u32; CLASS]) -> Self {
        let pair = |word: u32| [word as u16, (word >> 16) as u16];
        let ([closure, record], [name, outer]) = (pair(places), pair(name));
        let [a, b, flags, _] = last.to_le_bytes();
        let chains = [first, parameters, own, shared].map(pair);
        Self { chains, closure, record, name, outer, most: [a, b], flags }
    }
}

impl<G: Grammar> Parser<'_, G> {
    fn class(&self) -> Class {
        let at = self.class as usize;
        Class::from_words([6, 5, 4, 3, 2, 1, 0].map(|index| self.tables.at(at.saturating_sub(index))))
    }

    fn set_class(&mut self, class: Class) {
        for (index, word) in class.to_words().into_iter().enumerate() {
            self.tables.set_at(self.class as usize + index + 1 - CLASS, word);
        }
    }

    /// Whether a name of the code is this one. Only the second read knows.
    fn is_named(&self, memory: &Memory, name: u16, text: &str) -> bool {
        if !self.writer.is_on {
            false
        } else if let Some(word) = known_name(name) {
            word.text() == text
        } else {
            name < self.writer.here()
                && memory.code_half(name as usize + 3) as usize == text.len()
                && memory.code(name as usize + TEXT_HEAD, text.len()) == text.as_bytes()
        }
    }

    /// The class has a field of that name, which cannot be written.
    fn is_static_prototype(&self, memory: &Memory) -> bool {
        let member = self.member;
        member.is(Member::STATIC)
            && !member.is(Member::PRIVATE | Member::COMPUTED)
            && self.is_named(memory, member.name, "prototype")
    }

    /// A getter takes nothing, and a setter one value.
    pub(super) fn has_right_parameters(&self, member: u8) -> bool {
        match member & (Member::GET | Member::SET) {
            0 => true,
            Member::GET => self.frame.parameters == 0,
            _ => self.frame.parameters == 1,
        }
    }

    pub(super) fn read_class(&mut self, memory: &mut Memory, token: Token) -> Turn {
        match self.state {
            State::ClassName { is_statement } => {
                self.has_name = matches!(token, Token::Name(_));
                self.state = State::ClassHead { is_statement };
                if self.has_name {
                    self.hint = (self.token_text(memory)?, NOWHERE);
                    if is_statement {
                        self.declare(memory, Kind::Class)?;
                    }
                    self.hash = self.word;
                } else if is_statement {
                    self.declare_default(memory, Kind::Class)?;
                }
                if is_statement {
                    self.save_named(memory, self.declared_place)?;
                    self.save(memory, self.declared as u32)?;
                }
                return Ok(if self.has_name { Next::Done } else { Next::Again });
            }
            State::ClassHead { is_statement } => {
                if G::HAS_TYPES && token == Token::Keyword(Keyword::Implements) {
                    return self.start_types(memory, self.state);
                } else if !self.starts_args(memory, token)? {
                    return self.start_class(memory, token, is_statement);
                }
            }
            State::OpenClass => {
                expect(memory, token, Mark::OpenBrace)?;
                let mut class = self.class();
                if class.flags & IS_DERIVED == 0 {
                    self.emit(memory, Step::Nothing)?;
                }
                class.closure = self.jump(memory, Step::Closure, NOWHERE)?;
                self.emit(memory, Step::Class)?;
                self.set_class(class);
                self.end_early(class.record);
                self.open(memory, Open::Class, 0, 0)?;
                self.state = State::MemberKey;
            }
            State::MemberKey => {
                self.member = Member::default();
                self.before = self.spot.line;
                match (token, self.top().open == Open::Class) {
                    (Token::Mark(Mark::CloseBrace), true) => self.end_class(memory)?,
                    (Token::Mark(Mark::CloseBrace), false) => return self.end_object(),
                    (Token::Mark(Mark::Semicolon), true) => {}
                    (Token::Mark(Mark::Spread), false) => return self.start_spread(memory),
                    (Token::Mark(Mark::Binary(Step::Multiply)), _) => return self.read_key(memory, token),
                    (_, true) if self.can_try() => return self.start_erased_member(memory),
                    (Token::Mark(Mark::At), _) => return Err(memory.raise(Fault::Unsupported(Missing::Decorator))),
                    _ => return self.read_key(memory, token),
                }
            }
            State::MemberMore => return self.read_key(memory, token),
            State::MemberWord => return self.after_member_word(memory, token),
            _ => return self.after_key(memory, token),
        }
        Ok(Next::Done)
    }

    /// `extends` or `{`
    fn start_class(&mut self, memory: &mut Memory, token: Token, is_statement: bool) -> Turn {
        let is_derived = token == Token::Keyword(Keyword::Extends);
        if !is_derived {
            expect(memory, token, Mark::OpenBrace)?;
        }
        let has_scope = self.open_scope(memory, Region::Block)?;
        let mut record = NOWHERE;
        if self.has_name {
            self.declare_as(memory, self.hash, Kind::Const, if is_derived { Name::PENDING } else { 0 })?;
            record = self.declared;
        } else if !self.writer.is_on && self.hint.1 != NOWHERE {
            self.tables.give_name(self.hint.1);
        }
        let flags = if is_statement { IS_STATEMENT } else { 0 }
            | if is_derived { IS_DERIVED } else { 0 }
            | if has_scope { HAS_SCOPE } else { 0 };
        let (name, outer) = (self.hint.0, self.class);
        let class = Class { chains: [EMPTY; 4], closure: NOWHERE, record, name, outer, most: [0; 2], flags };
        class.to_words().into_iter().try_for_each(|word| self.save(memory, word))?;
        self.class = u16::try_from(self.tables.depth).map_err(|_| memory.raise(Fault::TooLarge))?;
        if is_derived {
            self.open(memory, Open::Extends, 0, 0)?;
            self.state = State::Operand;
            return Ok(Next::Done);
        }
        self.state = State::OpenClass;
        Ok(Next::Again)
    }

    /// In the first read: from here on, whoever uses the name of the class runs when it is there.
    fn end_early(&mut self, record: u16) {
        if !self.writer.is_on && record != NOWHERE {
            self.tables.end_pending(record);
        }
    }

    // The name of a member.

    fn read_key(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let is_class = self.top().open == Open::Class;
        let Member { flags, .. } = self.member;
        self.state = State::AfterKey;
        match token {
            Token::Mark(Mark::Binary(Step::Multiply))
                if flags & (Member::GET | Member::SET | Member::GENERATOR) == 0 =>
            {
                self.member.flags |= Member::GENERATOR;
                self.state = State::MemberMore;
            }
            Token::Private if is_class => {
                let pair = match flags & (Member::GET | Member::SET) {
                    0 => 0,
                    Member::GET => Name::GETTER,
                    _ => Name::SETTER,
                };
                self.declare_as(memory, self.word, Kind::Private, Name::CAPTURED | pair)?;
                self.hash = self.word;
                self.member.name = self.token_text(memory)?;
                self.member.flags |= Member::PRIVATE;
                if self.is_named(memory, self.member.name, "#constructor") {
                    return wrong(memory);
                }
                if self.writer.is_on {
                    self.write_first(memory, self.member.name);
                }
            }
            Token::Number(_) => {
                self.start_key(memory)?;
                self.emit_key(memory, token)?;
                self.member.flags |= Member::COMPUTED;
            }
            Token::Mark(Mark::OpenIndex) => {
                self.start_key(memory)?;
                if !self.writer.is_on && is_class {
                    let record = self.class().record;
                    if record != NOWHERE {
                        self.tables.start_pending(record);
                    }
                }
                self.open(memory, Open::Key, flags, 0)?;
                self.state = State::Operand;
            }
            Token::Text(name) => self.member.name = self.text_key(memory, name)?,
            _ => {
                self.member.name = self.any_name(memory, token)?;
                self.member.is_short = flags == 0 && matches!(token, Token::Name(_));
                self.hash = self.word;
                let is_first = flags & !Member::STATIC == 0;
                let is_modifier = matches!(
                    token,
                    Token::Name(Soft::Readonly | Soft::Override | Soft::Abstract | Soft::Declare)
                        | Token::Keyword(Keyword::Access)
                );
                self.member.is_plain = is_modifier && G::HAS_TYPES && is_first && is_class;
                self.member.next = match token {
                    _ if self.member.is_plain => flags,
                    Token::Name(Soft::Get) if is_first => flags | Member::GET,
                    Token::Name(Soft::Set) if is_first => flags | Member::SET,
                    Token::Name(Soft::Async) if is_first => flags | Member::ASYNC,
                    Token::Name(Soft::Accessor) if is_first && is_class => Member::ACCESSOR,
                    Token::Keyword(Keyword::Static) if flags == 0 && is_class => Member::STATIC,
                    _ => return Ok(Next::Done),
                };
                self.state = State::MemberWord;
            }
        }
        Ok(Next::Done)
    }

    /// A key goes on the stack, above what it belongs to.
    fn start_key(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.member.is(Member::STATIC) { self.emit(memory, Step::Swap) } else { Ok(()) }
    }

    pub(super) fn end_computed_key(&mut self, flags: u8) {
        if self.top().open == Open::Class {
            self.end_early(self.class().record);
        }
        self.member = Member { flags: flags | Member::COMPUTED, ..Member::default() };
        self.state = State::AfterKey;
    }

    /// After a word that says what a member is, unless it is the name of one.
    fn after_member_word(&mut self, memory: &mut Memory, token: Token) -> Turn {
        const NO_LINE: u8 = Member::ASYNC | Member::ACCESSOR;
        let next = self.member.next;
        let has_key = match token {
            Token::Name(_) | Token::Keyword(_) | Token::Private | Token::Text(_) | Token::Number(_) => true,
            Token::Mark(Mark::OpenIndex) => true,
            Token::Mark(Mark::Binary(Step::Multiply)) => next & (Member::GET | Member::SET | Member::ACCESSOR) == 0,
            Token::Mark(Mark::OpenBrace) => next == Member::STATIC && !self.member.is_plain,
            _ => false,
        };
        let is_near = next & NO_LINE != 0 || self.member.is_plain;
        if !has_key || is_near && self.spot.is_new_line {
            self.state = State::AfterKey;
            return Ok(Next::Again);
        } else if next & Member::ACCESSOR != 0 {
            return Err(memory.raise(Fault::Unsupported(Missing::Decorator)));
        }
        self.member = Member { flags: next, ..Member::default() };
        if token != Token::Mark(Mark::OpenBrace) {
            return self.read_key(memory, token);
        }
        self.start_part(memory, SHARED)?;
        let has_scope = self.open_scope(memory, Region::Fields)?;
        self.open(memory, Open::StaticBlock, has_scope as u8, 0)?;
        self.state = State::Statement;
        Ok(Next::Done)
    }

    fn after_key(&mut self, memory: &mut Memory, token: Token) -> Turn {
        const HAS_WORD: u8 = Member::GET | Member::SET | Member::ASYNC | Member::GENERATOR;
        let member @ Member { name, .. } = self.member;
        let is_class = self.top().open == Open::Class;
        let is_mark = is_class && G::HAS_TYPES && matches!(token, Token::Mark(Mark::Question | Mark::Not));
        if is_mark || self.starts_args(memory, token)? || is_class && self.starts_type(memory, token)? {
            return Ok(Next::Done);
        } else if token == Token::Mark(Mark::OpenGroup) {
            return self.start_method(memory);
        } else if member.is(HAS_WORD) {
            return wrong(memory);
        } else if is_class {
            if !member.is(Member::PRIVATE | Member::COMPUTED)
                && (self.is_named(memory, name, "constructor") || self.is_static_prototype(memory))
            {
                return wrong(memory);
            }
            let has_value = token == Token::Mark(Mark::Assign(None));
            self.start_field(memory, has_value)?;
            return if has_value { Ok(Next::Done) } else { self.end_class_line(memory, token) };
        } else if token == Token::Mark(Mark::Colon) {
            let how = if member.is(Member::COMPUTED) {
                expression::COMPUTED
            } else if self.is_named(memory, name, "__proto__") {
                expression::PROTO
            } else {
                expression::NAMED
            };
            self.open(memory, Open::Field, how, name)?;
            self.next_hint = (name, NOWHERE);
            self.state = State::Operand;
            return Ok(Next::Done);
        } else if !member.is_short {
            return wrong(memory);
        }
        // The name stands for its value too.
        (self.word, self.text) = (self.hash, name);
        self.place = Place::Name(self.look_up(memory)?);
        self.is_wrapped = false;
        if token == Token::Mark(Mark::Assign(None)) {
            if self.writer.is_on {
                return wrong(memory);
            }
            self.add_flags(0, NO_VALUE);
            return self.start_cover_default(memory, 0);
        }
        if self.writer.is_on {
            self.settle(memory)?;
        } else {
            self.note_element(memory, 0, false)?;
        }
        self.emit_half(memory, Step::Field, name)?;
        self.state = State::ObjectNext;
        Ok(Next::Again)
    }

    // Methods.

    /// `(` after the name of a member.
    fn start_method(&mut self, memory: &mut Memory) -> Turn {
        let member @ Member { name, mut flags, .. } = self.member;
        let mut kind = Function::METHOD
            | if member.is(Member::ASYNC) { Function::ASYNC } else { 0 }
            | if member.is(Member::GENERATOR) { Function::GENERATOR } else { 0 };
        self.hint = (name, NOWHERE);
        if self.top().open != Open::Class {
            if !self.writer.is_on {
                self.add_flags(0, NO_NAMES | NO_PLACES);
            }
        } else if !member.is(Member::STATIC | Member::PRIVATE | Member::COMPUTED)
            && self.is_named(memory, name, "constructor")
        {
            let class = self.class();
            if flags != 0 || class.closure == NOWHERE {
                return wrong(memory);
            }
            flags = Member::CONSTRUCTOR;
            kind = constructor(class.flags);
            self.hint = (class.name, NOWHERE);
        } else if self.is_static_prototype(memory) {
            return wrong(memory);
        } else if member.is(Member::STATIC) {
            if !member.is(Member::COMPUTED) {
                self.emit(memory, Step::Swap)?;
            }
            if member.is(Member::PRIVATE) {
                self.load_private(memory)?;
            }
        } else if member.is(Member::PRIVATE) {
            // Each new object gets it, from where the class keeps it.
            self.declare_as(memory, Hash::hidden(self.spot.at), Kind::Hidden, Name::CAPTURED)?;
            let method = self.declared_place;
            let over = self.link_part(memory, FIRST)?;
            self.emit(memory, Step::This)?;
            self.load_private(memory)?;
            self.load(memory, method)?;
            self.emit_byte(memory, Step::AddPrivate, what(flags))?;
            self.emit(memory, Step::Drop)?;
            self.end_link(memory, FIRST, over)?;
            self.save_named(memory, method)?;
        }
        self.open(memory, Open::Method, flags, name)?;
        self.has_name = false;
        self.start_function(memory, Region::Expression, kind)?;
        Ok(Next::Done)
    }

    /// The key of the `#name` that was read last.
    fn load_private(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if !self.writer.is_on {
            return Ok(());
        }
        let Some(Found { index, up, .. }) = self.tables.find(self.hash) else {
            return Err(memory.raise(Fault::Changed));
        };
        let named = self.first(index, up);
        self.load(memory, named)
    }

    /// A constructor starts here, which the class was told already.
    pub(super) fn write_constructor(&mut self, memory: &mut Memory) {
        let class = self.class();
        self.writer.set(memory, class.closure, &self.writer.here().to_le_bytes());
        self.set_class(Class { closure: NOWHERE, ..class });
    }

    /// The function of a member is on the stack.
    pub(super) fn end_method(&mut self, memory: &mut Memory, uses_super: bool) -> Result<(), Raised> {
        let Context { small: flags, at: name, .. } = self.close();
        let (is_computed, is_static) = (flags & Member::COMPUTED != 0, flags & Member::STATIC != 0);
        let is_private = flags & Member::PRIVATE != 0;
        let place = if is_private && !is_static { self.saved_named() } else { Named::GLOBAL };
        let is_class = self.top().open == Open::Class;
        self.state = if is_class { State::MemberKey } else { State::ObjectNext };
        if flags & Member::CONSTRUCTOR != 0 {
            return Ok(());
        }
        let has_key = is_computed || is_static && is_private;
        if uses_super && (!is_class || is_private) {
            if has_key {
                self.emit_byte(memory, Step::Reach, 2)?;
                self.emit(memory, Step::Swap)?;
                self.emit(memory, Step::Home)?;
                self.emit(memory, Step::Swap)?;
                self.emit(memory, Step::Drop)?;
            } else {
                self.emit(memory, Step::Home)?;
            }
        }
        let what = what(flags);
        if !is_class {
            return match (what, is_computed) {
                (METHOD, false) => self.emit_half(memory, Step::Field, name),
                (METHOD, true) => self.emit(memory, Step::FieldIndex),
                (GETTER, false) => self.emit_half(memory, Step::Getter, name),
                (GETTER, true) => self.emit(memory, Step::GetterIndex),
                (_, false) => self.emit_half(memory, Step::Setter, name),
                (_, true) => self.emit(memory, Step::SetterIndex),
            };
        }
        if is_private {
            if !is_static {
                self.store(memory, place)?;
                return self.emit(memory, Step::Drop);
            }
            self.emit_byte(memory, Step::AddPrivate, what)?;
        } else if is_computed {
            self.emit_byte(memory, Step::ClassMethodIndex, what)?;
        } else {
            let [a, b] = name.to_le_bytes();
            self.writer.step(memory, self.before, Step::ClassMethod, &[a, b, what])?;
        }
        if is_static { self.emit(memory, Step::Swap) } else { Ok(()) }
    }

    // What runs later.

    /// A part of a chain starts. It gives the jump over it.
    fn link_part(&mut self, memory: &mut Memory, chain: usize) -> Result<u16, Raised> {
        let over = self.jump(memory, Step::Jump, NOWHERE)?;
        let here = self.writer.here();
        let mut class = self.class();
        let [first, last] = class.chains[chain];
        if first == NOWHERE {
            class.chains[chain][0] = here;
            self.set_class(class);
        } else {
            self.writer.set(memory, last, &here.to_le_bytes());
        }
        Ok(over)
    }

    fn end_link(&mut self, memory: &mut Memory, chain: usize, over: u16) -> Result<(), Raised> {
        let next = self.jump(memory, Step::Jump, NOWHERE)?;
        let mut class = self.class();
        class.chains[chain][1] = next;
        self.set_class(class);
        self.writer.land(memory, over);
        Ok(())
    }

    /// The same with a frame of its own, for code that the script wrote.
    fn start_part(&mut self, memory: &mut Memory, chain: usize) -> Result<(), Raised> {
        let over = self.link_part(memory, chain)?;
        self.save(memory, over as u32)?;
        let flags = Frame::IS_INSIDE | Frame::HAS_HOME | Frame::HAS_TARGET;
        self.start_frame(memory, Frame { kind: Function::METHOD, flags, ..Frame::default() })
    }

    fn end_part(&mut self, memory: &mut Memory, chain: usize) -> Result<(), Raised> {
        let mut class = self.class();
        let most = &mut class.most[(chain == SHARED) as usize];
        *most = self.frame.most.max(*most);
        self.set_class(class);
        self.restore_frame();
        let over = self.tables.pop() as u16;
        self.end_link(memory, chain, over)
    }

    fn start_field(&mut self, memory: &mut Memory, has_value: bool) -> Result<(), Raised> {
        let member @ Member { name, flags, .. } = self.member;
        let mut key = Named::GLOBAL;
        if member.is(Member::COMPUTED) {
            self.declare_as(memory, Hash::hidden(self.spot.at), Kind::Hidden, Name::CAPTURED)?;
            key = self.declared_place;
            self.store(memory, key)?;
            self.emit(memory, Step::Drop)?;
            self.start_key(memory)?;
        }
        self.start_part(memory, if member.is(Member::STATIC) { SHARED } else { OWN })?;
        self.emit(memory, Step::This)?;
        if member.is(Member::COMPUTED) {
            self.load(memory, key)?;
        } else if member.is(Member::PRIVATE) {
            self.load_private(memory)?;
        }
        if !has_value {
            self.emit(memory, Step::Undefined)?;
            return self.end_field(memory, Context { open: Open::ClassField, small: flags, at: name });
        }
        let scope = if self.open_scope(memory, Region::Fields)? { Member::HAS_SCOPE } else { 0 };
        self.open(memory, Open::ClassField, flags | scope, name)?;
        self.next_hint = (name, NOWHERE);
        self.state = State::Operand;
        Ok(())
    }

    /// The value of a field is on the stack.
    pub(super) fn end_field(&mut self, memory: &mut Memory, field: Context) -> Result<(), Raised> {
        let flags = field.small;
        if flags & Member::HAS_SCOPE != 0 {
            self.close_scope(memory)?;
        }
        if flags & Member::COMPUTED != 0 {
            self.emit(memory, Step::FieldIndex)?;
        } else if flags & Member::PRIVATE != 0 {
            self.emit_byte(memory, Step::AddPrivate, 0)?;
        } else {
            self.emit_half(memory, Step::Field, field.at)?;
        }
        self.emit(memory, Step::Drop)?;
        self.end_part(memory, if flags & Member::STATIC != 0 { SHARED } else { OWN })
    }

    /// A field ends like a statement.
    pub(super) fn end_class_line(&mut self, memory: &Memory, token: Token) -> Turn {
        self.state = State::MemberKey;
        match token {
            Token::Mark(Mark::Semicolon) => Ok(Next::Done),
            Token::Mark(Mark::CloseBrace) => Ok(Next::Again),
            _ if self.spot.is_new_line => Ok(Next::Again),
            _ => wrong(memory),
        }
    }

    pub(super) fn end_static_block(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.close().small != 0 {
            self.close_scope(memory)?;
        }
        self.state = State::MemberKey;
        self.end_part(memory, SHARED)
    }

    /// A parameter of the constructor is a field too, which is there before the ones that the class says.
    pub(super) fn add_property(&mut self, memory: &mut Memory, name: u16) -> Result<(), Raised> {
        let over = self.link_part(memory, PARAMETERS)?;
        self.emit(memory, Step::This)?;
        self.emit(memory, Step::Undefined)?;
        self.emit_half(memory, Step::Field, name)?;
        self.emit(memory, Step::Drop)?;
        self.end_link(memory, PARAMETERS, over)
    }

    /// `this` is there, and the fields get the values of the parameters.
    pub(super) fn start_properties(&mut self, memory: &Memory, is_call: bool) -> Result<(), Raised> {
        let [at, _] = self.class().chains[PARAMETERS];
        if !G::HAS_TYPES || !self.writer.is_on || at == NOWHERE {
            return Ok(());
        } else if is_call && self.frame.kind & Function::DERIVED == 0 {
            // In an arrow nobody knows where the parameters are.
            return wrong(memory);
        }
        self.state = State::Property { at, is_call };
        Ok(())
    }

    /// Does that for one of them.
    pub(super) fn set_property(&mut self, memory: &mut Memory, at: u16, is_call: bool) -> Result<(), Raised> {
        let name = memory.code_half((at + PROPERTY_NAME) as usize);
        let next = memory.code_half((at + PROPERTY_NEXT) as usize);
        let hash = |text: &[u8]| text.iter().fold(Hash::EMPTY, |hash, byte| hash.with(*byte));
        let hash = if let Some(word) = known_name(name) {
            hash(word.text().as_bytes())
        } else if name >= BYTE_NAMES {
            hash(&[name as u8])
        } else {
            hash(memory.code(name as usize + TEXT_HEAD, memory.code_half(name as usize + 3) as usize))
        };
        let Some(Found { index, up, .. }) = self.tables.find(hash) else { return Err(memory.raise(Fault::Changed)) };
        self.emit(memory, Step::This)?;
        self.load(memory, self.first(index, up))?;
        self.emit_half(memory, Step::Set, name)?;
        self.emit(memory, Step::Drop)?;
        self.state = match (next, is_call) {
            (NOWHERE, true) => State::Operator,
            (NOWHERE, false) => State::Statement,
            _ => State::Property { at: next, is_call },
        };
        Ok(())
    }

    // The end.

    fn end_class(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.close();
        let class = self.class();
        self.tables.depth -= CLASS;
        self.class = class.outer;
        if class.closure != NOWHERE {
            self.make_constructor(memory, class)?;
        }
        let [first, parameters, own, shared] = class.chains;
        self.emit(memory, Step::Drop)?;
        if [first, parameters, own] != [EMPTY; 3] {
            self.write_parts(memory, [first, parameters, own], class.most[0])?;
            self.emit(memory, Step::ClassFields)?;
        }
        if class.record != NOWHERE {
            let named = if self.writer.is_on { self.first(class.record as usize, 0) } else { Named::GLOBAL };
            self.store(memory, named)?;
            self.end_declaration(class.record);
        }
        if shared != EMPTY {
            self.emit(memory, Step::Copy)?;
            self.write_parts(memory, [shared, EMPTY, EMPTY], class.most[1])?;
            self.emit(memory, Step::Home)?;
            self.emit_byte(memory, Step::Call, 0)?;
            self.emit(memory, Step::Drop)?;
        }
        if class.flags & HAS_SCOPE != 0 {
            self.close_scope(memory)?;
        }
        if class.flags & IS_STATEMENT != 0 {
            let record = self.tables.pop() as u16;
            let named = self.saved_named();
            self.store(memory, named)?;
            self.discard(memory)?;
            self.export_field(memory, named)?;
            self.end_declaration(record);
            self.state = State::EndStatement;
        } else {
            self.place = Place::Value;
            self.is_wrapped = false;
            self.state = State::Operator;
        }
        Ok(())
    }

    /// The constructor of a class that has none.
    fn make_constructor(&mut self, memory: &mut Memory, class: Class) -> Result<(), Raised> {
        let over = self.jump(memory, Step::Jump, NOWHERE)?;
        self.writer.set(memory, class.closure, &self.writer.here().to_le_bytes());
        let [a, b] = class.name.to_le_bytes();
        self.writer.step(memory, self.before, Step::Body, &[0, 0, constructor(class.flags), 0, a, b])?;
        if class.flags & IS_DERIVED != 0 {
            self.emit_byte(memory, Step::Rest, 0)?;
            self.emit(memory, Step::SuperCallAll)?;
            self.emit(memory, Step::Drop)?;
        }
        self.emit(memory, Step::Undefined)?;
        self.emit(memory, Step::Return)?;
        self.writer.land(memory, over);
        Ok(())
    }

    /// A function that runs these chains.
    fn write_parts(&mut self, memory: &mut Memory, chains: [Chain; 3], most: u8) -> Result<(), Raised> {
        let end = self.jump(memory, Step::Function, NOWHERE)?;
        let [a, b] = NOWHERE.to_le_bytes();
        self.writer.step(memory, self.before, Step::Body, &[0, most, Function::METHOD, 0, a, b])?;
        let mut next = self.jump(memory, Step::Jump, NOWHERE)?;
        for [first, last] in chains.into_iter().filter(|chain| *chain != EMPTY) {
            self.writer.set(memory, next, &first.to_le_bytes());
            next = last;
        }
        self.writer.land(memory, next);
        self.emit(memory, Step::Undefined)?;
        self.emit(memory, Step::Return)?;
        self.writer.land(memory, end);
        Ok(())
    }
}

/// What the constructor of a class is.
fn constructor(class: u8) -> u8 {
    Function::CONSTRUCTOR | if class & IS_DERIVED != 0 { Function::DERIVED } else { 0 }
}

/// What a method is, in its step.
fn what(flags: u8) -> u8 {
    match flags & (Member::GET | Member::SET) {
        0 => METHOD,
        Member::GET => GETTER,
        _ => SETTER,
    }
}
