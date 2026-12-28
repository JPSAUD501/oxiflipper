// SPDX-License-Identifier: GPL-3.0-only

//! Cuts a file into names, texts, numbers and marks, one byte at a time, so that a file never has to be in memory.

use crate::code::{NOWHERE, Step, TEXT_HEAD, Writer};
use crate::fault::{Fault, Missing, Raised};
use crate::memory::Memory;
use crate::names::Hash;
use crate::number;
use crate::table::{Table, table};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Token {
    End,
    /// Its text is the draft of the writer, and [`Lexer::hash`] is what it is known by.
    Name(Soft),
    /// `#x`, in the same way.
    Private,
    Text(u16),
    Number(f64),
    /// A piece of a template text: what it means, how it is written if somebody asked for that, and whether it is the last.
    Template {
        text: u16,
        raw: u16,
        is_last: bool,
    },
    Regex {
        text: u16,
        flags: u16,
    },
    Keyword(Keyword),
    Mark(Mark),
}

/// What no name can be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Keyword {
    Await,
    Break,
    Case,
    Catch,
    Class,
    Const,
    Continue,
    Debugger,
    Default,
    Delete,
    Do,
    Else,
    Enum,
    Export,
    Extends,
    Finally,
    For,
    Function,
    If,
    Implements,
    Import,
    In,
    InstanceOf,
    Interface,
    Let,
    New,
    /// `private`, `protected` and `public`.
    Access,
    Return,
    Static,
    Super,
    Switch,
    This,
    Throw,
    Try,
    Typeof,
    Var,
    Void,
    While,
    With,
    Yield,
    /// `null`, `true` and `false`, with the step that gives it.
    Constant(Step),
    /// What is kept for a later JavaScript, and any of these with a `\u` in it.
    Reserved,
}

/// What a name can be beside a name, where it stands in the right place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Soft {
    /// Nothing.
    No,
    Abstract,
    Accessor,
    As,
    Asserts,
    Async,
    Constructor,
    Declare,
    From,
    Get,
    Global,
    Infer,
    Is,
    /// `keyof`, `unique` and `readonly`, which stand before a type.
    Prefix,
    Meta,
    Module,
    Namespace,
    Of,
    Override,
    Proto,
    Readonly,
    Satisfies,
    Set,
    Target,
    Type,
    /// A type that takes no arguments, such as `number`.
    Plain,
}

enum Word {
    Hard(Keyword),
    Soft(Soft),
}

use Word::{Hard, Soft as Mild};

/// Texts, and beside them what each is.
macro_rules! texts {
    ($texts:ident $kinds:ident: $kind:ty; $($text:literal $value:expr,)*) => {
        static $texts: Table = table!($($text)*);
        static $kinds: [$kind; [$($text),*].len()] = [$($value),*];
    };
}

// In the order of their letters.
texts! {
    WORDS WORD_KINDS: Word;
    "__proto__" Mild(Soft::Proto),
    "abstract" Mild(Soft::Abstract),
    "accessor" Mild(Soft::Accessor),
    "any" Mild(Soft::Plain),
    "as" Mild(Soft::As),
    "asserts" Mild(Soft::Asserts),
    "async" Mild(Soft::Async),
    "await" Hard(Keyword::Await),
    "bigint" Mild(Soft::Plain),
    "boolean" Mild(Soft::Plain),
    "break" Hard(Keyword::Break),
    "case" Hard(Keyword::Case),
    "catch" Hard(Keyword::Catch),
    "class" Hard(Keyword::Class),
    "const" Hard(Keyword::Const),
    "constructor" Mild(Soft::Constructor),
    "continue" Hard(Keyword::Continue),
    "debugger" Hard(Keyword::Debugger),
    "declare" Mild(Soft::Declare),
    "default" Hard(Keyword::Default),
    "delete" Hard(Keyword::Delete),
    "do" Hard(Keyword::Do),
    "else" Hard(Keyword::Else),
    "enum" Hard(Keyword::Enum),
    "export" Hard(Keyword::Export),
    "extends" Hard(Keyword::Extends),
    "false" Hard(Keyword::Constant(Step::False)),
    "finally" Hard(Keyword::Finally),
    "for" Hard(Keyword::For),
    "from" Mild(Soft::From),
    "function" Hard(Keyword::Function),
    "get" Mild(Soft::Get),
    "global" Mild(Soft::Global),
    "if" Hard(Keyword::If),
    "implements" Hard(Keyword::Implements),
    "import" Hard(Keyword::Import),
    "in" Hard(Keyword::In),
    "infer" Mild(Soft::Infer),
    "instanceof" Hard(Keyword::InstanceOf),
    "interface" Hard(Keyword::Interface),
    "is" Mild(Soft::Is),
    "keyof" Mild(Soft::Prefix),
    "let" Hard(Keyword::Let),
    "meta" Mild(Soft::Meta),
    "module" Mild(Soft::Module),
    "namespace" Mild(Soft::Namespace),
    "never" Mild(Soft::Plain),
    "new" Hard(Keyword::New),
    "null" Hard(Keyword::Constant(Step::Null)),
    "number" Mild(Soft::Plain),
    "object" Mild(Soft::Plain),
    "of" Mild(Soft::Of),
    "override" Mild(Soft::Override),
    "package" Hard(Keyword::Reserved),
    "private" Hard(Keyword::Access),
    "protected" Hard(Keyword::Access),
    "public" Hard(Keyword::Access),
    "readonly" Mild(Soft::Readonly),
    "return" Hard(Keyword::Return),
    "satisfies" Mild(Soft::Satisfies),
    "set" Mild(Soft::Set),
    "static" Hard(Keyword::Static),
    "string" Mild(Soft::Plain),
    "super" Hard(Keyword::Super),
    "switch" Hard(Keyword::Switch),
    "symbol" Mild(Soft::Plain),
    "target" Mild(Soft::Target),
    "this" Hard(Keyword::This),
    "throw" Hard(Keyword::Throw),
    "true" Hard(Keyword::Constant(Step::True)),
    "try" Hard(Keyword::Try),
    "type" Mild(Soft::Type),
    "typeof" Hard(Keyword::Typeof),
    "undefined" Mild(Soft::Plain),
    "unique" Mild(Soft::Prefix),
    "unknown" Mild(Soft::Plain),
    "var" Hard(Keyword::Var),
    "void" Hard(Keyword::Void),
    "while" Hard(Keyword::While),
    "with" Hard(Keyword::With),
    "yield" Hard(Keyword::Yield),
}
/// The letters of the longest one.
const LONGEST: usize = 11;

/// What the parser waits for, where the same letters can be two things.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Want {
    /// `/` starts a regular expression.
    Value,
    /// `/` divides.
    Operator,
    /// `<` and `>` are marks of their own.
    Type,
    /// A template text goes on. Whether it is also kept as it is written.
    Template { is_raw: bool },
    /// The same in a type, where nobody asks for the text.
    TypeTemplate,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mark {
    OpenBrace,
    CloseBrace,
    OpenGroup,
    CloseGroup,
    OpenIndex,
    CloseIndex,
    Semicolon,
    Comma,
    Dot,
    Question,
    Colon,
    Not,
    BitNot,
    And,
    Or,
    /// `++` and `--`.
    Count {
        down: bool,
    },
    Binary(Step),
    /// `=`, or a step and `=`.
    Assign(Option<Step>),
    /// `&&=`, `||=` and `??=`, with the step that jumps over them.
    AssignIf(Step),
    Arrow,
    Nullish,
    /// `?.`
    Optional,
    /// `...`
    Spread,
    At,
}

// Every beginning of a mark is a mark too, but for `..`, so the longest one is found without looking ahead.
texts! {
    MARKS MARK_KINDS: Mark;
    "{" Mark::OpenBrace,
    "}" Mark::CloseBrace,
    "(" Mark::OpenGroup,
    ")" Mark::CloseGroup,
    "[" Mark::OpenIndex,
    "]" Mark::CloseIndex,
    ";" Mark::Semicolon,
    "," Mark::Comma,
    "." Mark::Dot,
    "?" Mark::Question,
    ":" Mark::Colon,
    "!" Mark::Not,
    "~" Mark::BitNot,
    "&&" Mark::And,
    "||" Mark::Or,
    "++" Mark::Count { down: false },
    "--" Mark::Count { down: true },
    "*" Mark::Binary(Step::Multiply),
    "/" Mark::Binary(Step::Divide),
    "%" Mark::Binary(Step::Remainder),
    "+" Mark::Binary(Step::Add),
    "-" Mark::Binary(Step::Subtract),
    "<<" Mark::Binary(Step::ShiftLeft),
    ">>" Mark::Binary(Step::ShiftRight),
    ">>>" Mark::Binary(Step::ShiftRightZero),
    "<" Mark::Binary(Step::Less),
    "<=" Mark::Binary(Step::LessEqual),
    ">" Mark::Binary(Step::Greater),
    ">=" Mark::Binary(Step::GreaterEqual),
    "==" Mark::Binary(Step::LooseEqual),
    "!=" Mark::Binary(Step::LooseNotEqual),
    "===" Mark::Binary(Step::Equal),
    "!==" Mark::Binary(Step::NotEqual),
    "&" Mark::Binary(Step::BitAnd),
    "^" Mark::Binary(Step::BitXor),
    "|" Mark::Binary(Step::BitOr),
    "=" Mark::Assign(None),
    "=>" Mark::Arrow,
    "*=" Mark::Assign(Some(Step::Multiply)),
    "/=" Mark::Assign(Some(Step::Divide)),
    "%=" Mark::Assign(Some(Step::Remainder)),
    "+=" Mark::Assign(Some(Step::Add)),
    "-=" Mark::Assign(Some(Step::Subtract)),
    "<<=" Mark::Assign(Some(Step::ShiftLeft)),
    ">>=" Mark::Assign(Some(Step::ShiftRight)),
    ">>>=" Mark::Assign(Some(Step::ShiftRightZero)),
    "&=" Mark::Assign(Some(Step::BitAnd)),
    "^=" Mark::Assign(Some(Step::BitXor)),
    "|=" Mark::Assign(Some(Step::BitOr)),
    "**" Mark::Binary(Step::Power),
    "**=" Mark::Assign(Some(Step::Power)),
    "&&=" Mark::AssignIf(Step::And),
    "||=" Mark::AssignIf(Step::Or),
    "??" Mark::Nullish,
    "??=" Mark::AssignIf(Step::Nullish),
    "?." Mark::Optional,
    "..." Mark::Spread,
    "@" Mark::At,
}

fn find_mark(text: &[u8]) -> Option<Mark> {
    MARK_KINDS.get(MARKS.find(text)?).copied()
}

fn find_word(text: &[u8]) -> Option<&'static Word> {
    WORD_KINDS.get(WORDS.find_sorted(text)?)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Between,
    Name,
    /// The backslash of a `\u` in a name.
    NameEscape,
    /// The byte before, which says whether a sign goes on with the number, and what there was so far.
    Number {
        before: u8,
        has: u8,
    },
    /// How long the mark is so far.
    Mark(u8),
    Text,
    Escape,
    /// After a backslash and `\r`, which can be half of the end of a line.
    LineEnd,
    /// After `\0`, which no digit follows.
    Zero,
    /// Behind a backslash and `x`, or `u`, which is a letter in any case, and the digits that are missing.
    Code {
        letter: bool,
        left: u8,
    },
    /// `\u{41}`, and whether there was a digit.
    Braces(bool),
    LineComment,
    /// Whether the byte before was a star.
    Comment {
        star: bool,
    },
    /// A letter outside of ASCII, and how many of its bytes are missing.
    Wide(u8),
    /// The byte that comes again belongs to a space.
    Skip,
    /// `#`
    Private,
    Template,
    /// `$` in a template.
    Dollar,
    /// The byte after a backslash in a template that is kept as it is written.
    RawEscape,
    /// Whether the byte before was a backslash, and whether it is in square brackets.
    Regex {
        is_escaped: bool,
        is_class: bool,
    },
    Flags,
}

/// What a number can have once.
const HEX: u8 = 1;
const POINT: u8 = 2;
const POWER: u8 = 4;
const OCTAL: u8 = 8;
const BINARY: u8 = 16;

pub(crate) struct Lexer {
    state: State,
    pub want: Want,
    /// Whether a line ended since the last token.
    pub is_new_line: bool,
    /// What a name is known by, and its first letters.
    pub hash: Hash,
    word: [u8; LONGEST],
    /// What ends the text, and nothing while a name is read.
    quote: u8,
    mark: [u8; 4],
    /// The bytes of the name, the text or the number so far.
    pub size: usize,
    code: u32,
    /// The first half of a letter that takes two `\u`.
    half: u32,
    has_escape: bool,
    /// Whether the text has a `\x80` to `\xff`, and any other letter outside of ASCII.
    has_bytes: bool,
    has_letters: bool,
    is_after_number: bool,
    /// Nothing of the file was read yet.
    is_first: bool,
    /// The template text as it is written. Its bytes are read again, for what they mean: the next one, and the last.
    raw: u16,
    is_last: bool,
    again: Option<(u16, u16)>,
    regex: u16,
}

/// What a byte did.
pub(crate) enum Lexed {
    /// It belongs to what came before, or to nothing.
    Taken,
    /// It starts a token.
    Started,
    /// It is the last one of a token.
    Finished(Token),
    /// The token ended before it, and it has to be read again.
    Before(Token),
}

/// How long a number can be in a file. It is read when its end is known, and an `f64` is known after fewer digits.
const MOST_DIGITS: usize = 1024;

/// Whether a byte ends a line. Both at once end one line, or two: nothing here counts them.
fn is_line_end(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

fn is_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

/// The bytes of the two letters that end a line and are not in ASCII.
fn is_wide_line_end(bytes: u32) -> bool {
    matches!(bytes & 0xff_ffff, 0xe2_80a8 | 0xe2_80a9)
}

/// The bytes of the spaces that are not in ASCII, and of the mark at the start of a file.
fn is_wide_space(bytes: u32) -> bool {
    matches!(bytes, 0xc2a0 | 0xe1_9a80 | 0xe2_8080..=0xe2_808a | 0xe2_80af | 0xe2_819f | 0xe3_8080 | 0xef_bbbf)
        || is_wide_line_end(bytes)
}

fn wrong<T>(memory: &Memory) -> Result<T, Raised> {
    Err(memory.raise(Fault::Syntax))
}

fn digit(memory: &Memory, byte: u8) -> Result<u32, Raised> {
    (byte as char).to_digit(16).ok_or_else(|| memory.raise(Fault::Syntax))
}

impl Lexer {
    pub fn new(is_first: bool) -> Self {
        Self {
            state: State::Between,
            want: Want::Value,
            is_new_line: false,
            hash: Hash::EMPTY,
            word: [0; LONGEST],
            quote: 0,
            mark: [0; 4],
            size: 0,
            code: 0,
            half: 0,
            has_escape: false,
            has_bytes: false,
            has_letters: false,
            is_after_number: false,
            is_first,
            raw: NOWHERE,
            is_last: false,
            again: None,
            regex: NOWHERE,
        }
    }

    /// Whether the file ends inside a text or a comment.
    pub fn is_inside(&self) -> bool {
        !matches!(self.state, State::Between | State::LineComment)
    }

    /// Whether the next byte can start a token.
    pub fn is_between(&self) -> bool {
        self.state == State::Between
    }

    fn put(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<(), Raised> {
        writer.set_draft(memory, self.size, byte)?;
        self.size += 1;
        self.has_letters |= !byte.is_ascii();
        Ok(())
    }

    /// The name of the text that is in the draft.
    fn end_text(&self, memory: &mut Memory, writer: &mut Writer) -> Result<u16, Raised> {
        if self.has_bytes && !self.has_letters && writer.has_bytes {
            writer.name_of_bytes(memory, self.size)
        } else {
            writer.name(memory, self.size)
        }
    }

    fn put_name(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<(), Raised> {
        self.hash = self.hash.with(byte);
        if let Some(place) = self.word.get_mut(self.size) {
            *place = byte;
        }
        self.put(memory, writer, byte)
    }

    /// A letter in UTF-8. A half without the other one is a letter too, so that no text is lost.
    fn put_letter(&mut self, memory: &mut Memory, writer: &mut Writer, mut letter: u32) -> Result<(), Raised> {
        let is_text = self.quote != 0;
        let half = core::mem::take(&mut self.half);
        if is_text && half != 0 && (0xdc00..0xe000).contains(&letter) {
            // The first half is in the text already, as three bytes.
            self.size -= 3;
            letter = 0x1_0000 + ((half - 0xd800) << 10) + (letter - 0xdc00);
        } else if (0xd800..0xdc00).contains(&letter) {
            self.half = letter;
        }
        let (first, mut left) = match letter {
            0..0x80 => (0, 0),
            0x80..0x800 => (0xc0, 1),
            0x800..0x1_0000 => (0xe0, 2),
            _ => (0xf0, 3),
        };
        let mut byte = first | (letter >> (6 * left)) as u8;
        if !is_text && left == 0 && (!is_name(byte) || self.size == 0 && byte.is_ascii_digit()) {
            return wrong(memory);
        }
        loop {
            if is_text {
                self.put(memory, writer, byte)?
            } else {
                self.put_name(memory, writer, byte)?
            }
            if left == 0 {
                return Ok(());
            }
            left -= 1;
            byte = 0x80 | (letter >> (6 * left)) as u8 & 0x3f;
        }
    }

    /// What goes on after a backslash and its letter.
    fn after_escape(&self) -> State {
        match self.quote {
            0 => State::Name,
            b'`' => State::Template,
            _ => State::Text,
        }
    }

    fn end_name(&mut self) -> Token {
        self.state = State::Between;
        match self.word.get(..self.size).and_then(find_word) {
            _ if self.word[0] == b'#' => Token::Private,
            Some(Hard(_)) if self.has_escape => Token::Keyword(Keyword::Reserved),
            Some(Hard(keyword)) => Token::Keyword(*keyword),
            Some(Mild(soft)) if !self.has_escape => Token::Name(*soft),
            _ => Token::Name(Soft::No),
        }
    }

    pub fn read(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<Lexed, Raised> {
        match self.state {
            State::Between => return self.start(memory, writer, byte),
            State::Skip => {
                self.state = State::Between;
                self.is_new_line |= is_wide_line_end(self.code);
            }
            State::Name if is_name(byte) => self.put_name(memory, writer, byte)?,
            State::Name if byte == b'\\' => self.state = State::NameEscape,
            State::Name if byte >= 0x80 => self.start_wide(memory, writer, byte)?,
            State::Name => return Ok(Lexed::Before(self.end_name())),
            State::NameEscape => {
                if byte != b'u' {
                    return wrong(memory);
                }
                (self.has_escape, self.quote, self.code) = (true, 0, 0);
                self.state = State::Code { letter: true, left: 4 };
            }
            State::Wide(left) => {
                self.code = self.code << 8 | byte as u32;
                if left > 1 {
                    self.state = State::Wide(left - 1);
                } else if !is_wide_space(self.code) {
                    self.put_wide(memory, writer)?;
                } else if self.size > 0 {
                    let name = self.end_name();
                    self.state = State::Skip;
                    return Ok(Lexed::Before(name));
                } else {
                    self.state = State::Between;
                    self.is_new_line |= is_wide_line_end(self.code);
                }
            }
            State::Private => match byte {
                b'!' if self.is_first => self.state = State::LineComment,
                b'\\' => self.state = State::NameEscape,
                0x80.. => self.start_wide(memory, writer, byte)?,
                _ if is_name(byte) && !byte.is_ascii_digit() => {
                    self.state = State::Name;
                    self.put_name(memory, writer, byte)?;
                }
                _ => return wrong(memory),
            },
            State::Number { before, has } => return self.read_number(memory, writer, before, has, byte),
            State::Mark(length) => return self.read_mark(memory, writer, length as usize, byte),
            State::Text => match byte {
                b'\\' => self.state = State::Escape,
                _ if is_line_end(byte) => return wrong(memory),
                _ if byte == self.quote => {
                    self.state = State::Between;
                    let text = if self.want == Want::Type { NOWHERE } else { self.end_text(memory, writer)? };
                    return Ok(Lexed::Finished(Token::Text(text)));
                }
                _ => {
                    self.half = 0;
                    self.put(memory, writer, byte)?;
                }
            },
            State::Escape => self.read_escape(memory, writer, byte)?,
            State::LineEnd => {
                self.state = self.after_escape();
                if byte != b'\n' {
                    return self.read(memory, writer, byte);
                }
            }
            State::Zero => {
                self.state = self.after_escape();
                if byte.is_ascii_digit() {
                    return wrong(memory);
                }
                return self.read(memory, writer, byte);
            }
            State::Code { letter: true, left: 4 } if byte == b'{' => self.state = State::Braces(false),
            State::Code { letter, left } => {
                self.code = self.code << 4 | digit(memory, byte)?;
                if left > 1 {
                    self.state = State::Code { letter, left: left - 1 };
                } else {
                    self.state = self.after_escape();
                    let had_letters = self.has_letters;
                    self.put_letter(memory, writer, self.code)?;
                    if !letter {
                        self.has_bytes |= self.has_letters;
                        self.has_letters = had_letters;
                    }
                }
            }
            State::Braces(true) if byte == b'}' => {
                self.state = self.after_escape();
                self.put_letter(memory, writer, self.code)?;
            }
            State::Braces(_) => {
                self.state = State::Braces(true);
                self.code = self.code << 4 | digit(memory, byte)?;
                if self.code > 0x10_ffff {
                    return wrong(memory);
                }
            }
            State::LineComment => {
                self.code = self.code << 8 | byte as u32;
                if is_line_end(byte) || is_wide_line_end(self.code) {
                    self.is_new_line = true;
                    self.state = State::Between;
                }
            }
            State::Comment { star } => {
                self.code = self.code << 8 | byte as u32;
                self.is_new_line |= is_line_end(byte) || is_wide_line_end(self.code);
                self.state = if star && byte == b'/' { State::Between } else { State::Comment { star: byte == b'*' } };
            }
            State::Template | State::Dollar | State::RawEscape => return self.read_template(memory, writer, byte),
            State::Regex { is_escaped, is_class } => {
                if is_line_end(byte) {
                    return wrong(memory);
                }
                if byte == b'/' && !is_escaped && !is_class {
                    self.regex = writer.name(memory, self.size)?;
                    (self.size, self.code) = (0, 0);
                    self.state = State::Flags;
                    return Ok(Lexed::Taken);
                }
                let is_class = if is_escaped { is_class } else { byte == b'[' || is_class && byte != b']' };
                self.state = State::Regex { is_escaped: byte == b'\\' && !is_escaped, is_class };
                self.put(memory, writer, byte)?;
            }
            State::Flags => {
                if !is_name(byte) && byte != b'\\' {
                    self.state = State::Between;
                    let flags = writer.name(memory, self.size)?;
                    return Ok(Lexed::Before(Token::Regex { text: self.regex, flags }));
                }
                if byte == b'v' {
                    return Err(memory.raise(Fault::Unsupported(Missing::UnicodeClass)));
                }
                let flag = b"dgimsuy".iter().position(|flag| *flag == byte).map_or(0, |index| 1 << index);
                if flag == 0 || self.code & flag != 0 {
                    return wrong(memory);
                }
                self.code |= flag;
                self.put(memory, writer, byte)?;
            }
        }
        Ok(Lexed::Taken)
    }

    fn start_wide(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<(), Raised> {
        self.code = byte as u32;
        let left = byte.leading_ones().saturating_sub(1).min(3) as u8;
        self.state = State::Wide(left);
        if left == 0 { self.put_wide(memory, writer) } else { Ok(()) }
    }

    /// The letter belongs to a name.
    fn put_wide(&mut self, memory: &mut Memory, writer: &mut Writer) -> Result<(), Raised> {
        self.state = State::Name;
        let bytes = self.code.to_be_bytes();
        bytes.into_iter().filter(|byte| *byte != 0).try_for_each(|byte| self.put_name(memory, writer, byte))
    }

    fn read_number(
        &mut self,
        memory: &mut Memory,
        writer: &mut Writer,
        before: u8,
        has: u8,
        byte: u8,
    ) -> Result<Lexed, Raised> {
        let starts_with_zero = self.size == 1 && before == b'0';
        let has_base = has & (HEX | OCTAL | BINARY) != 0;
        let is_after_digit = if has & HEX != 0 { before.is_ascii_hexdigit() } else { before.is_ascii_digit() };
        let seen = match byte {
            b'0'..=b'9' if starts_with_zero => return wrong(memory),
            b'2'..=b'9' if has & BINARY != 0 => return wrong(memory),
            b'8'..=b'9' if has & OCTAL != 0 => return wrong(memory),
            b'0'..=b'9' => Some(0),
            b'_' if is_after_digit && !starts_with_zero => Some(0),
            b'_' => return wrong(memory),
            b'x' | b'X' if starts_with_zero => Some(HEX),
            b'o' | b'O' if starts_with_zero => Some(OCTAL),
            b'b' | b'B' if starts_with_zero => Some(BINARY),
            _ if has & HEX != 0 && byte.is_ascii_hexdigit() => Some(0),
            _ if before == b'_' => return wrong(memory),
            b'n' if has & (POINT | POWER) == 0 => return Err(memory.raise(Fault::Unsupported(Missing::BigInt))),
            _ if has_base => None,
            b'.' if has & (POINT | POWER) == 0 => Some(POINT),
            b'e' | b'E' if has & POWER == 0 => Some(POWER),
            b'+' | b'-' if before.eq_ignore_ascii_case(&b'e') => Some(0),
            _ => None,
        };
        let Some(seen) = seen else {
            self.state = State::Between;
            self.is_after_number = true;
            if has_base && self.size == 2 {
                return wrong(memory);
            }
            let number = if writer.is_on { number::parse(writer.draft(memory, self.size)) } else { Some(0.0) };
            let number = number.ok_or_else(|| memory.raise(Fault::Syntax))?;
            return Ok(Lexed::Before(Token::Number(number)));
        };
        if self.size >= MOST_DIGITS {
            return Err(memory.raise(Fault::TooLarge));
        }
        self.state = State::Number { before: byte, has: has | seen };
        if byte != b'_' {
            self.put(memory, writer, byte)?;
        }
        Ok(Lexed::Taken)
    }

    fn read_escape(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<(), Raised> {
        self.state = self.after_escape();
        let letter = byte == b'u';
        if letter || byte == b'x' {
            self.code = 0;
            self.state = State::Code { letter, left: if letter { 4 } else { 2 } };
            return Ok(());
        }
        self.half = 0;
        let byte = match byte {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'b' => 8,
            b'f' => 12,
            b'v' => 11,
            b'\n' => return Ok(()),
            b'\r' => {
                self.state = State::LineEnd;
                return Ok(());
            }
            b'0' => {
                self.state = State::Zero;
                0
            }
            b'1'..=b'9' => return wrong(memory),
            _ => byte,
        };
        self.put(memory, writer, byte)
    }

    fn read_template(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<Lexed, Raised> {
        let is_raw = self.want == Want::Template { is_raw: true } && self.again.is_none();
        // A line that ends with two bytes is one letter.
        let is_second = core::mem::take(&mut self.half) == b'\r' as u32 && byte == b'\n';
        match (self.state, byte) {
            _ if is_second => {}
            (State::Dollar, b'{') | (State::Template, b'`') => return self.end_template(memory, writer, byte == b'`'),
            (State::Dollar, _) => {
                self.state = State::Template;
                self.put(memory, writer, b'$')?;
                return self.read_template(memory, writer, byte);
            }
            (State::Template, b'$') if self.again.is_none() => self.state = State::Dollar,
            (State::Template, b'\\') if !is_raw => self.state = State::Escape,
            (state, _) => {
                self.has_escape |= byte == b'\\';
                let is_escape = byte == b'\\' && state == State::Template;
                self.state = if is_escape { State::RawEscape } else { State::Template };
                let byte = if byte == b'\r' {
                    self.half = b'\r' as u32;
                    b'\n'
                } else {
                    byte
                };
                self.put(memory, writer, byte)?;
            }
        }
        Ok(Lexed::Taken)
    }

    fn end_template(&mut self, memory: &mut Memory, writer: &mut Writer, is_last: bool) -> Result<Lexed, Raised> {
        self.state = State::Between;
        if self.want == Want::TypeTemplate {
            return Ok(Lexed::Finished(Token::Template { text: NOWHERE, raw: NOWHERE, is_last }));
        }
        let text = self.end_text(memory, writer)?;
        if self.want == (Want::Template { is_raw: true }) && self.has_escape && writer.is_on {
            // A text with a backslash is in the code.
            let first = text + TEXT_HEAD as u16;
            self.again = Some((first, first + self.size as u16));
            (self.raw, self.is_last, self.size) = (text, is_last, 0);
            (self.has_bytes, self.has_letters) = (false, false);
            self.state = State::Template;
            return Ok(Lexed::Taken);
        }
        Ok(Lexed::Finished(Token::Template { text, raw: text, is_last }))
    }

    pub fn is_again(&self) -> bool {
        self.again.is_some()
    }

    /// Reads a byte of a template text again, for what it means, and gives the token after the last one. A backslash that
    /// makes no sense there leaves the text without a meaning.
    pub fn read_again(&mut self, memory: &mut Memory, writer: &mut Writer) -> Result<Option<Token>, Raised> {
        let Some((next, end)) = self.again else { return Ok(None) };
        let mut text = NOWHERE;
        if next < end {
            self.again = Some((next + 1, end));
            let byte = memory.code_byte(next as usize);
            match self.read(memory, writer, byte) {
                Ok(_) => return Ok(None),
                Err(Raised) if memory.fault() != Fault::Syntax => return Err(Raised),
                Err(Raised) => {}
            }
        } else if matches!(self.state, State::Template | State::Zero) {
            text = self.end_text(memory, writer)?;
        }
        self.again = None;
        self.state = State::Between;
        Ok(Some(Token::Template { text, raw: self.raw, is_last: self.is_last }))
    }

    fn read_mark(
        &mut self,
        memory: &mut Memory,
        writer: &mut Writer,
        length: usize,
        byte: u8,
    ) -> Result<Lexed, Raised> {
        match (self.mark[0], byte) {
            (b'/', b'/') if length == 1 => self.state = State::LineComment,
            (b'/', b'*') if length == 1 => self.state = State::Comment { star: false },
            (b'/', _) if length == 1 && self.want == Want::Value => {
                self.state = State::Regex { is_escaped: false, is_class: false };
                return self.read(memory, writer, byte);
            }
            (b'.', b'0'..=b'9') if length == 1 => {
                self.put(memory, writer, b'.')?;
                self.put(memory, writer, byte)?;
                self.state = State::Number { before: byte, has: POINT };
            }
            (b'?', b'0'..=b'9') if length == 2 && self.mark[1] == b'.' => {
                // `a?.5:b`
                self.mark[0] = b'.';
                self.state = State::Mark(1);
                return Ok(Lexed::Before(Token::Mark(Mark::Question)));
            }
            (first, _) => {
                let is_alone = self.want == Want::Type && matches!(first, b'<' | b'>');
                if let Some(place) = self.mark.get_mut(length).filter(|_| !is_alone) {
                    *place = byte;
                    let is_half_spread = length == 1 && first == b'.' && byte == b'.';
                    if is_half_spread || self.mark.get(..=length).and_then(find_mark).is_some() {
                        self.state = State::Mark(length as u8 + 1);
                        return Ok(Lexed::Taken);
                    }
                }
                self.state = State::Between;
                let mark = self.mark.get(..length).and_then(find_mark).ok_or_else(|| memory.raise(Fault::Syntax))?;
                return Ok(Lexed::Before(Token::Mark(mark)));
            }
        }
        Ok(Lexed::Taken)
    }

    fn start(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<Lexed, Raised> {
        (self.size, self.half, self.has_escape) = (0, 0, false);
        (self.has_bytes, self.has_letters) = (false, false);
        let is_after_number = core::mem::take(&mut self.is_after_number);
        if let Want::Template { .. } | Want::TypeTemplate = self.want {
            self.quote = b'`';
            self.state = State::Template;
            return Ok(match self.read_template(memory, writer, byte)? {
                Lexed::Taken => Lexed::Started,
                lexed => lexed,
            });
        }
        match byte {
            b' ' | b'\t'..=b'\r' => {
                self.is_new_line |= is_line_end(byte);
                return Ok(Lexed::Taken);
            }
            b'"' | b'\'' => {
                self.quote = byte;
                self.state = State::Text;
            }
            b'`' => {
                self.want = match self.want {
                    Want::Type => Want::TypeTemplate,
                    want => Want::Template { is_raw: want == Want::Operator },
                };
                self.quote = byte;
                self.state = State::Template;
            }
            b'0'..=b'9' => {
                self.state = State::Number { before: byte, has: 0 };
                self.put(memory, writer, byte)?;
            }
            _ if is_name(byte) || matches!(byte, b'\\' | b'#' | 0x80..) => {
                // It is a space, or makes no sense there anyway.
                if is_after_number && byte.is_ascii() {
                    return wrong(memory);
                }
                (self.hash, self.word[0]) = (Hash::EMPTY, 0);
                match byte {
                    b'\\' => self.state = State::NameEscape,
                    b'#' => {
                        self.state = State::Private;
                        self.put_name(memory, writer, byte)?;
                    }
                    0x80.. => self.start_wide(memory, writer, byte)?,
                    _ => {
                        self.state = State::Name;
                        self.put_name(memory, writer, byte)?;
                    }
                }
            }
            _ => {
                self.mark[0] = byte;
                self.state = State::Mark(1);
            }
        }
        self.is_first &= self.state == State::Private;
        Ok(Lexed::Started)
    }
}
