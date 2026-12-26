// SPDX-License-Identifier: GPL-3.0-only

//! What TypeScript has and JavaScript does not, in a `.ts` file.
//!
//! A type is read by a machine of its own, which only finds its end and writes nothing. No expression stands in a type, so
//! there is one at a time. When it ends, the state in [`Parser::after`] goes on with the token behind it.
//!
//! Some places can be read in two ways. There the reader makes an [`Attempt`]: it reads on as if it were a type, and goes
//! back to where it was if that does not work out. No attempt is made inside of another one.

use super::expression::{COMPARED, NO_GROUP, NO_NAMES, NO_VALUE};
use super::*;

/// What the machine for types waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Typing {
    Operand,
    /// The same, or the end of the list.
    Element,
    /// After a name, and what it can be beside one.
    Name(Soft),
    /// After any other type.
    Operator,
    /// After a dot.
    Member,
    /// After `import`.
    Import,
    /// After a bracket.
    GroupEnd,
    /// Between braces, where nothing but their end counts.
    Block,
    /// A piece of a template text follows.
    Template,

    /// After a word that can be the start of a statement.
    Word(Soft),
    /// After `declare`. Whether the next word is a name.
    Declared(bool),
    /// What a type is called.
    Called,
    /// The names of an `import type` or an `export type`.
    Listed,
    /// After `type` in the names of an `import` or an `export`, and so many words.
    Linked(u8),
    /// A member of a class, after a word of it.
    ClassMember(Option<Soft>),

    // What follows a type.
    /// After `as ...`.
    Cast,
    /// After the types of a call, or after `a < b` and `c > d`.
    Args,
    /// After what an arrow gives, or after the second value of a choice.
    Return,
    /// After the head of a function that may have no body.
    Signature,
    MemberEnd,
    /// After a statement that gives no code.
    Erased,

    /// After `(a?`
    Optional,
    /// In what an arrow would give. Whether the last token ends a value.
    Ahead(bool),
    AheadTemplate,
}

// Of the ground that a type stands on.
/// A name is declared, and what belongs to it follows.
const HEAD: u8 = 1;
/// So does a block.
const BODY: u8 = 2;
/// Another one can come after a comma.
const SEVERAL: u8 = 4;
/// Only what is between `<` and `>`.
const ONLY_ARGS: u8 = 8;
/// The names of an `import type`.
const IS_LISTED: u8 = 16;
/// Of a member of a class: it gives no code, or it does not when it has no block.
const IS_ERASED: u8 = 32;
const IS_CALLED: u8 = 64;
const IS_MEMBER: u8 = 128;

// Of a bracket in a type.
/// It can only be the parameters of a function.
const PARAMETERS: u8 = 1;
/// It can only be a type.
const TYPE: u8 = 2;
/// Of `import(...)`.
const FILE: u8 = 4;

// Of `<`.
/// The parameters of a function type follow.
const GENERIC: u8 = 1;

/// How many `<` can be open. So an attempt that fails does not go far.
const MOST_ARGS: u8 = 16;
/// How many things that wait for a value are looked through.
const MOST_AROUND: usize = 32;

/// The place to go back to.
#[derive(Clone, Copy)]
pub(super) struct Attempt {
    spot: Start,
    state: State,
    depth: usize,
    is_async: bool,
}

impl<G: Grammar> Parser<'_, G> {
    // Attempts.

    /// Whether the token can still be the start of a type.
    pub(super) fn can_try(&self) -> bool {
        G::HAS_TYPES && self.answer.0 != self.spot.at
    }

    /// What follows is read as a type, and from the token on again if that does not work out.
    pub(super) fn attempt(&mut self, state: State) {
        self.attempt = Some(Attempt { spot: self.spot, state, depth: self.tables.depth, is_async: self.is_async });
    }

    /// Goes back to where the attempt started, if there is one.
    pub fn end_attempt(&mut self, is_right: bool) -> bool {
        if !G::HAS_TYPES {
            return false;
        }
        let Some(Attempt { spot, state, depth, is_async }) = self.attempt.take() else { return false };
        (self.state, self.tables.depth, self.is_async) = (state, depth, is_async);
        (self.answer, self.back) = ((spot.at, is_right), Some(spot));
        true
    }

    // Types.

    fn start_ground(&mut self, memory: &Memory, small: u8, typing: Typing, after: State) -> Turn {
        self.open(memory, Open::Ground, small, 0)?;
        self.after = after;
        self.args = 0;
        self.state = State::Type(typing);
        Ok(Next::Done)
    }

    /// A type follows the token.
    pub(super) fn start_type(&mut self, memory: &Memory, after: State) -> Turn {
        self.start_ground(memory, 0, Typing::Operand, after)
    }

    /// Types follow, with commas between them.
    pub(super) fn start_types(&mut self, memory: &Memory, after: State) -> Turn {
        self.start_ground(memory, SEVERAL, Typing::Operand, after)
    }

    /// The token is a `<`.
    pub(super) fn start_args(&mut self, memory: &Memory, after: State) -> Turn {
        self.start_ground(memory, ONLY_ARGS, Typing::Operand, after)?;
        self.open_args(memory, 0)?;
        Ok(Next::Done)
    }

    /// Whether `: T` can follow, and starts it then.
    pub(super) fn starts_type(&mut self, memory: &Memory, token: Token) -> Result<bool, Raised> {
        let is_type = G::HAS_TYPES && token == Token::Mark(Mark::Colon);
        if is_type {
            self.start_type(memory, self.state)?;
        }
        Ok(is_type)
    }

    /// The same for `<T>`.
    pub(super) fn starts_args(&mut self, memory: &Memory, token: Token) -> Result<bool, Raised> {
        let is_type = G::HAS_TYPES && token == Token::Mark(Mark::Binary(Step::Less));
        if is_type {
            self.start_args(memory, self.state)?;
        }
        Ok(is_type)
    }

    fn open_args(&mut self, memory: &Memory, small: u8) -> Result<(), Raised> {
        self.args += 1;
        if self.args > MOST_ARGS {
            return wrong(memory);
        }
        self.state = State::Type(Typing::Operand);
        self.open(memory, Open::TypeArgs, small, 0)
    }

    /// The type ends before the token.
    fn end_type(&mut self, memory: &Memory, token: Token) -> Turn {
        let ground = self.close();
        if ground.open != Open::Ground {
            return wrong(memory);
        }
        (self.state, self.typed) = (self.after, ground.small);
        // In a type these are cut in another way.
        let is_other = match token {
            Token::Text(_) | Token::Template { .. } => true,
            Token::Mark(Mark::Binary(step)) => matches!(step, Step::Less | Step::Greater | Step::Divide),
            Token::Mark(Mark::Assign(step)) => step.is_some(),
            _ => false,
        };
        if is_other {
            self.back = Some(self.spot);
        }
        Ok(Next::Again)
    }

    /// Whether what the machine is in wants a value of the script after all.
    pub(super) fn want_of(typing: Typing) -> Want {
        match typing {
            Typing::Template => Want::TypeTemplate,
            Typing::AheadTemplate => Want::Template { is_raw: false },
            Typing::Cast | Typing::Args | Typing::Ahead(true) => Want::Operator,
            Typing::Return
            | Typing::Signature
            | Typing::MemberEnd
            | Typing::Erased
            | Typing::Optional
            | Typing::Ahead(false) => Want::Value,
            _ => Want::Type,
        }
    }

    pub(super) fn read_type(&mut self, memory: &mut Memory, token: Token, typing: Typing) -> Turn {
        let is_new_line = self.spot.is_new_line;
        match typing {
            Typing::Operand | Typing::Element => return self.start_type_operand(memory, token, typing),
            Typing::Name(soft) => return self.after_type_name(memory, token, soft),
            Typing::Operator => return self.after_type(memory, token),
            Typing::Member => {
                if !matches!(token, Token::Name(_) | Token::Keyword(_) | Token::Private) {
                    return wrong(memory);
                }
                self.state = State::Type(Typing::Name(Soft::No));
            }
            Typing::Import => {
                expect(memory, token, Mark::OpenGroup)?;
                self.open(memory, Open::TypeGroup, FILE | PARAMETERS, 0)?;
                self.state = State::Type(Typing::Operand);
            }
            Typing::GroupEnd => return self.end_type_group(memory, token),
            Typing::Block => self.skip(memory, token)?,
            Typing::Template => return self.end_type_template(memory, token),
            Typing::Word(soft) => return self.after_word(memory, token, soft),
            Typing::Declared(is_sure) => {
                let next = match token {
                    Token::Keyword(
                        Keyword::Class | Keyword::Const | Keyword::Function | Keyword::Let | Keyword::Var,
                    )
                    | Token::Keyword(Keyword::Enum | Keyword::Interface) => true,
                    Token::Name(Soft::Abstract) if !is_sure => false,
                    Token::Name(Soft::Module | Soft::Namespace | Soft::Type) if !is_sure => true,
                    _ => {
                        self.state = State::Type(Typing::Operand);
                        return Ok(Next::Again);
                    }
                };
                self.state = State::Type(Typing::Declared(next));
            }
            Typing::Called => {
                self.expect_name(memory, token)?;
                self.state = State::Type(Typing::Name(Soft::No));
            }
            Typing::Listed => return self.read_listed(memory, token),
            Typing::Linked(count) => return self.read_linked(memory, token, count),
            Typing::ClassMember(last) => return self.read_erased_member(memory, token, last),
            Typing::Cast => {
                let goes_on = matches!(
                    token,
                    Token::Mark(Mark::OpenGroup | Mark::OpenIndex | Mark::Dot | Mark::Optional | Mark::Count { .. })
                        | Token::Template { .. }
                );
                self.state = State::Operator;
                // It is no longer what a call or a field starts with.
                return if goes_on { self.end_operand(memory, token) } else { Ok(Next::Again) };
            }
            Typing::Args => {
                // `a < b >= c`
                let is_cut = self.spot.at == self.args_end + 1
                    && matches!(
                        token,
                        Token::Mark(Mark::Assign(None) | Mark::Binary(Step::Equal | Step::LooseEqual) | Mark::Arrow)
                    );
                let is_call = matches!(token, Token::Mark(Mark::OpenGroup) | Token::Template { .. });
                if is_cut || !is_call && (is_sign(token) || !is_new_line && starts_value(token)) {
                    return wrong(memory);
                }
                self.is_async = self.attempt.take().is_some_and(|attempt| attempt.is_async);
                self.is_wrapped |= !self.is_async;
                self.state = State::Operator;
                return Ok(Next::Again);
            }
            Typing::Return => {
                if token != Token::Mark(Mark::Arrow) || is_new_line {
                    return wrong(memory);
                }
                self.open(memory, Open::Ground, 0, 0)?;
                self.state = State::Type(Typing::Ahead(false));
            }
            Typing::Signature => {
                if token == Token::Mark(Mark::OpenBrace) {
                    return wrong(memory);
                }
                self.attempt = None;
                return self.end_simple(memory, token);
            }
            Typing::MemberEnd => {
                let is_body = matches!(token, Token::Mark(Mark::OpenBrace | Mark::Assign(None)));
                if is_body || self.typed & (IS_ERASED | IS_CALLED) == 0 {
                    return wrong(memory);
                }
                self.attempt = None;
                return self.end_class_line(memory, token);
            }
            Typing::Erased => {
                self.attempt = None;
                return self.end_simple(memory, token);
            }
            Typing::Optional => return self.after_optional_param(memory, token),
            Typing::Ahead(ends_value) => self.look_ahead(memory, token, ends_value)?,
            Typing::AheadTemplate => {
                let Token::Template { is_last, .. } = token else { return wrong(memory) };
                if is_last {
                    self.close();
                }
                self.state = State::Type(Typing::Ahead(is_last));
            }
        }
        Ok(Next::Done)
    }

    /// The first thing in a bracket is more than a name, so the bracket is no list of parameters.
    fn note_type(&mut self) {
        let top = self.top();
        if top.open == Open::TypeGroup && top.small & PARAMETERS == 0 {
            self.add_flags(0, TYPE);
        }
    }

    fn start_type_operand(&mut self, memory: &mut Memory, token: Token, typing: Typing) -> Turn {
        let top = self.top();
        if !matches!(
            token,
            Token::Name(_)
                | Token::Keyword(Keyword::This)
                | Token::Mark(Mark::OpenBrace | Mark::OpenIndex | Mark::Spread | Mark::CloseGroup)
        ) {
            self.note_type();
        }
        let next = match token {
            Token::Name(soft) => Typing::Name(soft),
            Token::Keyword(Keyword::This) => Typing::Name(Soft::No),
            Token::Keyword(Keyword::Void | Keyword::Constant(_)) | Token::Text(_) | Token::Number(_) => {
                Typing::Operator
            }
            Token::Template { is_last: true, .. } => Typing::Operator,
            Token::Template { .. } => {
                self.open(memory, Open::TypeTemplate, 0, 0)?;
                Typing::Operand
            }
            Token::Keyword(Keyword::Const | Keyword::In) if top.open == Open::TypeArgs => Typing::Operand,
            Token::Keyword(Keyword::Const) => Typing::Operator,
            Token::Keyword(Keyword::New | Keyword::Typeof)
            | Token::Mark(Mark::Binary(Step::BitOr | Step::BitAnd | Step::Subtract)) => Typing::Operand,
            Token::Keyword(Keyword::Import) => Typing::Import,
            Token::Mark(Mark::OpenBrace) => {
                self.open(memory, Open::TypeBlock, 0, 0)?;
                Typing::Block
            }
            Token::Mark(Mark::OpenIndex) => {
                self.open(memory, Open::TypeList, 0, 0)?;
                Typing::Element
            }
            Token::Mark(Mark::OpenGroup) => {
                self.open(memory, Open::TypeGroup, 0, 0)?;
                Typing::Element
            }
            Token::Mark(Mark::Binary(Step::Less)) => {
                self.open_args(memory, GENERIC)?;
                return Ok(Next::Done);
            }
            Token::Mark(Mark::Spread) => {
                if top.open == Open::TypeGroup {
                    self.add_flags(0, PARAMETERS);
                }
                Typing::Operand
            }
            Token::Mark(Mark::CloseGroup | Mark::CloseIndex | Mark::Binary(Step::Greater))
                if typing == Typing::Element =>
            {
                if top.open == Open::TypeGroup {
                    self.add_flags(0, PARAMETERS);
                }
                self.state = State::Type(Typing::Operator);
                return Ok(Next::Again);
            }
            _ => return wrong(memory),
        };
        self.state = State::Type(next);
        Ok(Next::Done)
    }

    fn after_type_name(&mut self, memory: &mut Memory, token: Token, soft: Soft) -> Turn {
        let is_same_line = !self.spot.is_new_line;
        let is_word = matches!(token, Token::Name(_) | Token::Keyword(Keyword::This));
        let is_prefix = match soft {
            Soft::Prefix | Soft::Readonly | Soft::Infer => starts_type(token),
            Soft::Asserts => is_word && is_same_line && token != Token::Name(Soft::Is),
            Soft::Abstract => token == Token::Keyword(Keyword::New),
            // `out T`
            _ => is_word && is_same_line && self.top().open == Open::TypeArgs,
        };
        if is_prefix {
            self.note_type();
            self.state = State::Type(Typing::Operand);
            return Ok(Next::Again);
        }
        match token {
            Token::Mark(Mark::Dot) => {
                self.note_type();
                self.state = State::Type(Typing::Member);
            }
            Token::Mark(Mark::Binary(Step::Less)) if is_same_line && soft != Soft::Plain => {
                self.note_type();
                self.open_args(memory, 0)?;
            }
            Token::Name(Soft::Is) if is_same_line => self.state = State::Type(Typing::Operand),
            _ => {
                self.state = State::Type(Typing::Operator);
                return Ok(Next::Again);
            }
        }
        Ok(Next::Done)
    }

    fn after_type(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let is_same_line = !self.spot.is_new_line;
        let top = self.top();
        let is_head = top.open == Open::Ground && top.small & HEAD != 0;
        let mut next = Typing::Operand;
        match (token, top.open) {
            (Token::Keyword(Keyword::Extends | Keyword::Implements), _) if is_head => {}
            (Token::Mark(Mark::Colon | Mark::Assign(None)), _) if is_head => {
                self.set_top(Context { small: top.small & !HEAD | SEVERAL, ..top });
            }
            (Token::Mark(Mark::OpenGroup), _) if is_head && is_same_line => {
                self.open(memory, Open::TypeGroup, PARAMETERS, 0)?;
                next = Typing::Element;
            }
            (Token::Mark(Mark::OpenBrace), _) if is_head && top.small & BODY != 0 => {
                self.open(memory, Open::TypeBlock, 0, 0)?;
                next = Typing::Block;
            }
            (Token::Mark(Mark::Comma), Open::Ground) if top.small & SEVERAL != 0 || is_head => {
                self.set_top(Context { small: top.small | HEAD, ..top });
            }
            (Token::Mark(Mark::Binary(Step::BitOr | Step::BitAnd)), _) => self.note_type(),
            (Token::Mark(Mark::OpenIndex), _) if is_same_line => {
                self.note_type();
                self.open(memory, Open::TypeList, 0, 0)?;
                next = Typing::Element;
            }
            (Token::Keyword(Keyword::Extends), _) if is_same_line => {
                self.note_type();
                // Between `extends` and `?` it can only belong to an `infer`.
                if top.open != Open::TypeCheck {
                    self.open(memory, Open::TypeCheck, 0, 0)?;
                }
            }
            (Token::Mark(Mark::Question), Open::TypeCheck) => {
                self.set_top(Context { open: Open::TypeChoice, ..top });
            }
            // It says what a parameter of a type can be.
            (_, Open::TypeCheck) if self.below(1).open == Open::TypeArgs => {
                self.close();
                return Ok(Next::Again);
            }
            (Token::Mark(Mark::Colon), Open::TypeChoice) => {
                self.close();
            }
            (Token::Mark(Mark::Question), Open::TypeGroup | Open::TypeList) => {
                self.add_flags(0, PARAMETERS);
                next = Typing::Operator;
            }
            (Token::Mark(Mark::Colon), Open::TypeGroup | Open::TypeList) => self.add_flags(0, PARAMETERS),
            (Token::Mark(Mark::Colon), Open::TypeKey) => {
                self.close();
                self.add_flags(0, IS_ERASED);
                self.save(memory, top.to_word())?;
            }
            (Token::Mark(Mark::Comma), Open::TypeGroup | Open::TypeList) => {
                self.add_flags(0, PARAMETERS);
                next = Typing::Element;
            }
            (Token::Mark(Mark::Comma), Open::TypeArgs) => next = Typing::Element,
            (Token::Mark(Mark::Assign(None)), Open::TypeArgs) => {}
            (Token::Mark(Mark::Binary(Step::Greater)), Open::TypeArgs) => {
                self.close();
                self.args -= 1;
                let ground = self.top();
                if ground.open == Open::Ground && ground.small & ONLY_ARGS != 0 {
                    self.close();
                    (self.state, self.args_end) = (self.after, self.spot.at);
                    return Ok(Next::Done);
                }
                next = self.end_bracket(top.small & GENERIC == 0);
            }
            (Token::Mark(Mark::CloseIndex), Open::TypeList | Open::TypeKey) => {
                self.close();
                next = self.end_bracket(true);
            }
            (Token::Mark(Mark::CloseGroup), Open::TypeGroup) => {
                next = Typing::GroupEnd;
            }
            (Token::Mark(Mark::CloseBrace), Open::TypeTemplate) => next = Typing::Template,
            _ => return self.end_type(memory, token),
        }
        self.state = State::Type(next);
        Ok(Next::Done)
    }

    /// What follows a bracket that is closed.
    fn end_bracket(&self, is_type: bool) -> Typing {
        let around = self.top();
        if around.open == Open::Ground && around.small & IS_MEMBER != 0 {
            Typing::ClassMember(Some(Soft::No))
        } else if is_type {
            Typing::Operator
        } else {
            Typing::Operand
        }
    }

    /// After a bracket. An arrow makes it the parameters of a function type.
    fn end_type_group(&mut self, memory: &Memory, token: Token) -> Turn {
        let Context { small, .. } = self.close();
        let around = self.top();
        let is_arrow = token == Token::Mark(Mark::Arrow) && small & TYPE == 0;
        let next = if small & FILE != 0 {
            Typing::Name(Soft::No)
        } else if around.open == Open::Ground && around.small & (HEAD | IS_MEMBER) != 0 {
            self.end_bracket(true)
        } else if is_arrow {
            Typing::Operand
        } else if small & PARAMETERS != 0 {
            return wrong(memory);
        } else {
            Typing::Operator
        };
        self.state = State::Type(next);
        Ok(if is_arrow && next == Typing::Operand { Next::Done } else { Next::Again })
    }

    /// A piece of a template text in a type.
    fn end_type_template(&mut self, memory: &Memory, token: Token) -> Turn {
        let Token::Template { is_last, .. } = token else { return wrong(memory) };
        let mut next = Typing::Operand;
        if is_last {
            self.close();
            next = if self.top().open == Open::TypeBlock { Typing::Block } else { Typing::Operator };
        }
        self.state = State::Type(next);
        Ok(Next::Done)
    }

    /// Goes over what stands between braces.
    fn skip(&mut self, memory: &Memory, token: Token) -> Result<(), Raised> {
        match token {
            Token::End => return wrong(memory),
            Token::Mark(Mark::OpenBrace) => self.open(memory, Open::TypeBlock, 0, 0)?,
            Token::Template { is_last: false, .. } => {
                self.open(memory, Open::TypeTemplate, 0, 0)?;
                self.state = State::Type(Typing::Operand);
            }
            Token::Mark(Mark::CloseBrace) => {
                self.close();
                let around = self.top();
                if around.open == Open::TypeBlock {
                    return Ok(());
                }
                let is_ground = around.open == Open::Ground;
                if is_ground && around.small & (HEAD | BODY) == HEAD | BODY {
                    self.close();
                    self.attempt = None;
                    self.state = State::EndStatement;
                } else if is_ground && around.small & IS_LISTED != 0 {
                    self.state = State::Type(Typing::Listed);
                } else {
                    self.state = State::Type(Typing::Operator);
                }
            }
            _ => {}
        }
        Ok(())
    }

    // Statements that give no code.

    /// Whether the token starts one, as far as it alone can say.
    pub(super) fn starts_erased(&mut self, memory: &Memory, token: Token) -> Result<bool, Raised> {
        match token {
            _ if !self.can_try() => return Ok(false),
            Token::Name(soft @ (Soft::Type | Soft::Declare | Soft::Abstract | Soft::Namespace | Soft::Module)) => {
                self.attempt(State::Statement);
                self.state = State::Type(Typing::Word(soft));
            }
            Token::Keyword(Keyword::Interface) => self.start_interface(memory)?,
            Token::Keyword(Keyword::Function) => self.start_signature(memory, State::Statement)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn start_interface(&mut self, memory: &Memory) -> Result<(), Raised> {
        self.start_ground(memory, HEAD | BODY, Typing::Called, State::Type(Typing::Erased))?;
        Ok(())
    }

    /// `function` starts one of the forms that a function has, or the function.
    pub(super) fn start_signature(&mut self, memory: &Memory, state: State) -> Result<(), Raised> {
        self.attempt(state);
        self.start_ground(memory, HEAD, Typing::Operand, State::Type(Typing::Signature))?;
        Ok(())
    }

    /// The token after a word that can be a name too.
    fn after_word(&mut self, memory: &mut Memory, token: Token, soft: Soft) -> Turn {
        let is_name = matches!(token, Token::Name(_));
        let is_block = matches!(token, Token::Mark(Mark::OpenBrace | Mark::Binary(Step::Multiply)));
        let after = State::Type(Typing::Erased);
        match soft {
            Soft::Type if is_block && self.exports == Exports::Names => {
                self.start_ground(memory, IS_LISTED, Typing::Listed, after)?;
                return Ok(Next::Again);
            }
            _ if self.spot.is_new_line => {}
            Soft::Type if is_name => return self.start_ground(memory, HEAD, Typing::Name(Soft::No), after),
            Soft::Declare
                if matches!(
                    token,
                    Token::Name(Soft::Abstract | Soft::Global | Soft::Module | Soft::Namespace | Soft::Type)
                        | Token::Keyword(
                            Keyword::Class
                                | Keyword::Const
                                | Keyword::Enum
                                | Keyword::Function
                                | Keyword::Interface
                                | Keyword::Let
                                | Keyword::Var
                        )
                ) =>
            {
                self.start_ground(memory, HEAD | BODY, Typing::Declared(false), after)?;
                return Ok(Next::Again);
            }
            Soft::Abstract if token == Token::Keyword(Keyword::Class) && self.can_declare() => {
                self.attempt = None;
                self.state = State::ClassName { is_statement: true };
                return Ok(Next::Done);
            }
            Soft::Namespace | Soft::Module if is_name && self.can_declare() => {
                self.attempt = None;
                self.state = State::SpaceName { is_enum: false, is_inside: false };
                return Ok(Next::Again);
            }
            _ => {}
        }
        wrong(memory)
    }

    /// The token is the name of a `namespace` that has only types.
    pub(super) fn skip_space(&mut self, memory: &Memory) -> Turn {
        self.start_ground(memory, HEAD | BODY, Typing::Called, State::Type(Typing::Erased))?;
        Ok(Next::Again)
    }

    /// The token is the `=` of `import a = b`, which nobody uses.
    pub(super) fn skip_alias(&mut self, memory: &Memory) -> Turn {
        self.start_ground(memory, HEAD, Typing::Operand, State::Type(Typing::Erased))
    }

    /// `export default abstract class`
    pub(super) fn start_abstract(&mut self) {
        self.attempt(State::ExportDefault);
        self.state = State::Type(Typing::Word(Soft::Abstract));
    }

    /// `{ type a }` in an `import` or an `export`.
    pub(super) fn starts_linked(&mut self, token: Token) -> bool {
        let can_start = token == Token::Name(Soft::Type) && self.can_try();
        if can_start {
            self.attempt(self.state);
            self.state = State::Type(Typing::Linked(0));
        }
        can_start
    }

    /// Whether `import type` and what follows can be for types only.
    pub(super) fn start_type_import(&mut self) {
        self.attempt(State::Import);
        self.state = State::Type(Typing::Listed);
    }

    fn read_listed(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let after = State::Type(Typing::Erased);
        if self.top().open != Open::Ground {
            // After `import type`.
            let is_type = match token {
                Token::Name(soft) => soft != Soft::From,
                Token::Mark(mark) => matches!(mark, Mark::OpenBrace | Mark::Binary(Step::Multiply)),
                _ => false,
            };
            if !is_type {
                return wrong(memory);
            }
            self.start_ground(memory, IS_LISTED, Typing::Listed, after)?;
        }
        match token {
            Token::Name(_) if !self.spot.is_new_line => {}
            Token::Mark(Mark::Comma | Mark::Binary(Step::Multiply)) => {}
            Token::Mark(Mark::OpenBrace) => {
                self.open(memory, Open::TypeBlock, 0, 0)?;
                self.state = State::Type(Typing::Block);
            }
            Token::Mark(Mark::Assign(None)) => {
                // `import type A = require("b")`
                let ground = self.top();
                self.set_top(Context { small: HEAD, ..ground });
                self.state = State::Type(Typing::Operand);
            }
            Token::Text(_) => {
                self.close();
                self.attempt = None;
                self.is_module = true;
                self.state = State::AfterFile;
            }
            _ => {
                self.is_module = true;
                return self.end_type(memory, token);
            }
        }
        Ok(Next::Done)
    }

    /// The words of `{ type a as b }`. With two after `type`, that one is the name.
    fn read_linked(&mut self, memory: &Memory, token: Token, count: u8) -> Turn {
        if matches!(token, Token::Name(_) | Token::Keyword(_) | Token::Text(_)) && count < 3 {
            self.state = State::Type(Typing::Linked(count + 1));
            return Ok(Next::Done);
        } else if count & 1 == 0 {
            return wrong(memory);
        }
        self.state = match self.attempt.take() {
            Some(Attempt { state: State::ImportName, .. }) => State::ImportComma,
            _ => State::ExportComma,
        };
        Ok(Next::Again)
    }

    // Members of a class.

    /// Finds out whether the member that the token starts gives any code.
    pub(super) fn start_erased_member(&mut self, memory: &Memory) -> Turn {
        self.attempt(State::MemberKey);
        self.start_ground(memory, IS_MEMBER, Typing::ClassMember(None), State::Type(Typing::MemberEnd))?;
        Ok(Next::Again)
    }

    fn read_erased_member(&mut self, memory: &mut Memory, token: Token, last: Option<Soft>) -> Turn {
        let is_key = matches!(token, Token::Mark(Mark::OpenIndex));
        let word = match token {
            Token::Name(soft) => Some(soft),
            // One that says something of the member, as `readonly` does.
            Token::Keyword(Keyword::Static | Keyword::Access) => Some(Soft::Readonly),
            Token::Keyword(_) | Token::Text(_) | Token::Number(_) | Token::Private => Some(Soft::No),
            _ => None,
        };
        if (is_key || word.is_some())
            && let Some(last) = last
        {
            if last == Soft::No || self.spot.is_new_line {
                return self.end_type(memory, token);
            } else if matches!(last, Soft::Declare | Soft::Abstract) {
                self.add_flags(0, IS_ERASED);
            }
        }
        let next = match token {
            _ if word.is_some() => Typing::ClassMember(word),
            Token::Mark(Mark::Question | Mark::Not) => Typing::ClassMember(Some(Soft::No)),
            Token::Mark(Mark::OpenIndex) => {
                self.open(memory, Open::TypeKey, 0, 0)?;
                Typing::Operand
            }
            Token::Mark(Mark::Binary(Step::Less)) => {
                self.open_args(memory, 0)?;
                Typing::Operand
            }
            Token::Mark(Mark::OpenGroup) => {
                self.add_flags(0, IS_CALLED);
                self.open(memory, Open::TypeGroup, PARAMETERS, 0)?;
                Typing::Element
            }
            Token::Mark(Mark::Colon) => {
                let ground = self.top();
                self.set_top(Context { small: ground.small & !IS_MEMBER, ..ground });
                Typing::Operand
            }
            _ => return self.end_type(memory, token),
        };
        self.state = State::Type(next);
        Ok(Next::Done)
    }

    // Expressions.

    /// What a token after an operand means in a `.ts` file only.
    pub(super) fn read_typed(
        &mut self,
        memory: &mut Memory,
        token: Token,
        is_async: bool,
    ) -> Result<Option<Next>, Raised> {
        let is_same_line = !self.spot.is_new_line;
        let top = self.top();
        match token {
            Token::Name(Soft::As | Soft::Satisfies) if is_same_line => {
                if self.ends_before(COMPARED) {
                    self.end_operation(memory, COMPARED)?;
                    return Ok(Some(Next::Again));
                }
                self.keep_place(memory)?;
                self.start_type(memory, State::Type(Typing::Cast)).map(Some)
            }
            Token::Mark(Mark::Not) if is_same_line => {
                self.keep_place(memory)?;
                self.state = State::Operator;
                Ok(Some(Next::Done))
            }
            Token::Mark(Mark::Binary(Step::Less)) if top.open == Open::Extends => {
                self.start_args(memory, State::Operator).map(Some)
            }
            Token::Keyword(Keyword::Implements) if top.open == Open::Extends => {
                self.start_types(memory, State::Operator).map(Some)
            }
            Token::Mark(Mark::Binary(Step::Less)) if self.can_try() => {
                self.is_async = is_async;
                self.attempt(State::Operator);
                self.is_async = false;
                self.start_args(memory, State::Type(Typing::Args)).map(Some)
            }
            Token::Mark(mark @ (Mark::Colon | Mark::Question)) if self.is_parameter() => {
                if mark == Mark::Question {
                    self.state = State::Type(Typing::Optional);
                    return Ok(Some(Next::Done));
                }
                self.start_parameter_type(memory).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// What was read stays a place to write to, but is no name of its own any more.
    fn keep_place(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.is_wrapped = true;
        if let Place::Cover(..) = self.place { self.settle(memory) } else { Ok(()) }
    }

    /// In the first read: whether the last operand can be a parameter of an arrow.
    fn is_parameter(&self) -> bool {
        let is_place = match self.place {
            Place::Name(_) => !self.is_wrapped,
            Place::Cover(..) => true,
            _ => false,
        };
        is_place && !self.writer.is_on && self.below(self.is_rest()).open == Open::Group
    }

    fn is_rest(&self) -> usize {
        (self.top().open == Open::Spread) as usize
    }

    fn start_parameter_type(&mut self, memory: &Memory) -> Turn {
        self.add_flags(self.is_rest(), NO_VALUE);
        self.start_type(memory, State::Operator)
    }

    /// `(a?` goes on as a parameter or as a choice.
    fn after_optional_param(&mut self, memory: &mut Memory, token: Token) -> Turn {
        self.state = State::Operator;
        match token {
            Token::Mark(Mark::Colon) => return self.start_parameter_type(memory),
            Token::Mark(Mark::Comma | Mark::CloseGroup) => self.add_flags(0, NO_VALUE),
            _ => {
                self.start_choice(memory)?;
            }
        }
        Ok(Next::Again)
    }

    /// `:` after a bracket in the first read. Whether what an arrow gives follows, and nothing if that is not known.
    pub(super) fn starts_return(&mut self, memory: &mut Memory) -> Result<bool, Raised> {
        let small = self.top().small;
        if !G::HAS_TYPES || self.writer.is_on || small & NO_NAMES != 0 || self.below(1).open > Open::Yield {
            return Ok(false);
        }
        let is_known = self.answer.0 == self.spot.at;
        if small & (NO_VALUE | NO_GROUP) != 0 || is_known && self.answer.1 || !self.is_in_choice() {
            self.add_flags(0, NO_VALUE);
            self.start_type(memory, State::AfterGroup)?;
        } else if is_known {
            return Ok(false);
        } else {
            self.attempt(State::AfterGroup);
            self.start_type(memory, State::Type(Typing::Return))?;
        }
        Ok(true)
    }

    /// Whether something around the bracket waits for a `:`.
    fn is_in_choice(&self) -> bool {
        let mut depth = 1;
        while depth < MOST_AROUND {
            depth += match self.below(depth).open {
                Open::Choice | Open::Case => return true,
                Open::Otherwise | Open::Yield => 1,
                // With the words below them.
                Open::Assign => 3,
                Open::AssignIf => 4,
                // With the function that it is the value of.
                Open::Concise => 5,
                _ => return false,
            };
        }
        true
    }

    /// Goes over what the arrow would give, up to the `:` that belongs to the choice around it. Without one, it was no arrow.
    /// Only the first read does that, so nothing is written.
    fn look_ahead(&mut self, memory: &Memory, token: Token, ends_value: bool) -> Result<(), Raised> {
        let top = self.top();
        let is_ground = top.open == Open::Ground;
        if is_ground && ends_value && self.spot.is_new_line && starts_value(token) {
            return wrong(memory);
        }
        let is_value = match token {
            Token::End => return wrong(memory),
            Token::Mark(Mark::Question) if is_ground => {
                let small = top.small.checked_add(1).ok_or_else(|| memory.raise(Fault::Syntax))?;
                self.set_top(Context { small, ..top });
                false
            }
            Token::Mark(Mark::Colon) if is_ground => {
                if top.small == 0 {
                    self.end_attempt(true);
                    return Ok(());
                }
                self.set_top(Context { small: top.small - 1, ..top });
                false
            }
            Token::Mark(Mark::Comma | Mark::Semicolon) if is_ground => return wrong(memory),
            Token::Mark(Mark::OpenBrace | Mark::OpenGroup | Mark::OpenIndex) => {
                self.open(memory, Open::Ahead, 0, 0)?;
                false
            }
            Token::Template { is_last: false, .. } => {
                self.open(memory, Open::AheadTemplate, 0, 0)?;
                false
            }
            Token::Mark(Mark::CloseBrace) if top.open == Open::AheadTemplate => {
                self.state = State::Type(Typing::AheadTemplate);
                return Ok(());
            }
            Token::Mark(Mark::CloseBrace | Mark::CloseGroup | Mark::CloseIndex) => {
                if top.open != Open::Ahead {
                    return wrong(memory);
                }
                self.close();
                true
            }
            Token::Mark(Mark::Count { .. }) => ends_value,
            Token::Mark(_) => false,
            Token::Keyword(word) => matches!(word, Keyword::This | Keyword::Super | Keyword::Constant(_)),
            _ => true,
        };
        self.state = State::Type(Typing::Ahead(is_value));
        Ok(())
    }
}

/// What never follows the types of a call.
fn is_sign(token: Token) -> bool {
    matches!(token, Token::Mark(Mark::Binary(Step::Less | Step::Greater | Step::Add | Step::Subtract)))
}

/// Whether a value can start with the token, and nothing goes on with it.
fn starts_value(token: Token) -> bool {
    match token {
        Token::Name(soft) => !matches!(soft, Soft::As | Soft::Satisfies),
        Token::Private | Token::Text(_) | Token::Number(_) | Token::Regex { .. } | Token::Template { .. } => true,
        Token::Keyword(word) => !matches!(word, Keyword::In | Keyword::InstanceOf | Keyword::Extends),
        Token::Mark(mark) => {
            matches!(mark, Mark::OpenBrace | Mark::OpenIndex | Mark::Not | Mark::BitNot | Mark::Count { .. } | Mark::At)
        }
        Token::End => false,
    }
}

/// Whether a type can.
fn starts_type(token: Token) -> bool {
    match token {
        Token::Name(soft) => !matches!(soft, Soft::Is | Soft::As | Soft::Satisfies),
        Token::Text(_) | Token::Number(_) | Token::Template { .. } => true,
        Token::Keyword(word) => {
            matches!(word, Keyword::This | Keyword::Void | Keyword::Typeof | Keyword::New | Keyword::Import)
                || matches!(word, Keyword::Constant(_))
        }
        Token::Mark(mark) => matches!(mark, Mark::OpenBrace | Mark::OpenIndex | Mark::OpenGroup),
        _ => false,
    }
}
