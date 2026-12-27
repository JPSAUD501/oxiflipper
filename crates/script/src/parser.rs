// SPDX-License-Identifier: GPL-3.0-only

//! Turns the tokens of a file into code, one token at a time.
//!
//! What a token means depends on the [`State`], and on the constructs that are still open. Those are [`Context`]s on the
//! stack of the reader, one word each, and not on the stack of the firmware. One token can close them all, and gets a turn
//! for each. So there can be as many as the reader has room for, and no turn is long.
//!
//! It goes through a file twice in the same way. The first time the [`Tables`] learn of every scope and every name, and the
//! second time they know them all. A bracket can be a value, the parameters of an arrow or a pattern: the first time it is
//! read as all of them at once, and the second time that is known. What each part of the grammar does is in a file of its
//! own.

mod class;
mod expression;
mod function;
mod module;
mod pattern;
mod space;
mod statement;
mod types;

use crate::code::{Count, IS_CONSTANT, IS_HIDDEN, NAME, NOWHERE, Step, UNDEFINED_NAME, Writer};
use crate::fault::{Fault, Raised};
use crate::language::Grammar;
use crate::lexer::{Keyword, Mark, Soft, Token, Want};
use crate::memory::Memory;
use crate::names::{Found, Hash, Kind, Name, Region, Tables};
use crate::value::Value;

use class::Member;
use module::Exports;
use statement::Exit;
use types::{Attempt, Typing};

macro_rules! opens {
    ($($(#[$note:meta])* $name:ident)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
        #[repr(u8)]
        enum Open {
            $($(#[$note])* $name),*
        }

        const OPEN: &[Open] = &[$(Open::$name),*];
    };
}

opens! {
    File
    /// `{`. `small`: it has a scope of its own.
    Block
    /// Up to its end. `at`: the end to fill in. `small`: [`function::IS_STATEMENT`] and the others. Below: the function
    /// around it, and the name of a statement.
    Function
    /// The cases of a `switch`. `at`: the last test, which goes to the next case. `small`: [`statement::HAS_SCOPE`] and the
    /// others. Below: the `default`, and the [`Flow`].
    Switch
    /// A block of an `enum` or a `namespace`. `small`: what it is. `at`: the end to fill in, and in the first read its scope.
    /// Below: the function around it, [`Parser::exports`] before it, and where its name is.
    Space
    /// A `static` block. `small`: it has a scope of its own.
    StaticBlock

    // What waits for the end of a statement.
    /// `if`, up to the `else`. `at`: where to go without it.
    If
    /// `at`: the end to fill in.
    Else
    /// The body of a loop. `at`: where to go again. `small`: whether its head has a scope. Below: the [`Flow`].
    Loop
    /// `do`. `at`: its start. Below: the [`Flow`].
    Do
    /// A label. Below: the [`Flow`].
    Label
    /// The block of a `try`, of its `catch` or of its `finally`. `at`: the jumps to the end. `small`: which one it is.
    Try

    /// Of a class. `small`: [`class::IS_STATEMENT`] and the others. Below: what [`Parser::class`] says.
    Class
    /// A function that becomes a member of the object below. `at`: its name. `small`: what it is.
    Method
    /// The members of an object. `small`: [`expression::NO_NAMES`] and the others. `at`: its note.
    Object
    /// A pattern. `small`: how its names are declared, and how many keys are on the stack. `at`: how many names of keys are
    /// below, and [`pattern::IS_WHOLE`].
    ListPattern
    ObjectPattern
    /// Where a pattern is that was not used yet. `at`: its code. `small`: whose it is. Below: the jump to fill in.
    Owner
    /// What an element of a pattern takes. `at`: a name. `small`: which one.
    Element
    /// Where an element of a pattern goes, as in [`Open::Assign`].
    Bind

    // Of a type, which is a machine of its own in `types.rs`.
    /// What a type stands on. `small`: what can follow it.
    Ground
    /// `small`: what it can be.
    TypeGroup
    TypeList
    /// `small`: whether a function type follows.
    TypeArgs
    /// The key of a member.
    TypeKey
    TypeBlock
    TypeTemplate
    /// Between `extends` and `?`.
    TypeCheck
    /// Between `?` and `:`.
    TypeChoice
    /// A bracket that is only gone over.
    Ahead
    AheadTemplate

    // From here on, what holds an expression.
    Statement
    /// `at`: the record of the name. `small`: its kind. Below: where it is.
    Let
    /// The value of a member of an `enum`. `at`: its name.
    EnumValue
    /// The value of a pattern. Below: its [`Open::Owner`].
    OwnerValue
    /// `at`: the jump over it.
    PatternDefault
    /// The key of an element of a pattern.
    PatternKey
    /// What an element of a pattern is written to.
    Target
    Return
    Throw
    /// What an arrow gives without a `return`.
    Concise
    /// `small`: what it can be.
    Group
    /// The value of a parameter that is not given. `at`: the record of its name. `small`: which one it is. Below: the jump
    /// over it.
    Default
    /// In the first read: the same in a bracket.
    CoverDefault
    /// `small`: the arguments so far. `at`: what is called.
    Call
    Index
    SuperIndex
    /// `small`: what it can be. `at`: its note.
    List
    /// `...`. Below: what it is in.
    Spread
    /// `at`: the name. `small`: how it is given.
    Field
    /// The key of a member.
    Key
    /// The parent of a class.
    Extends
    /// The value of a field of a class.
    ClassField
    IfHead
    /// `at`: the start of the test.
    WhileHead
    /// Below: the [`Flow`].
    DoHead
    SwitchHead
    Case
    /// The first part of a `for`. `small`: it is more than one expression. `at`: its note.
    ForHead
    ForTest
    /// `at`: the start of the test. Below: the jump over the step, and the one out of the loop.
    ForStep
    /// `at`: the record of the name, if it is a new one. `small`: which loop it is. Below: where each value goes.
    EachHead
    ExportDefault
    /// Between `?` and `:`. `at`: where to go for the other one.
    Choice
    /// `small`: the values so far.
    Template
    /// `at`: how many texts are below. `small`: the values so far.
    Tagged

    // From here on, what an expression is made of.
    /// After `:`. `at`: the end to fill in.
    Otherwise
    /// `at`: the name of a field. `small`: how it is written, see [`Parser::emit_store`], and the operation before that.
    /// Below: where a name is.
    Assign
    /// `&&=`, `||=` and `??=`. The same, and below that the jump over it.
    AssignIf
    /// `small`: whether it hands over all values of another one.
    Yield
    /// `small`: the step.
    Binary
    /// `&&`, `||` and `??`. `at`: the end to fill in. `small`: whether it is `??`, and the level.
    Both
    /// `small`: the step.
    Unary
    /// `small`: whether down.
    Count
    /// What is called with `new`.
    New
    /// Up to the end of what follows `?.`. `at`: the jumps there.
    Chain
}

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
    /// In another file.
    Import,
    /// It is a field of the first name so many scopes up.
    Member(u8),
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
            Home::Import => (7, 0),
            Home::Member(up) => (8, up),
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
            7 => Home::Import,
            8 => Home::Member((word >> 16) as u8),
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
    /// The same for `#name`.
    Private,
    /// The key of a field of the parent is on the stack.
    Super,
    /// In the first read: a list or an object that can be a pattern, what it can be, and its note.
    Cover(u8, u16),
    /// In the first read: an element of one of those that was looked at.
    Noted,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Statement,
    /// A statement has ended, and with it everything that was waiting for one.
    EndStatement,
    AfterIf,
    /// After the body of a `do`.
    AfterDo,
    /// After the whole of it, where a semicolon can be missing on the same line.
    EndDo,
    AfterTry,
    /// What follows has to be a block.
    OpenBlock,
    CatchHead,
    CatchName,
    CatchClose,
    OpenCases,
    /// After `case ...` or `default`.
    CaseColon,
    /// After `break` and `continue`. Whether it is a `break`.
    JumpLabel(bool),
    /// The jump goes out of one thing after the other.
    Leaving(Exit),
    Semicolon,
    OpenHead,
    AfterFor,
    OpenFor,
    ForStart,
    /// After the name.
    ForLet(Kind),
    ForTest,
    ForStep,

    Operand,
    Operator,
    Element,
    GroupElement,
    Argument,
    AfterGroup,
    /// After a dot.
    Member,
    AfterOptional,
    AfterNew,
    NewTarget,
    AfterSuper,
    SuperMember,
    AfterImport,
    ImportMeta,
    PrivateIn,
    AfterYield,
    /// A piece of a template text follows.
    Template,
    /// After a member of an object.
    ObjectNext,

    LetName(Kind),
    /// After the name.
    Let(Kind),
    /// After `return`.
    Return,

    PatternElement,
    PatternKey,
    PatternAfterKey,
    PatternTarget,
    /// After what an element goes to.
    PatternBind,
    PatternNext,
    AfterPattern,

    /// After `function`. Whether it is a statement, and what the function is.
    FunctionWord {
        is_statement: bool,
        kind: u8,
    },
    FunctionName {
        is_statement: bool,
        kind: u8,
    },
    OpenParams {
        is_statement: bool,
        kind: u8,
    },
    Param,
    /// After a word that makes a parameter a field, or is its name.
    ParamWord,
    AfterParam,
    EndParam,
    RestParam,
    EndParams,
    AfterParams,
    OpenBody,
    /// After the name before an arrow.
    OnlyParam,
    /// After `async` and the only parameter.
    AsyncArrow,
    ArrowBody,
    /// Whether the value of an arrow stands without a `return`.
    EndFunction {
        is_concise: bool,
    },

    ClassName {
        is_statement: bool,
    },
    ClassHead {
        is_statement: bool,
    },
    OpenClass,
    /// The start of a member of a class or of an object.
    MemberKey,
    /// The same, after `*`.
    MemberMore,
    /// After a word that says what a member is, or is its name.
    MemberWord,
    AfterKey,
    /// The fields get the values of the parameters. The next one, and whether that follows `super()`.
    Property {
        at: u16,
        is_call: bool,
    },

    Import,
    /// After `import a`.
    ImportNext,
    ImportRest,
    ImportAll,
    ImportAllName,
    ImportName,
    ImportAs,
    ImportLocal,
    ImportComma,
    Export,
    ExportDefault,
    ExportName,
    ExportAs,
    ExportAlias,
    ExportComma,
    AfterExports,
    ExportAll,
    ExportAllName,
    ModuleFrom,
    ModuleFile,
    AfterFile,
    OpenAttributes,
    Attribute,
    AttributeColon,
    AttributeValue,
    AttributeComma,

    Type(Typing),
    /// The name of an `enum` or a `namespace`, or the one after a dot.
    SpaceName {
        is_enum: bool,
        is_inside: bool,
    },
    StartSpace,
    /// After the name.
    SpaceNext,
    EnumKey,
    /// After the name of a member.
    EnumNext,
    EnumComma,
    EndSpace,
    AfterSpace,

    End,
}

/// The names that a frame can have.
const MOST_LOCALS: u8 = 255;

/// What the parser does with a token takes, in the measure of [`Memory::add_work`].
const TOKEN: usize = 8;

/// The function that is read.
#[derive(Clone, Copy, Default)]
struct Frame {
    /// Where its [`Step::Body`] is.
    body: u16,
    /// Its text.
    name: u16,
    parameters: u8,
    /// How many names its frame has here, and how many at most.
    locals: u8,
    most: u8,
    /// How many parameters are before the first one that has a value of its own.
    length: u8,
    /// See [`crate::code::Function`].
    kind: u8,
    flags: u8,
    /// The [`Flow`] around it.
    flow: u16,
}

impl Frame {
    /// Its parameters have a scope of their own.
    const HAS_DEFAULT: u8 = 1;
    /// It is not the file.
    const IS_INSIDE: u8 = 2;
    const USES_SUPER: u8 = 4;
    /// A parameter before this one has a value of its own, or this one does.
    const HAS_VALUE: u8 = 8;
    /// Its parameters are read.
    const IN_BODY: u8 = 16;
    // What an arrow has when the function around it does.
    /// `super.name` means something.
    const HAS_HOME: u8 = 32;
    /// So does `super()`, as far as the second read knows.
    const HAS_PARENT: u8 = 64;
    /// And `new.target`.
    const HAS_TARGET: u8 = 128;

    fn is(self, flag: u8) -> bool {
        self.flags & flag != 0
    }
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
    /// The function is made that is declared under it, or the key of a `#name`.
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

type Turn = Result<Next, Raised>;

/// Where a token starts.
#[derive(Clone, Copy)]
pub(crate) struct Start {
    pub at: u32,
    pub line: u32,
    pub is_new_line: bool,
}

pub(crate) struct Parser<'r, G> {
    pub tables: Tables<'r, G>,
    pub writer: Writer,
    /// Where the reader has to go on, if that is not behind the last token.
    pub back: Option<Start>,
    state: State,
    place: Place,
    /// The place stands in brackets.
    is_wrapped: bool,
    /// The last operand is the word `async`.
    is_async: bool,
    /// Where the innermost [`Flow`](statement::Flow) and class are on the stack, or 0.
    flow: u16,
    class: u16,
    frame: Frame,
    member: Member,
    entering: Option<Entering>,
    /// The names at the top go to an object.
    is_apart: bool,
    is_module: bool,
    exports: Exports,
    /// Where the names at the top are written down.
    tops: u16,
    /// The places of the last link of the module, and of the first one of the statement.
    links: u16,
    first_link: u16,
    /// Where the place of that one is written.
    link_before: u16,
    /// The name that was read last, and the record of the one that was declared last.
    hash: Hash,
    declared: u16,
    declared_place: Named,
    /// Whether the function that starts has a name.
    has_name: bool,
    /// What a function or a class that starts here takes its name from: the text, and in the first read the record.
    hint: (u16, u16),
    next_hint: (u16, u16),
    /// The token, and the line of the last step.
    spot: Start,
    before: u32,
    /// What the token is known by, how long it is, and its text if that was asked for.
    word: Hash,
    size: usize,
    text: u16,
    /// Where it goes on after a type, what was known of that, how many `<` are open, and where the last `>` was.
    after: State,
    typed: u8,
    args: u8,
    args_end: u32,
    attempt: Option<Attempt>,
    /// Where the last attempt was, and whether it worked out.
    answer: (u32, bool),
}

const NO_HINT: (u16, u16) = (NOWHERE, NOWHERE);
/// The text of the token was not asked for yet.
const NOT_ASKED: u16 = 0;
const NO_ANSWER: (u32, bool) = (u32::MAX, false);

fn told<T>(memory: &Memory, result: Result<T, Fault>) -> Result<T, Raised> {
    result.map_err(|fault| memory.raise(fault))
}

fn wrong<T>(memory: &Memory) -> Result<T, Raised> {
    Err(memory.raise(Fault::Syntax))
}

fn expect(memory: &Memory, token: Token, mark: Mark) -> Result<(), Raised> {
    if token == Token::Mark(mark) { Ok(()) } else { wrong(memory) }
}

impl<'r, G: Grammar> Parser<'r, G> {
    pub fn new(memory: &mut Memory, tables: Tables<'r, G>, file: &[u8], is_apart: bool) -> Result<Self, Raised> {
        let mut parser = Self {
            tables,
            writer: Writer::new(memory, file)?,
            back: None,
            state: State::Statement,
            place: Place::Value,
            is_wrapped: false,
            is_async: false,
            flow: 0,
            class: 0,
            frame: Frame::default(),
            member: Member::default(),
            entering: None,
            is_apart,
            is_module: false,
            exports: Exports::No,
            tops: 0,
            links: NOWHERE,
            first_link: NOWHERE,
            link_before: NOWHERE,
            hash: Hash::EMPTY,
            declared: 0,
            declared_place: Named::GLOBAL,
            has_name: false,
            hint: NO_HINT,
            next_hint: NO_HINT,
            spot: Start { at: 0, line: 1, is_new_line: false },
            before: 1,
            word: Hash::EMPTY,
            size: 0,
            text: NOT_ASKED,
            after: State::End,
            typed: 0,
            args: 0,
            args_end: 0,
            attempt: None,
            answer: NO_ANSWER,
        };
        told(memory, parser.tables.open_scope(Region::File, 0))?;
        parser.open(memory, Open::File, 0, 0)?;
        Ok(parser)
    }

    pub fn start_token(&mut self, spot: Start, word: Hash, size: usize) {
        self.before = self.spot.line;
        (self.spot, self.word, self.size, self.text) = (spot, word, size, NOT_ASKED);
    }

    /// Goes back to the start of the file, to write its code.
    pub fn start_writing(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        self.tables.rewind();
        self.writer.is_on = true;
        self.state = State::Statement;
        // Nobody else sees the names of a module.
        self.is_apart &= !self.is_module;
        self.writer.has_bytes = !G::HAS_TYPES && !self.is_module;
        self.answer = NO_ANSWER;
        let kind = self.frame.kind;
        (self.flow, self.class, self.frame) = (0, 0, Frame { kind, name: NOWHERE, ..Frame::default() });
        (self.before, self.spot.line) = (1, 1);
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
            State::EndStatement
                | State::EndFunction { .. }
                | State::OnlyParam
                | State::Leaving(_)
                | State::Property { .. }
                | State::StartSpace
                | State::EndSpace
                | State::AfterSpace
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
            State::OnlyParam => self.read_only_param(memory),
            State::EndFunction { is_concise } => self.end_function(memory, is_concise),
            State::Leaving(exit) => self.leave_some(memory, exit),
            // Only a file with types comes to these.
            State::Property { at, is_call } if G::HAS_TYPES => self.set_property(memory, at, is_call),
            State::StartSpace if G::HAS_TYPES => self.end_space_head(memory),
            State::EndSpace if G::HAS_TYPES => self.end_space(memory),
            State::AfterSpace if G::HAS_TYPES => self.after_space(memory),
            _ => self.end_statement(memory),
        }
    }

    /// Reads a token, and says whether it is used up.
    pub fn take(&mut self, memory: &mut Memory, token: Token) -> Result<bool, Raised> {
        memory.add_work(TOKEN);
        Ok(self.step(memory, token)? == Next::Done)
    }

    /// What the next token can be.
    pub fn want(&self) -> Want {
        match self.state {
            State::Operator | State::AfterGroup => Want::Operator,
            State::Type(typing) if G::HAS_TYPES => Self::want_of(typing),
            State::Template => Want::Template { is_raw: self.top().open == Open::Tagged },
            _ => Want::Value,
        }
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
        self.emit(memory, if self.frame.is(Frame::IS_INSIDE) { Step::Drop } else { Step::Result })
    }

    fn clear(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.frame.is(Frame::IS_INSIDE) { Ok(()) } else { self.emit(memory, Step::Clear) }
    }

    /// The text of the token, which is a name or a word.
    fn token_text(&mut self, memory: &mut Memory) -> Result<u16, Raised> {
        if self.text == NOT_ASKED {
            self.text = self.writer.name(memory, self.size)?;
        }
        Ok(self.text)
    }

    // What is open.

    fn save(&mut self, memory: &Memory, word: u32) -> Result<(), Raised> {
        told(memory, self.tables.push(word))
    }

    fn open(&mut self, memory: &Memory, open: Open, small: u8, at: u16) -> Result<(), Raised> {
        self.save(memory, Context { open, small, at }.to_word())
    }

    fn top(&self) -> Context {
        self.below(0)
    }

    fn below(&self, count: usize) -> Context {
        Context::from_word(self.tables.below(count))
    }

    fn close(&mut self) -> Context {
        Context::from_word(self.tables.pop())
    }

    /// Puts another context in the place of the one on the top.
    fn set_top(&mut self, context: Context) {
        self.tables.set_at(self.tables.depth, context.to_word());
    }

    fn save_named(&mut self, memory: &Memory, named: Named) -> Result<(), Raised> {
        named.to_words().into_iter().try_for_each(|word| self.save(memory, word))
    }

    fn saved_named(&mut self) -> Named {
        let text = self.tables.pop();
        Named::from_words([self.tables.pop(), text])
    }

    /// The code from here on belongs to another function.
    fn start_frame(&mut self, memory: &Memory, frame: Frame) -> Result<(), Raised> {
        let Frame { body, name, parameters, locals, most, length, kind, flags, flow } = self.frame;
        self.save(memory, body as u32 | (name as u32) << 16)?;
        self.save(memory, u32::from_le_bytes([parameters, locals, most, length]))?;
        self.save(memory, flow as u32 | (kind as u32) << 16 | (flags as u32) << 24)?;
        self.frame = Frame { flow: core::mem::take(&mut self.flow), ..frame };
        Ok(())
    }

    fn restore_frame(&mut self) {
        self.flow = self.frame.flow;
        let [a, b, kind, flags] = self.tables.pop().to_le_bytes();
        let [parameters, locals, most, length] = self.tables.pop().to_le_bytes();
        let word = self.tables.pop();
        let (body, name, flow) = (word as u16, (word >> 16) as u16, u16::from_le_bytes([a, b]));
        self.frame = Frame { body, name, parameters, locals, most, length, kind, flags, flow };
    }

    // Scopes and names.

    /// A token opens a scope: the first time in any case, and the second time if there is anything in it.
    fn open_scope(&mut self, memory: &mut Memory, region: Region) -> Result<bool, Raised> {
        if !self.writer.is_on {
            told(memory, self.tables.open_scope(region, self.spot.at))?;
            return Ok(true);
        }
        let is_there = self.tables.next_scope(self.spot.at) == Some(region);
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
                    let kind = self.tables.name(index).kind;
                    let is_constant = matches!(kind, Kind::Const | Kind::Import | Kind::Alias);
                    let is_hidden = self.is_module || kind == Kind::Hidden;
                    let flags = if is_constant { IS_CONSTANT } else { 0 } | if is_hidden { IS_HIDDEN } else { 0 };
                    self.writer.put(memory, &[u8::MAX, u8::MAX, flags])?;
                }
                Phase::Values => self.give_value(memory, index, is_file)?,
                Phase::Functions => {
                    let step = match self.tables.name(index).kind {
                        Kind::Function => Some(Step::Closure),
                        Kind::Private => Some(Step::PrivateKey),
                        _ => None,
                    };
                    if let Some(step) = step {
                        self.emit_half(memory, step, NOWHERE)?;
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
                    // The names of a module hide nothing.
                    self.emit(memory, if self.is_module { Step::Drop } else { Step::Publish })?;
                }
                self.write_body(memory)?;
                self.start_module(memory)?;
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
        if name.kind == Kind::Member {
            return;
        }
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
            Kind::Space if !is_file || !self.is_apart => self.emit(memory, Step::Undefined)?,
            Kind::Itself if name.is(Name::CAPTURED) => self.emit(memory, Step::Itself)?,
            Kind::Arguments => self.emit_byte(memory, Step::Rest, 0)?,
            kind if name.can_be_early()
                && kind != Kind::Parameter
                && name.is(Name::EARLY)
                && !name.is(Name::CAPTURED)
                && !is_file =>
            {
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
        let home = if G::HAS_TYPES && name.kind == Kind::Member {
            Home::Member(up)
        } else if self.is_top(index) {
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
    fn declare(&mut self, memory: &mut Memory, kind: Kind) -> Result<(), Raised> {
        let is_field = self.are_fields();
        let kind = match kind {
            Kind::Let | Kind::Const | Kind::Var | Kind::Alias if is_field => Kind::Member,
            _ => kind,
        };
        self.declare_as(memory, self.word, kind, Name::PENDING | if is_field { Name::EXPORTED } else { 0 })?;
        if self.writer.is_on {
            let index = self.declared as usize;
            let is_top = self.is_top(index);
            if is_top || is_field || self.tables.name(index).is(Name::NAMED) {
                self.declared_place.text = self.token_text(memory)?;
            }
            if is_top {
                self.write_top(memory);
                return self.export_declared(memory);
            }
        }
        Ok(())
    }

    /// Declares a name that is not the token.
    fn declare_as(&mut self, memory: &mut Memory, hash: Hash, kind: Kind, flags: u8) -> Result<(), Raised> {
        if !self.writer.is_on {
            self.declared = told(memory, self.tables.declare(hash, kind, flags))?;
            return Ok(());
        }
        let Some(Found { index, up, .. }) = self.tables.find(hash) else { return Err(memory.raise(Fault::Changed)) };
        self.declared = index as u16;
        self.declared_place = self.first(index, up);
        Ok(())
    }

    /// Writes the text of the name that was declared last to the names at the top.
    fn write_top(&mut self, memory: &mut Memory) {
        let at = self.tops + (self.declared - self.tables.get(0).names) * NAME as u16;
        self.writer.set(memory, at, &self.declared_place.text.to_le_bytes());
    }

    /// The name that a record is of has its value now.
    fn end_declaration(&mut self, record: u16) {
        if self.writer.is_on {
            self.tables.set_done(record as usize);
        } else {
            self.tables.end_pending(record);
        }
    }

    /// What the name of the token means where it is used.
    fn look_up(&mut self, memory: &mut Memory) -> Result<Named, Raised> {
        self.hash = self.word;
        if !self.writer.is_on {
            return Ok(Named::GLOBAL);
        }
        let Some(Found { index, up, is_inside, is_shared }) = self.tables.find(self.word) else {
            let text = self.token_text(memory)?;
            return Ok(Named { text, is_constant: text == UNDEFINED_NAME, ..Named::GLOBAL });
        };
        let name = self.tables.name(index);
        let mut named = self.first(index, up);
        if is_shared {
            named.home = Home::Member(up);
        }
        match named.home {
            Home::Global | Home::Member(_) => {
                named.text = self.token_text(memory)?;
                return Ok(named);
            }
            Home::First => named.home = if name.kind == Kind::Import { Home::Import } else { Home::File },
            _ => named.is_early = name.can_be_early() && name.is(Name::EARLY) && (is_inside || !name.is(Name::DONE)),
        }
        if name.kind == Kind::Itself && !name.is(Name::CAPTURED) {
            named.home = Home::Itself;
        }
        named.is_constant = matches!(name.kind, Kind::Const | Kind::Itself | Kind::Import | Kind::Alias);
        if named.is_early || named.is_constant || name.is(Name::NAMED) {
            named.text = self.token_text(memory)?;
        }
        Ok(named)
    }

    /// The name of the token is the key of a member that only its class can reach.
    fn look_up_private(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        let named = self.look_up(memory)?;
        self.use_name(memory)?;
        if self.writer.is_on && named.home == Home::Global {
            return wrong(memory);
        }
        self.load(memory, named)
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
            Home::Import => self.emit_half(memory, Step::Import, named.slot)?,
            Home::Member(up) => {
                self.emit_outer(memory, Step::Outer, up, 0)?;
                self.emit_half(memory, Step::Get, named.text)?;
            }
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
            Home::First | Home::Itself | Home::Import => self.emit_half(memory, Step::InitFile, named.slot),
            Home::Member(up) => {
                self.emit_outer(memory, Step::Outer, up, 0)?;
                self.emit(memory, Step::Swap)?;
                self.emit_half(memory, Step::Set, named.text)
            }
        }
    }

    fn emit_outer(&mut self, memory: &mut Memory, step: Step, up: u8, slot: u16) -> Result<(), Raised> {
        let [a, b] = slot.to_le_bytes();
        self.writer.step(memory, self.before, step, &[up, a, b])
    }

    // Tokens.

    /// A name that the reader needs and the file does not say. The text of the token is gone then.
    fn name_of(&mut self, memory: &mut Memory, text: &str) -> Result<u16, Raised> {
        for (index, byte) in text.bytes().enumerate() {
            self.writer.set_draft(memory, index, byte)?;
        }
        self.writer.name(memory, text.len())
    }

    /// The same for a key that is written as a text.
    fn text_key(&mut self, memory: &mut Memory, name: u16) -> Result<u16, Raised> {
        if G::HAS_TYPES { Ok(name) } else { self.writer.key(memory, name) }
    }

    /// The name that a token is where any word can be one, such as after a dot.
    fn any_name(&mut self, memory: &mut Memory, token: Token) -> Result<u16, Raised> {
        match token {
            Token::Name(_) | Token::Keyword(_) => self.token_text(memory),
            _ => wrong(memory),
        }
    }

    /// The name that a token has to be.
    fn expect_name(&self, memory: &Memory, token: Token) -> Result<(), Raised> {
        if matches!(token, Token::Name(_)) { Ok(()) } else { wrong(memory) }
    }

    /// A semicolon ends a statement, or what can stand for one: a bracket that closes, the end of the file or of the line.
    fn end_simple(&mut self, memory: &mut Memory, token: Token) -> Turn {
        let has_semicolon = token == Token::Mark(Mark::Semicolon);
        if self.top().open == Open::ForHead {
            if !has_semicolon {
                return wrong(memory);
            }
            self.close();
            self.state = State::ForTest;
        } else {
            if !has_semicolon && !self.spot.is_new_line && !matches!(token, Token::End | Token::Mark(Mark::CloseBrace))
            {
                return wrong(memory);
            }
            self.state = State::EndStatement;
        }
        Ok(if has_semicolon { Next::Done } else { Next::Again })
    }

    fn step(&mut self, memory: &mut Memory, token: Token) -> Turn {
        match self.state {
            State::Statement
            | State::AfterIf
            | State::AfterDo
            | State::EndDo
            | State::AfterTry
            | State::OpenBlock
            | State::CatchHead
            | State::CatchName
            | State::CatchClose
            | State::OpenCases
            | State::CaseColon
            | State::JumpLabel(_)
            | State::Semicolon
            | State::OpenHead
            | State::AfterFor
            | State::OpenFor
            | State::ForStart
            | State::ForLet(_)
            | State::ForTest
            | State::ForStep
            | State::LetName(_)
            | State::Let(_)
            | State::Return => self.read_statement(memory, token),
            State::Operand => self.start_operand(memory, token),
            State::Operator => self.read_operator(memory, token),
            State::Element
            | State::GroupElement
            | State::Argument
            | State::AfterGroup
            | State::Member
            | State::AfterOptional
            | State::AfterNew
            | State::NewTarget
            | State::AfterSuper
            | State::SuperMember
            | State::AfterImport
            | State::ImportMeta
            | State::PrivateIn
            | State::AfterYield
            | State::Template
            | State::ObjectNext => self.read_expression(memory, token),
            State::PatternElement
            | State::PatternKey
            | State::PatternAfterKey
            | State::PatternTarget
            | State::PatternBind
            | State::PatternNext
            | State::AfterPattern => self.read_pattern(memory, token),
            State::FunctionWord { .. }
            | State::FunctionName { .. }
            | State::OpenParams { .. }
            | State::Param
            | State::ParamWord
            | State::AfterParam
            | State::EndParam
            | State::RestParam
            | State::EndParams
            | State::AfterParams
            | State::OpenBody
            | State::AsyncArrow
            | State::ArrowBody => self.read_function(memory, token),
            State::ClassName { .. }
            | State::ClassHead { .. }
            | State::OpenClass
            | State::MemberKey
            | State::MemberMore
            | State::MemberWord
            | State::AfterKey => self.read_class(memory, token),
            State::Import
            | State::ImportNext
            | State::ImportRest
            | State::ImportAll
            | State::ImportAllName
            | State::ImportName
            | State::ImportAs
            | State::ImportLocal
            | State::ImportComma
            | State::Export
            | State::ExportDefault
            | State::ExportName
            | State::ExportAs
            | State::ExportAlias
            | State::ExportComma
            | State::AfterExports
            | State::ExportAll
            | State::ExportAllName
            | State::ModuleFrom
            | State::ModuleFile
            | State::AfterFile
            | State::OpenAttributes
            | State::Attribute
            | State::AttributeColon
            | State::AttributeValue
            | State::AttributeComma => self.read_module(memory, token),
            State::Type(typing) if G::HAS_TYPES => self.read_type(memory, token, typing),
            State::SpaceName { .. } | State::SpaceNext | State::EnumKey | State::EnumNext | State::EnumComma
                if G::HAS_TYPES =>
            {
                self.read_space(memory, token)
            }
            State::OnlyParam
            | State::EndStatement
            | State::EndFunction { .. }
            | State::Leaving(_)
            | State::Property { .. }
            | State::StartSpace
            | State::EndSpace
            | State::AfterSpace
            | State::Type(_)
            | State::SpaceName { .. }
            | State::SpaceNext
            | State::EnumKey
            | State::EnumNext
            | State::EnumComma
            | State::End => wrong(memory),
        }
    }
}
