// SPDX-License-Identifier: GPL-3.0-only

//! Cuts a file into names, texts, numbers and marks, one byte at a time, so that a file never has to be in memory.

use crate::code::{Step, Writer};
use crate::fault::{Fault, Raised};
use crate::memory::Memory;
use crate::number;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Token {
    End,
    Name(u16),
    Text(u16),
    Number(f64),
    Keyword(Keyword),
    Mark(Mark),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Keyword {
    Break,
    Continue,
    Else,
    For,
    Function,
    If,
    In,
    Let,
    Return,
    This,
    Typeof,
    Void,
    While,
    /// What scripts for the Flipper do not have.
    Unsupported,
}

const KEYWORDS: &[(&str, Keyword)] = &[
    ("break", Keyword::Break),
    ("case", Keyword::Unsupported),
    ("catch", Keyword::Unsupported),
    ("const", Keyword::Let),
    ("continue", Keyword::Continue),
    ("debugger", Keyword::Unsupported),
    ("default", Keyword::Unsupported),
    ("delete", Keyword::Unsupported),
    ("do", Keyword::Unsupported),
    ("else", Keyword::Else),
    ("finally", Keyword::Unsupported),
    ("for", Keyword::For),
    ("function", Keyword::Function),
    ("if", Keyword::If),
    ("in", Keyword::In),
    ("instanceof", Keyword::Unsupported),
    ("let", Keyword::Let),
    ("new", Keyword::Unsupported),
    ("return", Keyword::Return),
    ("switch", Keyword::Unsupported),
    ("this", Keyword::This),
    ("throw", Keyword::Unsupported),
    ("try", Keyword::Unsupported),
    ("typeof", Keyword::Typeof),
    ("var", Keyword::Let),
    ("void", Keyword::Void),
    ("while", Keyword::While),
    ("with", Keyword::Unsupported),
];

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
    /// The byte before, which says whether a sign goes on with the number.
    Number {
        before: u8,
    },
    /// How long the mark is so far.
    Mark(u8),
    Text,
    Escape,
    /// After `\c`, which makes a control character of the letter that follows.
    Control,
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

pub(crate) struct Lexer {
    state: State,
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

fn is_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

impl Lexer {
    pub fn new() -> Self {
        Self { state: State::Between, quote: 0, mark: [0; 4], size: 0, code: 0, half: 0 }
    }

    /// Whether the file ends inside a text.
    pub fn is_in_text(&self) -> bool {
        matches!(self.state, State::Text | State::Escape | State::Control | State::Code { .. })
    }

    fn put(&mut self, memory: &mut Memory, writer: &mut Writer, byte: u8) -> Result<(), Raised> {
        writer.set_draft(memory, self.size, byte)?;
        self.size += 1;
        Ok(())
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
            State::Name if is_name(byte) => self.put(memory, writer, byte)?,
            State::Name => {
                self.state = State::Between;
                let text = writer.draft(memory, self.size);
                let keyword = KEYWORDS.iter().find(|keyword| keyword.0.as_bytes() == text);
                return Ok(Lexed::Before(match keyword {
                    Some(keyword) => Token::Keyword(keyword.1),
                    None => Token::Name(writer.name(memory, self.size)?),
                }));
            }
            State::Number { before } => {
                let text = writer.draft(memory, self.size);
                let is_hex = matches!(text, [b'0', b'x' | b'X', ..]);
                let has = |wanted: u8| text.iter().any(|byte| byte.eq_ignore_ascii_case(&wanted));
                let goes_on = match byte {
                    b'0'..=b'9' => true,
                    b'x' | b'X' => text == b"0",
                    _ if is_hex => byte.is_ascii_hexdigit(),
                    b'.' => !has(b'.') && !has(b'e'),
                    b'e' | b'E' => !has(b'e'),
                    b'+' | b'-' => before.eq_ignore_ascii_case(&b'e'),
                    _ => false,
                };
                if !goes_on {
                    self.state = State::Between;
                    let number = number::parse(text).ok_or_else(|| memory.raise(Fault::Syntax))?;
                    return Ok(Lexed::Before(Token::Number(number)));
                }
                if self.size >= MOST_DIGITS {
                    return Err(memory.raise(Fault::TooLarge));
                }
                self.state = State::Number { before: byte };
                self.put(memory, writer, byte)?;
            }
            State::Mark(length) => return self.read_mark(memory, writer, length as usize, byte),
            State::Text => match byte {
                b'\\' => self.state = State::Escape,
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
                    b'\\' | b'\'' | b'"' | b'\n' => byte,
                    b'c' => {
                        self.state = State::Control;
                        return Ok(Lexed::Taken);
                    }
                    // An escape that means nothing keeps its backslash, as in `\d` or `\/`.
                    _ => {
                        self.put(memory, writer, b'\\')?;
                        byte
                    }
                };
                self.put(memory, writer, byte)?;
            }
            State::Control => {
                self.state = State::Text;
                if !byte.is_ascii_alphabetic() {
                    self.put(memory, writer, b'\\')?;
                    self.put(memory, writer, b'c')?;
                    return self.read(memory, writer, byte);
                }
                self.put(memory, writer, byte & 0x1f)?;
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
                if byte == b'\n' {
                    self.state = State::Between;
                }
            }
            State::Comment { star } => {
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
                self.state = State::Number { before: byte };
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
            b' ' | b'\t'..=b'\r' => return Ok(Lexed::Taken),
            b'"' | b'\'' => {
                self.quote = byte;
                self.half = 0;
                self.state = State::Text;
            }
            b'0'..=b'9' => {
                self.state = State::Number { before: byte };
                self.put(memory, writer, byte)?;
            }
            _ if is_name(byte) => {
                self.state = State::Name;
                self.put(memory, writer, byte)?;
            }
            _ => {
                self.mark[0] = byte;
                self.state = State::Mark(1);
            }
        }
        Ok(Lexed::Started)
    }
}
