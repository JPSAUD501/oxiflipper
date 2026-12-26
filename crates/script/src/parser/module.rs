// SPDX-License-Identifier: GPL-3.0-only

//! `import` and `export`. Each name that goes from one file to another becomes a [`Step::Link`], and whoever joins the files
//! goes through those.

use super::*;
use crate::code::{Function, Link};

/// The bytes of a [`Step::Link`]: the step, what it does, the next one, the file, two names and a place.
const LINK: u16 = 12;
const NEXT: u16 = 2;
const FILE: u16 = 4;
const SLOT: u16 = 10;

/// What becomes of the names that a statement at the top declares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Exports {
    No,
    /// Others see them.
    Names,
    /// They are fields of the `namespace` that is read.
    Fields,
    /// Others see it under this name, which is `default`.
    Default(u16),
}

impl Exports {
    pub fn to_word(self) -> u32 {
        match self {
            Self::No => 0,
            Self::Names => 1,
            Self::Fields => 2,
            Self::Default(name) => 3 | (name as u32) << 16,
        }
    }

    pub fn from_word(word: u32) -> Self {
        match word as u16 {
            0 => Self::No,
            1 => Self::Names,
            2 => Self::Fields,
            _ => Self::Default((word >> 16) as u16),
        }
    }
}

impl Parser<'_> {
    /// Where the links of the file start, if it has any.
    pub(super) fn start_module(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.is_module {
            let waits = self.frame.kind & Function::ASYNC;
            self.writer.step(memory, self.before, Step::Module, &[u8::MAX, u8::MAX, waits])?;
            self.links = self.writer.here() - 3;
        }
        Ok(())
    }

    fn link(&mut self, memory: &mut Memory, link: Link, name: u16, alias: u16, slot: u16) -> Result<(), Raised> {
        if !self.writer.is_on {
            return Ok(());
        }
        let ([a, b], [c, d], [e, f]) = (name.to_le_bytes(), alias.to_le_bytes(), slot.to_le_bytes());
        let none = u8::MAX;
        self.writer.step(memory, self.before, Step::Link, &[link as u8, none, none, none, none, a, b, c, d, e, f])?;
        let at = self.writer.here() - LINK;
        let before = core::mem::replace(&mut self.links, at + NEXT);
        self.writer.set(memory, before, &at.to_le_bytes());
        if self.first_link == NOWHERE {
            (self.first_link, self.link_before) = (at, before);
        }
        Ok(())
    }

    /// Without any name, the other file still runs.
    fn need_link(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.first_link != NOWHERE {
            return Ok(());
        }
        self.link(memory, Link::Run, NOWHERE, NOWHERE, NOWHERE)
    }

    /// The links of this statement go to another file. Without one, every name has to be here. In a `.ts` file one that is
    /// not is a type, and its link is left out.
    fn end_links(&mut self, memory: &mut Memory, file: Option<u16>) -> Result<(), Raised> {
        let (mut at, mut before) = (self.first_link, self.link_before);
        while self.writer.is_on && at != NOWHERE {
            memory.add_work(1);
            if let Some(file) = file {
                self.writer.set(memory, at + FILE, &file.to_le_bytes());
                if memory.code_byte(at as usize + 1) == Link::Export as u8 {
                    self.writer.set(memory, at + 1, &[Link::ExportFrom as u8]);
                }
            } else if memory.code_half((at + SLOT) as usize) == NOWHERE {
                if !self.is_typed {
                    return wrong(memory);
                }
                at = memory.code_half((at + NEXT) as usize);
                self.writer.set(memory, before, &at.to_le_bytes());
                if at == NOWHERE {
                    self.links = before;
                }
                continue;
            }
            before = at + NEXT;
            at = memory.code_half(before as usize);
        }
        Ok(())
    }

    /// The name of the token is declared at the top of a file.
    pub(super) fn export_declared(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let Named { text, slot, .. } = self.declared_place;
        match self.exports {
            Exports::No | Exports::Fields => Ok(()),
            Exports::Names => self.link(memory, Link::Export, text, text, slot),
            Exports::Default(alias) => self.link(memory, Link::Export, text, alias, slot),
        }
    }

    /// `export default` declares something without a name.
    pub(super) fn declare_default(&mut self, memory: &mut Memory, kind: Kind) -> Result<(), Raised> {
        let Exports::Default(text) = self.exports else { return wrong(memory) };
        self.declare_as(memory, Hash::DEFAULT, kind, 0)?;
        if self.writer.is_on {
            self.declared_place.text = text;
            self.write_top(memory);
        }
        self.export_declared(memory)
    }

    /// The value of `export default` is on the stack.
    pub(super) fn end_default(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.declare_default(memory, Kind::Hidden)?;
        self.store(memory, self.declared_place)?;
        self.emit(memory, Step::Drop)
    }

    /// The name that was read last means something of another file here.
    fn import(&mut self, memory: &mut Memory, link: Link, name: u16) -> Result<(), Raised> {
        if self.is_typed && self.writer.is_on && self.tables.find(self.word).is_none() {
            // Nobody uses it but types.
            return Ok(());
        }
        self.declare(memory, Kind::Import)?;
        self.end_declaration(self.declared);
        self.link(memory, link, name, NOWHERE, self.declared_place.slot)
    }

    /// The name in the brackets of an `export` that was read last.
    fn export(&mut self, memory: &mut Memory, alias: u16) -> Result<(), Raised> {
        self.use_name(memory)?;
        let slot = match self.tables.find(self.hash) {
            Some(found) if self.writer.is_on => self.tables.name(found.index).slot,
            _ => NOWHERE,
        };
        self.link(memory, Link::Export, self.member.name, alias, slot)
    }

    /// The name of something in another file, which can be a text.
    fn outside_name(&mut self, memory: &mut Memory, token: Token) -> Result<u16, Raised> {
        if let Token::Text(name) = token { Ok(name) } else { self.any_name(memory, token) }
    }

    pub(super) fn read_module(&mut self, memory: &mut Memory, token: Token) -> Turn {
        match self.state {
            State::Import => {
                let around = self.top().open;
                let is_plain = self.exports == Exports::No;
                if is_plain && matches!(token, Token::Mark(Mark::Dot | Mark::OpenGroup)) {
                    self.open(memory, Open::Statement, 0, 0)?;
                    self.state = State::AfterImport;
                    return Ok(Next::Again);
                } else if !matches!(around, Open::File | Open::Space) {
                    return wrong(memory);
                } else if token == Token::Name(Soft::Type) && self.can_try() {
                    self.start_type_import();
                    return Ok(Next::Done);
                } else if let Token::Name(_) = token {
                    self.start_linked(memory, token)?;
                    self.state = State::ImportNext;
                    return Ok(Next::Done);
                } else if around != Open::File || !is_plain {
                    return wrong(memory);
                }
                self.is_module = true;
                self.first_link = NOWHERE;
                if let Token::Text(_) = token {
                    self.link(memory, Link::Run, NOWHERE, NOWHERE, NOWHERE)?;
                    self.state = State::ModuleFile;
                } else {
                    self.state = State::ImportRest;
                }
                return Ok(Next::Again);
            }
            State::ImportNext => {
                if self.is_typed && token == Token::Mark(Mark::Assign(None)) {
                    return self.start_alias(memory);
                } else if self.top().open != Open::File || self.exports != Exports::No {
                    return wrong(memory);
                }
                self.is_module = true;
                self.first_link = NOWHERE;
                (self.word, self.text) = (self.hash, self.member.name);
                // The other file sees it as `default`.
                self.import(memory, Link::ImportDefault, NOWHERE)?;
                if token != Token::Mark(Mark::Comma) {
                    self.state = State::ModuleFrom;
                    return Ok(Next::Again);
                }
                self.state = State::ImportRest;
            }
            State::ImportRest => match token {
                Token::Mark(Mark::Binary(Step::Multiply)) => self.state = State::ImportAll,
                Token::Mark(Mark::OpenBrace) => self.state = State::ImportName,
                _ => return wrong(memory),
            },
            State::ImportAll => {
                if token != Token::Name(Soft::As) {
                    return wrong(memory);
                }
                self.state = State::ImportAllName;
            }
            State::ImportAllName => {
                self.expect_name(memory, token)?;
                self.import(memory, Link::ImportAll, NOWHERE)?;
                self.state = State::ModuleFrom;
            }
            State::ImportName => {
                if token == Token::Mark(Mark::CloseBrace) {
                    self.state = State::ModuleFrom;
                    return Ok(Next::Done);
                } else if self.starts_linked(token) {
                    return Ok(Next::Done);
                }
                self.start_linked(memory, token)?;
                self.state = State::ImportAs;
            }
            State::ImportAs => {
                let Member { name, is_short, .. } = self.member;
                if token == Token::Name(Soft::As) {
                    self.state = State::ImportLocal;
                    return Ok(Next::Done);
                } else if !is_short {
                    return wrong(memory);
                }
                (self.word, self.text) = (self.hash, name);
                self.import(memory, Link::Import, name)?;
                self.state = State::ImportComma;
                return Ok(Next::Again);
            }
            State::ImportLocal => {
                self.expect_name(memory, token)?;
                self.import(memory, Link::Import, self.member.name)?;
                self.state = State::ImportComma;
            }
            State::ImportComma => match token {
                Token::Mark(Mark::Comma) => self.state = State::ImportName,
                Token::Mark(Mark::CloseBrace) => self.state = State::ModuleFrom,
                _ => return wrong(memory),
            },
            State::Export => return self.start_export(memory, token),
            State::ExportDefault => match token {
                Token::Keyword(Keyword::Interface) if self.is_typed => self.start_interface(memory)?,
                Token::Keyword(Keyword::Function) if self.can_try() => {
                    self.start_signature(memory, State::ExportDefault)?;
                }
                Token::Name(Soft::Abstract) if self.can_try() => self.start_abstract(),
                Token::Keyword(Keyword::Function) => {
                    self.state = State::FunctionWord { is_statement: true, kind: 0 };
                }
                Token::Keyword(Keyword::Class) => self.state = State::ClassName { is_statement: true },
                _ => {
                    self.open(memory, Open::ExportDefault, 0, 0)?;
                    self.next_hint = self.hint;
                    self.state = State::Operand;
                    return Ok(Next::Again);
                }
            },
            State::ExportName => {
                if token == Token::Mark(Mark::CloseBrace) {
                    self.state = State::AfterExports;
                    return Ok(Next::Done);
                } else if self.starts_linked(token) {
                    return Ok(Next::Done);
                }
                self.start_linked(memory, token)?;
                self.state = State::ExportAs;
            }
            State::ExportAs => {
                if token == Token::Name(Soft::As) {
                    self.state = State::ExportAlias;
                    return Ok(Next::Done);
                }
                self.export(memory, self.member.name)?;
                self.state = State::ExportComma;
                return Ok(Next::Again);
            }
            State::ExportAlias => {
                let alias = self.outside_name(memory, token)?;
                self.export(memory, alias)?;
                self.state = State::ExportComma;
            }
            State::ExportComma => match token {
                Token::Mark(Mark::Comma) => self.state = State::ExportName,
                Token::Mark(Mark::CloseBrace) => self.state = State::AfterExports,
                _ => return wrong(memory),
            },
            State::AfterExports => {
                if token != Token::Name(Soft::From) {
                    self.end_links(memory, None)?;
                    return self.end_simple(memory, token);
                }
                self.need_link(memory)?;
                self.state = State::ModuleFile;
            }
            State::ExportAll => {
                if token == Token::Name(Soft::As) {
                    self.state = State::ExportAllName;
                } else {
                    self.link(memory, Link::ExportAll, NOWHERE, NOWHERE, NOWHERE)?;
                    self.state = State::ModuleFrom;
                    return Ok(Next::Again);
                }
            }
            State::ExportAllName => {
                let alias = self.outside_name(memory, token)?;
                self.link(memory, Link::ExportAllAs, NOWHERE, alias, NOWHERE)?;
                self.state = State::ModuleFrom;
            }
            State::ModuleFrom => {
                if token != Token::Name(Soft::From) {
                    return wrong(memory);
                }
                if !self.is_typed {
                    self.need_link(memory)?;
                }
                self.state = State::ModuleFile;
            }
            State::ModuleFile => {
                let Token::Text(file) = token else { return wrong(memory) };
                self.end_links(memory, Some(file))?;
                self.state = State::AfterFile;
            }
            State::AfterFile => {
                if token != Token::Keyword(Keyword::With) {
                    return self.end_simple(memory, token);
                }
                self.state = State::OpenAttributes;
            }
            // What they say, the name of the file says too.
            State::OpenAttributes => {
                expect(memory, token, Mark::OpenBrace)?;
                self.state = State::Attribute;
            }
            State::Attribute => {
                self.state = State::AttributeColon;
                if token == Token::Mark(Mark::CloseBrace) {
                    self.state = State::Semicolon;
                } else {
                    self.outside_name(memory, token)?;
                }
            }
            State::AttributeColon => {
                expect(memory, token, Mark::Colon)?;
                self.state = State::AttributeValue;
            }
            State::AttributeValue => {
                if !matches!(token, Token::Text(_)) {
                    return wrong(memory);
                }
                self.state = State::AttributeComma;
            }
            _ => match token {
                Token::Mark(Mark::Comma) => self.state = State::Attribute,
                Token::Mark(Mark::CloseBrace) => self.state = State::Semicolon,
                _ => return wrong(memory),
            },
        }
        Ok(Next::Done)
    }

    /// The first name of a pair such as `a as b`.
    fn start_linked(&mut self, memory: &mut Memory, token: Token) -> Result<(), Raised> {
        let name = self.outside_name(memory, token)?;
        self.member = Member { name, is_short: matches!(token, Token::Name(_)), ..Member::default() };
        self.hash = self.word;
        Ok(())
    }

    fn start_export(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let is_file = self.top().open == Open::File;
        let declares = match token {
            Token::Keyword(Keyword::Let | Keyword::Const | Keyword::Var | Keyword::Function | Keyword::Class)
            | Token::Name(Soft::Async)
            | Token::Mark(Mark::At) => true,
            Token::Keyword(Keyword::Enum | Keyword::Import | Keyword::Interface)
            | Token::Name(Soft::Abstract | Soft::Declare | Soft::Module | Soft::Namespace | Soft::Type) => {
                self.is_typed
            }
            _ => false,
        };
        if !is_file {
            self.exports = Exports::Fields;
            self.state = State::Statement;
            return if declares { Ok(Next::Again) } else { wrong(memory) };
        } else if self.is_typed && token == Token::Mark(Mark::Assign(None)) {
            return self.start_whole(memory);
        }
        self.is_module = true;
        self.first_link = NOWHERE;
        match token {
            _ if declares => {
                self.exports = Exports::Names;
                self.state = State::Statement;
                return Ok(Next::Again);
            }
            Token::Mark(Mark::OpenBrace) => self.state = State::ExportName,
            Token::Mark(Mark::Binary(Step::Multiply)) => self.state = State::ExportAll,
            Token::Keyword(Keyword::Default) => {
                let text = self.token_text(memory)?;
                self.exports = Exports::Default(text);
                self.hint = (text, NOWHERE);
                self.state = State::ExportDefault;
            }
            _ => return wrong(memory),
        }
        Ok(Next::Done)
    }
}
