// SPDX-License-Identifier: GPL-3.0-only

//! Cuts a file into names, texts, numbers and marks, one byte at a time, so that a file never has to be in memory.

use crate::code::{Step, Writer};
use crate::fault::{Fault, Raised};
use crate::memory::Memory;
use crate::names::Hash;
use crate::number;
use crate::value::Value;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Token {
    End,
    /// Its text is the draft of the writer, and [`Lexer::hash`] is what it is known by.
    Name,
    Text(u16),
    Number(f64),
    Keyword(Keyword),
    Mark(Mark),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Keyword {
    Break,
    Catch,
    Const,
    Continue,
    Else,
    Finally,
    For,
    Function,
    If,
    In,
    InstanceOf,
    Let,
    New,
    Return,
    This,
    Throw,
    Try,
    Typeof,
    Var,
    Void,
    While,
    /// `null`, `true` and `false`.
    Constant(Value),
    /// What scripts for the Flipper do not have.
    Unsupported,
    /// What is kept for a later JavaScript, and no name.
    Reserved,
}

const KEYWORDS: &[(&str, Keyword)] = &[
    ("await", Keyword::Unsupported),
    ("break", Keyword::Break),
    ("case", Keyword::Unsupported),
    ("catch", Keyword::Catch),
    ("class", Keyword::Unsupported),
    ("const", Keyword::Const),
    ("continue", Keyword::Continue),
    ("debugger", Keyword::Unsupported),
    ("default", Keyword::Unsupported),
    ("delete", Keyword::Unsupported),
    ("do", Keyword::Unsupported),
    ("else", Keyword::Else),
    ("enum", Keyword::Reserved),
    ("export", Keyword::Unsupported),
    ("extends", Keyword::Unsupported),
    ("false", Keyword::Constant(Value::FALSE)),
    ("finally", Keyword::Finally),
    ("for", Keyword::For),
    ("function", Keyword::Function),
    ("if", Keyword::If),
    ("implements", Keyword::Reserved),
    ("import", Keyword::Unsupported),
    ("in", Keyword::In),
    ("instanceof", Keyword::InstanceOf),
    ("interface", Keyword::Reserved),
    ("let", Keyword::Let),
    ("new", Keyword::New),
    ("null", Keyword::Constant(Value::NULL)),
    ("package", Keyword::Reserved),
    ("private", Keyword::Reserved),
    ("protected", Keyword::Reserved),
    ("public", Keyword::Reserved),
    ("return", Keyword::Return),
    ("static", Keyword::Reserved),
    ("super", Keyword::Unsupported),
    ("switch", Keyword::Unsupported),
    ("this", Keyword::This),
    ("throw", Keyword::Throw),
    ("true", Keyword::Constant(Value::TRUE)),
    ("try", Keyword::Try),
    ("typeof", Keyword::Typeof),
    ("var", Keyword::Var),
    ("void", Keyword::Void),
    ("while", Keyword::While),
    ("with", Keyword::Unsupported),
    ("yield", Keyword::Unsupported),
];
/// The letters of the longest one.
const LONGEST: usize = 10;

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
    Arrow,
}

/// Every beginning of a mark is a mark too, so the longest one is found without looking ahead.
const MARKS: &[(&[u8], Mark)] = &[
    (b"{", Mark::OpenBrace),
    (b"}", Mark::CloseBrace),
    (b"(", Mark::OpenGroup),
    (b")", Mark::CloseGroup),
    (b"[", Mark::OpenIndex),
    (b"]", Mark::CloseIndex),
    (b";", Mark::Semicolon),
    (b",", Mark::Comma),
    (b".", Mark::Dot),
    (b"?", Mark::Question),
    (b":", Mark::Colon),
    (b"!", Mark::Not),
    (b"~", Mark::BitNot),
    (b"&&", Mark::And),
    (b"||", Mark::Or),
    (b"++", Mark::Count { down: false }),
    (b"--", Mark::Count { down: true }),
    (b"*", Mark::Binary(Step::Multiply)),
    (b"/", Mark::Binary(Step::Divide)),
    (b"%", Mark::Binary(Step::Remainder)),
    (b"+", Mark::Binary(Step::Add)),
    (b"-", Mark::Binary(Step::Subtract)),
    (b"<<", Mark::Binary(Step::ShiftLeft)),
    (b">>", Mark::Binary(Step::ShiftRight)),
    (b">>>", Mark::Binary(Step::ShiftRightZero)),
    (b"<", Mark::Binary(Step::Less)),
    (b"<=", Mark::Binary(Step::LessEqual)),
    (b">", Mark::Binary(Step::Greater)),
    (b">=", Mark::Binary(Step::GreaterEqual)),
    (b"==", Mark::Binary(Step::LooseEqual)),
    (b"!=", Mark::Binary(Step::LooseNotEqual)),
    (b"===", Mark::Binary(Step::Equal)),
    (b"!==", Mark::Binary(Step::NotEqual)),
    (b"&", Mark::Binary(Step::BitAnd)),
    (b"^", Mark::Binary(Step::BitXor)),
    (b"|", Mark::Binary(Step::BitOr)),
    (b"=", Mark::Assign(None)),
    (b"=>", Mark::Arrow),
    (b"*=", Mark::Assign(Some(Step::Multiply))),
    (b"/=", Mark::Assign(Some(Step::Divide))),
    (b"%=", Mark::Assign(Some(Step::Remainder))),
    (b"+=", Mark::Assign(Some(Step::Add))),
    (b"-=", Mark::Assign(Some(Step::Subtract))),
    (b"<<=", Mark::Assign(Some(Step::ShiftLeft))),
    (b">>=", Mark::Assign(Some(Step::ShiftRight))),
    (b">>>=", Mark::Assign(Some(Step::ShiftRightZero))),
    (b"&=", Mark::Assign(Some(Step::BitAnd))),
    (b"^=", Mark::Assign(Some(Step::BitXor))),
    (b"|=", Mark::Assign(Some(Step::BitOr))),
];

fn find_mark(text: &[u8]) -> Option<Mark> {
    MARKS.iter().find(|mark| mark.0 == text).map(|mark| mark.1)
}

#[derive(Clone, Copy)]
enum State {
    Between,
    Name,
    /// The byte before, which says whether a sign goes on with the number, and what there was so far.
    Number {
        before: u8,
        has: u8,
    },
    /// How long the mark is so far.
    Mark(u8),
    Text,
    Escape,
    /// After `\0`, which no digit follows.
    Zero,
    /// `\x41`, which is a byte, or `\u0041`, which is a letter, and the digits that are missing.
    Code {
        letter: bool,
        left: u8,
    },
    LineComment,
    /// Whether the byte before was a star.
    Comment {
        star: bool,
    },
}

/// What a number can have once.
const HEX: u8 = 1;
const POINT: u8 = 2;
const POWER: u8 = 4;

pub(crate) struct Lexer {
    state: State,
    /// Whether a line ended since the last token.
    pub is_new_line: bool,
    /// What a name is known by, and its first letters.
    pub hash: Hash,
    word: [u8; LONGEST],
    quote: u8,
    mark: [u8; 4],
    /// The bytes of the name, the text or the number so far.
    pub size: usize,
    code: u32,
    /// The first half of a letter that takes two `\u`.
    half: u32,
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

impl Lexer {
    pub fn new() -> Self {
        Self {
            state: State::Between,
            is_new_line: false,
            hash: Hash::EMPTY,
            word: [0; LONGEST],
            quote: 0,
            mark: [0; 4],
            size: 0,
            code: 0,
            half: 0,
        }
    }

    /// Whether the file ends inside a text or a comment.
    pub fn is_inside(&self) -> bool {
        !matches!(self.state, State::Between | State::LineComment)
    }

    fn put(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<(), Raised> {
        writer.set_draft(memory, self.size, byte)?;
        self.size += 1;
        Ok(())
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
        let half = core::mem::take(&mut self.half);
        if half != 0 && (0xdc00..0xe000).contains(&letter) {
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
        self.put(memory, writer, first | (letter >> (6 * left)) as u8)?;
        while left > 0 {
            left -= 1;
            self.put(memory, writer, 0x80 | (letter >> (6 * left)) as u8 & 0x3f)?;
        }
        Ok(())
    }

    pub fn read(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<Lexed, Raised> {
        match self.state {
            State::Between => return self.start(memory, writer, byte),
            State::Name if is_name(byte) => self.put_name(memory, writer, byte)?,
            State::Name => {
                self.state = State::Between;
                let text = self.word.get(..self.size);
                let keyword = text.and_then(|text| KEYWORDS.iter().find(|keyword| keyword.0.as_bytes() == text));
                return Ok(Lexed::Before(keyword.map_or(Token::Name, |keyword| Token::Keyword(keyword.1))));
            }
            State::Number { before, has } => {
                let starts_with_zero = self.size == 1 && before == b'0';
                let seen = match byte {
                    b'0'..=b'9' if starts_with_zero => return Err(memory.raise(Fault::Syntax)),
                    b'0'..=b'9' => Some(0),
                    b'x' | b'X' if starts_with_zero => Some(HEX),
                    _ if has & HEX != 0 => byte.is_ascii_hexdigit().then_some(0),
                    b'.' if has & (POINT | POWER) == 0 => Some(POINT),
                    b'e' | b'E' if has & POWER == 0 => Some(POWER),
                    b'+' | b'-' if before.eq_ignore_ascii_case(&b'e') => Some(0),
                    _ => None,
                };
                let Some(seen) = seen else {
                    self.state = State::Between;
                    let number = if writer.is_on { number::parse(writer.draft(memory, self.size)) } else { Some(0.0) };
                    let number = number.ok_or_else(|| memory.raise(Fault::Syntax))?;
                    return Ok(Lexed::Before(Token::Number(number)));
                };
                if self.size >= MOST_DIGITS {
                    return Err(memory.raise(Fault::TooLarge));
                }
                self.state = State::Number { before: byte, has: has | seen };
                self.put(memory, writer, byte)?;
            }
            State::Mark(length) => return self.read_mark(memory, writer, length as usize, byte),
            State::Text => match byte {
                b'\\' => self.state = State::Escape,
                _ if is_line_end(byte) => return Err(memory.raise(Fault::Syntax)),
                _ if byte == self.quote => {
                    self.state = State::Between;
                    return Ok(Lexed::Finished(Token::Text(writer.name(memory, self.size)?)));
                }
                _ => {
                    self.half = 0;
                    self.put(memory, writer, byte)?;
                }
            },
            State::Escape => {
                self.state = State::Text;
                let letter = byte == b'u';
                if letter || byte == b'x' {
                    self.code = 0;
                    self.state = State::Code { letter, left: if letter { 4 } else { 2 } };
                    return Ok(Lexed::Taken);
                }
                self.half = 0;
                let byte = match byte {
                    b'n' => b'\n',
                    b't' => b'\t',
                    b'r' => b'\r',
                    b'b' => 8,
                    b'f' => 12,
                    b'v' => 11,
                    b'\n' => return Ok(Lexed::Taken),
                    b'\r' => {
                        // The line can end with two bytes.
                        self.state = State::Escape;
                        return Ok(Lexed::Taken);
                    }
                    b'0' => {
                        self.state = State::Zero;
                        0
                    }
                    b'1'..=b'9' => return Err(memory.raise(Fault::Syntax)),
                    _ => byte,
                };
                self.put(memory, writer, byte)?;
            }
            State::Zero => {
                self.state = State::Text;
                if byte.is_ascii_digit() {
                    return Err(memory.raise(Fault::Syntax));
                }
                return self.read(memory, writer, byte);
            }
            State::Code { letter, left } => {
                self.code = self.code << 4 | (byte as char).to_digit(16).ok_or_else(|| memory.raise(Fault::Syntax))?;
                if left > 1 {
                    self.state = State::Code { letter, left: left - 1 };
                } else {
                    self.state = State::Text;
                    if letter {
                        self.put_letter(memory, writer, self.code)?;
                    } else {
                        self.put(memory, writer, self.code as u8)?;
                    }
                }
            }
            State::LineComment => {
                if is_line_end(byte) {
                    self.is_new_line = true;
                    self.state = State::Between;
                }
            }
            State::Comment { star } => {
                self.is_new_line |= is_line_end(byte);
                self.state = if star && byte == b'/' { State::Between } else { State::Comment { star: byte == b'*' } };
            }
        }
        Ok(Lexed::Taken)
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
            (b'.', b'0'..=b'9') => {
                self.put(memory, writer, b'.')?;
                self.put(memory, writer, byte)?;
                self.state = State::Number { before: byte, has: POINT };
            }
            _ => {
                if let Some(place) = self.mark.get_mut(length) {
                    *place = byte;
                    if self.mark.get(..=length).and_then(find_mark).is_some() {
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
        self.size = 0;
        match byte {
            b' ' | b'\t'..=b'\r' => {
                self.is_new_line |= is_line_end(byte);
                return Ok(Lexed::Taken);
            }
            b'"' | b'\'' => {
                self.quote = byte;
                self.half = 0;
                self.state = State::Text;
            }
            b'0'..=b'9' => {
                self.state = State::Number { before: byte, has: 0 };
                self.put(memory, writer, byte)?;
            }
            _ if is_name(byte) => {
                self.state = State::Name;
                self.hash = Hash::EMPTY;
                self.put_name(memory, writer, byte)?;
            }
            _ => {
                self.mark[0] = byte;
                self.state = State::Mark(1);
            }
        }
        Ok(Lexed::Started)
    }
}
