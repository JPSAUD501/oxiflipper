// SPDX-License-Identifier: GPL-3.0-only

//! Reads a file twice, and turns it into code.
//!
//! The first time finds out which names there are and who uses them. The second time writes the code, where every name is a
//! place already. Both go the same way through the same [`Parser`], and the first one writes nothing.
//!
//! The file comes from the host in pages, by their place. Neither the page nor what the reader keeps is in the block of the
//! script: only the code is. While a file is read, the script is put down and its block is with the reader, which knows
//! nothing of the machine. So the two do not have to be in the memory of the device at the same time.

use crate::code::FILE_NAME;
use crate::door::Object;
use crate::fault::{Fault, Raised};
use crate::language::Grammar;
use crate::lexer::{Lexed, Lexer, Token};
use crate::machine::STEP;
use crate::memory::{Memory, Root, UNIT_HEAD, UnitWord};
use crate::names::{NONE, Tables};
use crate::parser::{Parser, Start};
use crate::state::Words;
use crate::value::{Spot, Value};

/// The most bytes of a file that a reader takes at a time.
pub const PAGE: usize = 512;
const PAGE_WORDS: usize = PAGE / 4;

/// What [`File::read`] came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reading {
    /// The steps are used up.
    Paused,
    /// It wants the bytes of the file from this place on: [`File::give`].
    Page(u32),
    /// The file is read, and can [start](crate::Script::start) once the block is [back](File::close) with its script.
    Done,
}

/// The bytes of the file that an error shows.
const NEAR: usize = 10;

/// What was wrong with a file, and where.
#[derive(Clone, Copy)]
pub(crate) struct Wrong {
    pub fault: Option<Fault>,
    pub line: u32,
    near: [u8; NEAR],
    length: u8,
    pub unit: u8,
}

impl Default for Wrong {
    fn default() -> Self {
        Self { fault: None, line: 1, near: [0; NEAR], length: 0, unit: u8::MAX }
    }
}

impl Wrong {
    /// What was wrong with the file that was read last, if anything was.
    pub fn read(memory: &Memory) -> Option<Self> {
        let mut wrong = Self::default();
        wrong.carry(&mut Words::new(&mut memory.wrong_words(), false));
        wrong.fault.is_some().then_some(wrong)
    }

    pub fn near(&self) -> &[u8] {
        self.near.get(..self.length as usize).unwrap_or_default()
    }

    /// The same, where it is in the memory.
    pub fn near_in<'m>(&self, memory: &'m Memory) -> &'m [u8] {
        memory.wrong_bytes(2).get(..self.length as usize).unwrap_or_default()
    }

    pub fn carry(&mut self, words: &mut Words) {
        let mut fault = self.fault.map_or(0, Fault::pack);
        words.word(&mut fault);
        self.fault = Fault::unpack(fault);
        words.word(&mut self.line);
        let mut bytes = [0; NEAR + 2];
        bytes[..NEAR].copy_from_slice(&self.near);
        (bytes[NEAR], bytes[NEAR + 1]) = (self.length, self.unit);
        for four in bytes.as_chunks_mut().0 {
            words.bytes(four);
        }
        self.near.copy_from_slice(&bytes[..NEAR]);
        (self.length, self.unit) = (bytes[NEAR], bytes[NEAR + 1]);
    }
}

/// A file on its way into a script that was [put down](crate::Script::pause).
///
/// The reader works in a scratch, which has room for a page and for what is to be known about the names of the file: 4 KB
/// are enough for most, and a file of 98 KB with 1,000 names takes 16. It is free again when the file is closed.
pub struct File<'m, 'r, G> {
    memory: Memory<'m>,
    /// Or why there is none.
    reader: Result<Reader<'r, G>, Fault>,
}

impl<'m, 'r, G: Grammar> File<'m, 'r, G> {
    /// Starts to read a file, whose name is for errors. The script has to be [ready](crate::Script::ready_to_read) for it.
    /// There is nothing if the block has no script that was put down, or one in the middle of a step.
    ///
    /// The names at the top of the file are for every file. With an object they go there, and are looked for there first.
    pub fn open(block: &'m mut [u8], name: &[u8], scratch: &'r mut [u8], names: Option<Object>) -> Option<Self> {
        let mut memory = Memory::take_up(block)?;
        if !memory.task.is_at_rest() || !memory.collection.is_over() {
            memory.put_down();
            return None;
        }
        memory.begin_whole();
        let reader = Self::start(&mut memory, name, scratch, names).map_err(|Raised| memory.fault());
        memory.task.end();
        Some(Self { memory, reader })
    }

    fn start(
        memory: &mut Memory,
        name: &[u8],
        scratch: &'r mut [u8],
        names: Option<Object>,
    ) -> Result<Reader<'r, G>, Raised> {
        if names.is_some_and(|names| names.0.as_block().is_none()) {
            return Err(memory.raise(Fault::NotWritable));
        }
        let unit = memory.add_unit(UNIT_HEAD)?;
        memory.set_root(Root::File, Value::text(Spot { unit, at: FILE_NAME }));
        if let Some(Object(names)) = names {
            memory.set_unit_word(unit, UnitWord::Names, names);
        }
        Reader::new(memory, unit, scratch, name, names.is_some())
    }

    /// The code is of the library, whose lines nobody sees.
    pub(crate) fn leave_out_lines(&mut self) {
        if let Ok(reader) = &mut self.reader {
            reader.parser.writer.leave_out_lines();
        }
    }

    /// Reads for about as long as [`Script::run`](crate::Script::run) takes for so many steps, or up to where the reader
    /// needs more of the file. What is wrong with the file is told when it [starts](crate::Script::start).
    pub fn read(&mut self, steps: u32) -> Reading {
        match &mut self.reader {
            Ok(reader) => reader.read(&mut self.memory, steps),
            Err(_) => Reading::Done,
        }
    }

    /// The bytes that [`Reading::Page`] asked for, up to [`PAGE`] of them, and none at the end of the file.
    pub fn give(&mut self, bytes: &[u8]) {
        if let Ok(reader) = &mut self.reader {
            reader.give(bytes);
        }
    }

    /// Gives the block back, for its script to [go on](crate::Script::resume). A file that was not read to its end does not
    /// run.
    pub fn close(mut self) -> &'m mut [u8] {
        let mut wrong = match self.reader {
            Ok(reader) => reader.result().err().unwrap_or_default(),
            Err(fault) => Wrong { fault: Some(fault), ..Wrong::default() },
        };
        wrong.carry(&mut self.memory.wrong(true));
        self.memory.put_down()
    }
}

/// How far the end of the file is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Ahead,
    /// The last token has to end.
    Reached,
    /// The parser has to hear of it.
    Told,
}

/// What a byte does in the measure of [`Memory::add_work`].
const BYTE: u32 = 3;

/// It works in the memory that it is given.
pub(crate) struct Reader<'r, G> {
    page: &'r mut [[u8; 4]],
    /// Where the page starts in the file, and how long it is.
    start: u32,
    length: usize,
    /// The next byte of the file.
    at: u32,
    end: End,
    /// The length of the file, when it was read once.
    whole: Option<u32>,
    lexer: Lexer,
    parser: Parser<'r, G>,
    /// A token that the parser is not done with, and where it started.
    token: Option<Token>,
    started: u32,
    line: u32,
    wrong: Wrong,
    is_done: bool,
    unit: u8,
}

impl<'r, G: Grammar> Reader<'r, G> {
    /// Starts a file in the unit that the memory has in use.
    pub(crate) fn new(
        memory: &mut Memory,
        unit: u8,
        scratch: &'r mut [u8],
        file: &[u8],
        is_apart: bool,
    ) -> Result<Self, Raised> {
        let (words, _) = scratch.as_chunks_mut();
        let Some((page, tables)) = words.split_at_mut_checked(PAGE_WORDS) else {
            return Err(memory.raise(Fault::TooLarge));
        };
        Ok(Self {
            page,
            start: 0,
            length: 0,
            at: 0,
            end: End::Ahead,
            whole: None,
            lexer: Lexer::new(true),
            parser: Parser::new(memory, Tables::new(tables), file, is_apart)?,
            token: None,
            started: 0,
            line: 1,
            wrong: Wrong { unit, ..Wrong::default() },
            is_done: false,
            unit,
        })
    }

    pub fn give(&mut self, bytes: &[u8]) {
        let bytes = bytes.get(..PAGE).unwrap_or(bytes);
        if let Some(place) = self.page.as_flattened_mut().get_mut(..bytes.len()) {
            place.copy_from_slice(bytes);
        }
        self.start = self.at;
        self.length = bytes.len();
        if bytes.is_empty() && self.end == End::Ahead {
            self.end = End::Reached;
        }
    }

    /// Whether the file can run.
    pub(crate) fn result(&self) -> Result<(), Wrong> {
        match (self.wrong.fault, self.is_done) {
            (None, true) => Ok(()),
            (Some(_), _) => Err(self.wrong),
            // Whoever has it did not read it to its end.
            _ => Err(Wrong { fault: Some(Fault::Changed), ..self.wrong }),
        }
    }

    /// Reads for as long as so many steps take.
    pub(crate) fn read(&mut self, memory: &mut Memory, steps: u32) -> Reading {
        memory.use_unit(self.unit);
        let mut left = steps.saturating_mul(STEP);
        while !self.is_done {
            if left == 0 {
                return Reading::Paused;
            }
            memory.begin();
            self.parser.tables.work = 0;
            let byte = (self.at - self.start < self.length as u32)
                .then(|| self.page.as_flattened().get((self.at - self.start) as usize).copied().unwrap_or(0));
            if byte.is_none() && self.end == End::Ahead && self.wants_byte() {
                return Reading::Page(self.at);
            }
            if self.wrong.fault.is_some() {
                self.read_near(byte);
            } else if let Err(Raised) = self.advance(memory, byte) {
                let fault = memory.fault();
                // What makes no sense as a type can still be something else.
                if fault != Fault::Syntax || !self.parser.end_attempt(false) {
                    self.wrong.fault = Some(fault);
                }
                self.take_back();
            }
            left =
                left.saturating_sub(BYTE.saturating_add(memory.work()).saturating_add(self.parser.tables.work as u32));
        }
        Reading::Done
    }

    /// How long the code is, and what the last thing did that was read.
    #[cfg(test)]
    pub(crate) fn length(&self) -> usize {
        self.parser.writer.here() as usize
    }

    #[cfg(test)]
    pub(crate) fn work(&self, memory: &Memory) -> u32 {
        memory.work() + self.parser.tables.work as u32
    }

    fn wants_byte(&self) -> bool {
        self.wrong.fault.is_some() || !self.parser.is_busy() && self.token.is_none() && !self.lexer.is_again()
    }

    /// Goes on up to what an error shows. What is about a word shows that, and nothing after it.
    fn read_near(&mut self, byte: Option<u8>) {
        let is_word = matches!(self.wrong.fault, Some(Fault::Unsupported(_) | Fault::Twice));
        match byte {
            Some(byte) if !is_word && (self.wrong.length as usize) < NEAR => {
                self.put_near(byte);
                self.at += 1;
            }
            _ => self.is_done = true,
        }
    }

    fn put_near(&mut self, byte: u8) {
        if let Some(place) = self.wrong.near.get_mut(self.wrong.length as usize) {
            *place = byte;
            self.wrong.length += 1;
        }
    }

    fn advance(&mut self, memory: &mut Memory, byte: Option<u8>) -> Result<(), Raised> {
        if self.parser.is_busy() {
            return self.parser.go_on(memory);
        }
        if let Some(token) = self.token {
            if self.parser.take(memory, token)? {
                self.token = None;
                self.parser.writer.waiting = 0;
            }
            self.take_back();
            return Ok(());
        }
        if self.lexer.is_again() {
            if let Some(token) = self.lexer.read_again(memory, &mut self.parser.writer)? {
                self.end_token(token);
            }
            return Ok(());
        }
        match (byte, self.end) {
            (Some(byte), _) => {
                if self.read_byte(memory, byte)? {
                    self.at += 1;
                    self.line += (byte == b'\n') as u32;
                }
                Ok(())
            }
            (None, End::Told) => self.end_read(memory),
            (None, _) => {
                if self.read_byte(memory, b'\n')? {
                    if self.lexer.is_inside() {
                        return Err(memory.raise(Fault::Syntax));
                    }
                    self.start_token();
                    self.end_token(Token::End);
                    self.end = End::Told;
                }
                Ok(())
            }
        }
    }

    /// Reads on from the start of an earlier token, if the parser wants that.
    fn take_back(&mut self) {
        let Some(spot) = self.parser.back.take() else { return };
        (self.at, self.line, self.end, self.token) = (spot.at, spot.line, End::Ahead, None);
        self.parser.writer.waiting = 0;
        self.lexer = Lexer::new(false);
        self.lexer.is_new_line = spot.is_new_line;
        if self.at < self.start || self.at >= self.start + self.length as u32 {
            (self.start, self.length) = (self.at, 0);
        }
    }

    /// Reads a byte, and says whether it is used up. If it is not, it is read again after the token that it ends.
    fn read_byte(&mut self, memory: &mut Memory, byte: u8) -> Result<bool, Raised> {
        if self.lexer.is_between() {
            self.lexer.want = self.parser.want();
        }
        let lexed = self.lexer.read(memory, &mut self.parser.writer, byte);
        match lexed {
            Ok(Lexed::Before(token)) => {
                self.end_token(token);
                return Ok(false);
            }
            Ok(Lexed::Started) => self.start_token(),
            Ok(Lexed::Finished(token)) => self.end_token(token),
            Ok(Lexed::Taken) | Err(Raised) => {}
        }
        if self.end == End::Ahead {
            self.put_near(byte);
        }
        if lexed.is_err() {
            self.at += 1;
        }
        lexed.map(|_| true)
    }

    /// A token starts, or a comment.
    fn start_token(&mut self) {
        self.wrong.length = 0;
        self.wrong.line = self.line;
        self.started = self.at;
    }

    fn end_token(&mut self, token: Token) {
        self.token = Some(token);
        let size = self.lexer.size;
        if matches!(token, Token::Name(_) | Token::Private | Token::Keyword(_)) {
            self.parser.writer.waiting = size;
        }
        let is_new_line = core::mem::take(&mut self.lexer.is_new_line);
        self.parser.start_token(Start { at: self.started, line: self.wrong.line, is_new_line }, self.lexer.hash, size);
    }

    /// The file was read to its end, once or twice.
    fn end_read(&mut self, memory: &mut Memory) -> Result<(), Raised> {
        if self.parser.tables.scope != NONE {
            return Err(memory.raise(Fault::Changed));
        }
        match self.whole {
            None => {
                self.whole = Some(self.at);
                (self.at, self.line, self.end) = (0, 1, End::Ahead);
                (self.start, self.length) = (0, 0);
                self.lexer = Lexer::new(true);
                self.start_token();
                self.parser.start_writing(memory)?;
            }
            Some(whole) if whole != self.at => return Err(memory.raise(Fault::Changed)),
            Some(_) => {
                self.parser.finish(memory)?;
                self.is_done = true;
            }
        }
        Ok(())
    }
}
