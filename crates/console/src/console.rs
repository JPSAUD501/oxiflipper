// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_terminal::{Key, Pressed, trim};

use crate::{
    history::History,
    page::Page,
    pairs::PAIRS,
    table::{Command, List, Packed},
};

/// A line can be this long. A signal is sent with all of its times in one.
pub const LONGEST_LINE: usize = 1024;

/// The answer to one key takes fewer than this.
const MOST_PIECES: usize = 16;
/// What the help says about one command.
const LONGEST_ROW: usize = 200;
const COLUMNS: usize = 3;
const COLUMN: usize = 30;
/// A name of the menu, with its colors and the end of its row.
const LONGEST_PIECE: usize = COLUMN + 16;
const _: () = assert!(PAIRS.longest() <= LONGEST_PIECE, "a pair is a piece");

/// A command that is within this is in every inner command line.
pub(crate) const EVERY: &str = "*";
pub(crate) const PROMPT: &str = ">: ";
pub(crate) const RED: &str = "\x1b[31m";
pub(crate) const RESET: &str = "\x1b[0m";
const BELL: &str = "\x07";
const TO_LINE_END: &str = "\x1b[0K";
const TO_SCREEN_END: &str = "\x1b[0J";

/// Something to show. The line and the menu are only read when it goes out, so neither changes before that.
#[derive(Clone, Copy)]
pub(crate) enum Piece {
    Text(&'static str),
    /// A pair at a time.
    Packed(Packed),
    /// A part of the line, or of the answer that is in its place.
    Line {
        from: usize,
        to: usize,
    },
    /// Moves the cursor.
    Move {
        by: usize,
        way: u8,
    },
    /// The names that fit, from this one on.
    Menu {
        next: usize,
    },
    Choice {
        number: usize,
        is_chosen: bool,
    },
}

/// What the word at the cursor can become.
#[derive(Clone, Copy)]
struct Menu {
    /// Where the word starts.
    start: usize,
    count: usize,
    chosen: usize,
}

/// The line that is typed, and what is still to be shown.
pub(crate) struct Console {
    all: &'static List,
    /// While a command runs, a piece of its answer is here. Empty while it is [lent](Console::lend).
    line: &'static mut [u8],
    length: usize,
    cursor: usize,
    /// It was longer than there is room for.
    is_cut: bool,
    history: History,
    /// How far back the person looks. 0 is the line that they type.
    back: usize,
    pieces: [Piece; MOST_PIECES],
    waiting: usize,
    /// How much of the first piece is out.
    said: usize,
    menu: Option<Menu>,
    /// The inner command line that is open. It is empty in the first one.
    pub within: &'static str,
}

/// How many letters a text shows, without what sets its colors.
fn columns(text: &str) -> usize {
    text.split('\x1b').enumerate().fold(0, |sum, (number, part)| {
        let color = if number == 0 { 0 } else { part.find('m').map_or(0, |end| end + 1) };
        sum + part.len() - color
    })
}

impl Console {
    pub const fn new(all: &'static List, line: &'static mut [u8; LONGEST_LINE]) -> Self {
        Self {
            all,
            line,
            length: 0,
            cursor: 0,
            is_cut: false,
            history: History::new(),
            back: 0,
            pieces: [Piece::Text(""); MOST_PIECES],
            waiting: 0,
            said: 0,
            menu: None,
            within: "",
        }
    }

    /// Everything but what was typed before.
    pub fn clear(&mut self) {
        self.forget_line();
        self.drop_output();
        self.within = "";
    }

    /// Nobody is there to read it.
    pub fn drop_output(&mut self) {
        (self.waiting, self.said) = (0, 0);
    }

    pub fn is_quiet(&self) -> bool {
        self.waiting == 0
    }

    /// Whether a letter only adds to what waits, so that a text that is pasted goes back in whole packets.
    pub fn takes_letter(&self) -> bool {
        let is_echo = matches!(self.pieces[0], Piece::Line { to, .. } if self.waiting == 1 && to == self.length);
        is_echo && self.length > 0 && self.cursor == self.length && self.menu.is_none()
    }

    pub fn text(&self) -> &str {
        str::from_utf8(&self.line[..self.length]).unwrap_or_default()
    }

    /// What stands before the first space of the line, and what is typed after it.
    pub fn name_and_rest(&self) -> (&str, &str) {
        let (name, rest) = self.text().split_once(' ').unwrap_or((self.text(), ""));
        (name, trim(rest))
    }

    pub fn say(&mut self, piece: Piece) {
        if let Some(Piece::Line { to, .. }) = self.waiting.checked_sub(1).map(|last| &mut self.pieces[last])
            && let Piece::Line { from, to: end } = piece
            && from == *to
        {
            *to = end;
        } else if self.waiting < MOST_PIECES {
            self.pieces[self.waiting] = piece;
            self.waiting += 1;
        }
    }

    pub fn say_text(&mut self, text: &'static str) {
        self.say(Piece::Text(text));
    }

    pub fn say_texts(&mut self, texts: &[&'static str]) {
        texts.iter().for_each(|text| self.say_text(text));
    }

    fn say_move(&mut self, by: usize, way: u8) {
        self.say(Piece::Move { by, way });
    }

    /// The first column is 1.
    fn say_column(&mut self, at: usize) {
        let before = columns(self.within) + PROMPT.len();
        self.say_move(before + letters(&self.line[..at]) + 1, b'G');
    }

    fn say_prompt(&mut self) {
        self.say_text(self.within);
        self.say_text(PROMPT);
    }

    pub fn prompt(&mut self) {
        self.say_text("\r\n");
        self.say_prompt();
    }

    /// What is typed after the name takes the place of the line, and this many bytes are left.
    pub fn keep_arguments(&mut self) -> usize {
        let length = self.name_and_rest().1.len();
        self.line.copy_within(self.length - length..self.length, 0);
        self.length = length;
        length
    }

    pub fn lend(&mut self) -> &'static mut [u8] {
        core::mem::take(&mut self.line)
    }

    pub fn is_lent(&self) -> bool {
        self.line.is_empty()
    }

    pub fn give_back(&mut self, line: &'static mut [u8]) {
        self.line = line;
    }

    /// A piece of an answer takes the place of the line.
    pub fn page(&mut self) -> Page<'_> {
        Page::new(self.line)
    }

    pub fn say_page(&mut self, length: usize) {
        self.say(Piece::Line { from: 0, to: length });
    }

    /// The next bytes to send.
    pub fn take(&mut self, room: &mut [u8]) -> usize {
        let mut filled = 0;
        while self.waiting > 0 && filled < room.len() {
            let mut scratch = [0; LONGEST_PIECE];
            let bytes = self.render(&mut scratch);
            let count = (bytes.len() - self.said).min(room.len() - filled);
            room[filled..][..count].copy_from_slice(&bytes[self.said..][..count]);
            let is_whole = self.said + count == bytes.len();
            filled += count;
            self.said += count;
            if !is_whole {
                break;
            }
            self.said = 0;
            match self.pieces[0] {
                Piece::Menu { next } if self.menu.is_some_and(|menu| next + 1 < menu.count) => {
                    self.pieces[0] = Piece::Menu { next: next + 1 };
                }
                Piece::Packed(Packed([_, rest @ ..])) if !rest.is_empty() => {
                    self.pieces[0] = Piece::Packed(Packed(rest));
                }
                _ => {
                    self.waiting -= 1;
                    self.pieces.copy_within(1..=self.waiting, 0);
                }
            }
        }
        filled
    }

    fn render<'a>(&'a self, scratch: &'a mut [u8; LONGEST_PIECE]) -> &'a [u8] {
        let mut page = Page::new(scratch);
        match self.pieces[0] {
            Piece::Text(text) => return text.as_bytes(),
            Piece::Packed(Packed(text)) => {
                page.packed(Packed(text.get(..1).unwrap_or_default()));
            }
            Piece::Line { from, to } => return &self.line[from..to],
            Piece::Move { by, way } => {
                page.text("\x1b[").number(by as u64).raw(&[way]);
            }
            Piece::Menu { next } => {
                if let Some(menu) = self.menu {
                    self.name(next, next == menu.chosen, &mut page);
                }
                if next % COLUMNS == COLUMNS - 1 {
                    page.text("\r\n");
                }
            }
            Piece::Choice { number, is_chosen } => self.name(number, is_chosen, &mut page),
        }
        let length = page.len();
        &scratch[..length]
    }

    fn name(&self, number: usize, is_chosen: bool, page: &mut Page<'_>) {
        let name = self.choice(number).unwrap_or_default();
        page.text(if is_chosen { "\x1b[7m" } else { "" });
        page.padded(name, COLUMN);
        page.text(if is_chosen { RESET } else { "" });
    }

    /// One of the words that the one before the cursor can become: a command, or what goes first after it.
    fn choice(&self, number: usize) -> Option<&'static str> {
        let before = str::from_utf8(&self.line[..self.cursor]).unwrap_or_default().trim_start_matches(' ');
        match before.split_once(' ') {
            None => {
                let mut last = "";
                for _ in 0..=number {
                    last = self
                        .all
                        .after(last, &|command| self.has(command) && command.name().starts_with(before))?
                        .name();
                }
                Some(last)
            }
            Some((name, rest)) => {
                let command = self.find(name)?;
                let word = rest.trim_start_matches(' ');
                let is_it = |choice: &&str| !choice.is_empty() && choice.starts_with(word);
                command.words().split('\n').filter(is_it).nth(number)
            }
        }
    }

    /// Whether a command is of the command line that is open.
    fn has(&self, command: Command) -> bool {
        let within = command.within();
        within == self.within || within == EVERY && !self.within.is_empty()
    }

    pub fn find(&self, name: &str) -> Option<Command> {
        self.all.after("", &|command| command.name() == name && self.has(command))
    }

    /// The name that is closest to one that is no command.
    fn similar(&self, name: &str) -> Option<&'static str> {
        let mut best = None;
        let mut closest = name.len().div_ceil(2) + 1;
        let mut last = "";
        while let Some(command) = self.all.after(last, &|command| self.has(command)) {
            last = command.name();
            let distance = distance(name.as_bytes(), last.as_bytes());
            if distance < closest {
                (best, closest) = (Some(last), distance);
            }
        }
        best
    }

    pub fn say_unknown(&mut self) {
        let name = self.text().split(' ').next().unwrap_or_default();
        let (end, similar) = (name.len(), self.similar(name));
        self.say_text(RED);
        self.say_text("could not find command `");
        self.say(Piece::Line { from: 0, to: end });
        match similar {
            None => self.say_text("`, try `help`"),
            Some(name) => {
                self.say_text("`, did you mean `");
                self.say_text(name);
                self.say_text("`? Use `help` to list all available commands");
            }
        }
        self.say_text(RESET);
    }

    /// `left` bytes at the end of the line are what the command does not take.
    pub fn say_usage(&mut self, name: &'static str, usage: &'static str, left: usize) {
        self.say_text(name);
        self.say_text(": illegal option -- ");
        self.say(Piece::Line { from: self.length - left.min(self.length), to: self.length });
        self.say_text("\r\nusage: ");
        self.say_text(name);
        self.say_text(" ");
        self.say_text(usage);
    }

    /// Writes the commands that fit, and gives the last of them.
    pub fn help(&mut self, mut last: &'static str) -> (usize, Option<&'static str>) {
        const WIDTH: usize = 18;
        let mut length = 0;
        let mut is_first = last.is_empty();
        loop {
            let command = self.all.after(last, &|command| self.has(command));
            let mut page = Page::new(&mut self.line[length..]);
            if core::mem::take(&mut is_first) {
                page.text("Available commands:\r\n");
            }
            if let Some(command) = command {
                page.text("\x1b[32m").padded(command.name(), WIDTH).text(RESET).packed(command.about()).text("\r\n");
            }
            let Some(command) = command else {
                page.text("`help <command>` says more about one of them");
                return (length + page.len(), None);
            };
            length += page.len();
            last = command.name();
            if self.line.len() - length < LONGEST_ROW {
                return (length, Some(last));
            }
        }
    }

    /// The line is done with. What it says stays readable until the next key.
    pub fn forget_line(&mut self) {
        (self.length, self.cursor, self.is_cut) = (0, 0, false);
        self.menu = None;
        if core::mem::take(&mut self.back) > 0 {
            self.history.remove_first();
        }
    }

    /// True when there is a line to run.
    pub fn key(&mut self, Pressed { key, held }: Pressed) -> bool {
        // With Alt these mean something else in other command lines, and nothing here.
        let is_typed = matches!(key, Key::Letter(_) | Key::Enter | Key::Tab | Key::Backspace);
        let key = if is_typed && held.alt || key == Key::Tab && held.shift { Key::Unknown } else { key };
        if let Some(menu) = self.menu {
            match key {
                Key::Enter => {
                    self.choose(menu);
                    self.close_menu();
                    return false;
                }
                Key::Escape => {
                    self.close_menu();
                    return false;
                }
                Key::Up | Key::Down | Key::Left | Key::Right | Key::Tab if !held.ctrl => {
                    self.walk_menu(menu, key);
                    return false;
                }
                _ => self.close_menu(),
            }
        }
        match key {
            Key::Letter('c') if held.ctrl => {
                self.forget_line();
                self.say_text("^C");
                self.prompt();
            }
            Key::Letter('l') if held.ctrl => {
                self.say_text("\x1b[2J\x1b[3J\x1b[1;1H");
                self.say_prompt();
                self.say(Piece::Line { from: 0, to: self.length });
                self.say_column(self.cursor);
            }
            // Many terminals send this for Ctrl+Backspace.
            Key::Letter('w') if held.ctrl => {
                self.remove(self.word_start(), self.cursor);
                self.say_column(self.cursor);
                self.say(Piece::Line { from: self.cursor, to: self.length });
                self.say_text(TO_LINE_END);
                self.say_column(self.cursor);
            }
            Key::Letter(_) if held.ctrl => {}
            Key::Letter(letter) => self.insert(letter),
            Key::Enter => return self.enter(),
            Key::Up => self.look_back(self.back + 1),
            Key::Down if self.back > 0 => self.look_back(self.back - 1),
            Key::Left if held.ctrl => {
                self.cursor = self.word_start();
                self.say_column(self.cursor);
            }
            Key::Right if held.ctrl => {
                self.cursor = self.word_end();
                self.say_column(self.cursor);
            }
            Key::Left if self.cursor > 0 => {
                self.cursor = self.before();
                self.say_move(1, b'D');
            }
            Key::Right if self.cursor < self.length => {
                self.cursor = self.behind();
                self.say_move(1, b'C');
            }
            Key::Home => {
                self.cursor = 0;
                self.say_column(0);
            }
            Key::End => {
                self.cursor = self.length;
                self.say_column(self.length);
            }
            Key::Backspace if self.cursor > 0 => {
                self.remove(self.before(), self.cursor);
                self.say_move(1, b'D');
                self.say_rest();
            }
            Key::Delete if self.cursor < self.length => {
                self.remove(self.cursor, self.behind());
                self.say_rest();
            }
            Key::Backspace | Key::Delete => self.say_text(BELL),
            Key::Tab => self.open_menu(),
            Key::Down | Key::Left | Key::Right | Key::Escape => {}
            Key::Insert | Key::PageUp | Key::PageDown | Key::Function(_) | Key::Unknown => {}
        }
        false
    }

    /// What is after the cursor changed.
    fn say_rest(&mut self) {
        self.say(Piece::Line { from: self.cursor, to: self.length });
        self.say_text(TO_LINE_END);
        if self.cursor < self.length {
            self.say_move(letters(&self.line[self.cursor..self.length]), b'D');
        }
    }

    fn insert(&mut self, letter: char) {
        let size = letter.len_utf8();
        if self.length + size > LONGEST_LINE {
            self.is_cut = true;
            self.say_text(BELL);
            return;
        }
        self.edit();
        let from = self.cursor;
        let is_inside = from < self.length;
        self.line.copy_within(from..self.length, from + size);
        letter.encode_utf8(&mut self.line[from..]);
        self.length += size;
        self.cursor += size;
        if is_inside {
            self.say_text("\x1b[4h");
        }
        self.say(Piece::Line { from, to: self.cursor });
        if is_inside {
            self.say_text("\x1b[4l");
        }
    }

    fn remove(&mut self, from: usize, to: usize) {
        self.edit();
        // Who takes something away sees where the line ends.
        self.is_cut &= from == to;
        self.line.copy_within(to..self.length, from);
        self.length -= to - from;
        self.cursor = from;
    }

    /// An older line that is changed becomes the one that is typed.
    fn edit(&mut self) {
        if core::mem::take(&mut self.back) > 0 {
            self.history.remove_first();
        }
    }

    fn enter(&mut self) -> bool {
        if self.is_cut {
            self.forget_line();
            self.say_text("\r\n\x1b[31mthis line is longer than 1024 bytes, so nothing was done\x1b[0m");
            self.prompt();
            return false;
        }
        let line = str::from_utf8(&self.line[..self.length]).unwrap_or_default();
        let from = line.len() - line.trim_start_matches([' ', '\t', '\r', '\n']).len();
        let length = trim(line).len();
        self.line.copy_within(from..from + length, 0);
        self.forget_line();
        if length == 0 {
            self.prompt();
            return false;
        }
        self.length = length;
        self.history.add(&self.line[..length]);
        self.say_text("\r\n");
        true
    }

    fn look_back(&mut self, to: usize) {
        if self.back == 0 && (self.history.get(0).is_none() || !self.history.put(&self.line[..self.length])) {
            return;
        }
        let Some(line) = self.history.get(to) else {
            if self.back == 0 {
                self.history.remove_first();
            }
            return;
        };
        self.length = line.len();
        self.line[..self.length].copy_from_slice(line);
        self.cursor = self.length;
        self.back = to;
        if to == 0 {
            self.history.remove_first();
        }
        self.say_move(1, b'G');
        self.say_prompt();
        self.say(Piece::Line { from: 0, to: self.length });
        self.say_text(TO_LINE_END);
    }

    /// Where the letter before the cursor starts.
    fn before(&self) -> usize {
        let starts = |at: &usize| self.line[*at] & 0xC0 != 0x80;
        (0..self.cursor).rev().find(starts).unwrap_or(0)
    }

    /// Where the letter after the one at the cursor starts.
    fn behind(&self) -> usize {
        let starts = |at: &usize| self.line[*at] & 0xC0 != 0x80;
        (self.cursor + 1..self.length).find(starts).unwrap_or(self.length)
    }

    fn word_start(&self) -> usize {
        let before = &self.line[..self.cursor];
        let Some(last) = before.last() else { return 0 };
        before.iter().rposition(|byte| kind(*byte) != kind(*last)).map_or(0, |at| at + 1)
    }

    fn word_end(&self) -> usize {
        let rest = &self.line[self.cursor..self.length];
        let Some(first) = rest.first() else { return self.length };
        rest.iter().position(|byte| kind(*byte) != kind(*first)).map_or(self.length, |at| self.cursor + at)
    }

    fn open_menu(&mut self) {
        let start = self.line[..self.cursor].iter().rposition(|byte| *byte == b' ').map_or(0, |at| at + 1);
        let mut count = 0;
        while self.choice(count).is_some() {
            count += 1;
        }
        let menu = Menu { start, count, chosen: 0 };
        if count == 1 {
            self.choose(menu);
            return;
        }
        self.menu = Some(menu);
        self.say_text("\n\r");
        if count == 0 {
            self.say_text("\x1b[31mno completions\x1b[0m");
        } else {
            self.say(Piece::Menu { next: 0 });
        }
        self.say_text(TO_SCREEN_END);
        self.say_move(count / COLUMNS + 1, b'A');
        self.say_column(self.cursor);
    }

    fn close_menu(&mut self) {
        self.menu = None;
        self.say_column(self.length);
        self.say_text(TO_SCREEN_END);
        self.say_column(self.cursor);
    }

    /// Puts the chosen word in the place of the one that is there.
    fn choose(&mut self, menu: Menu) {
        let Some(word) = self.choice(menu.chosen) else { return };
        let length = self.length - (self.cursor - menu.start) + word.len();
        if length > LONGEST_LINE {
            self.say_text(BELL);
            return;
        }
        self.edit();
        self.line.copy_within(self.cursor..self.length, menu.start + word.len());
        self.cursor = menu.start + word.len();
        self.line[menu.start..self.cursor].copy_from_slice(word.as_bytes());
        self.length = length;
        self.say_column(0);
        self.say(Piece::Line { from: 0, to: self.length });
        self.say_text(TO_LINE_END);
        if self.cursor < self.length {
            self.say_column(self.cursor);
        }
    }

    fn walk_menu(&mut self, menu: Menu, key: Key) {
        let Menu { count, chosen, .. } = menu;
        if count == 0 {
            return;
        }
        let (row, column) = (chosen / COLUMNS, chosen % COLUMNS);
        let columns = count.min(COLUMNS);
        let rows = |column: usize| (count - column).div_ceil(COLUMNS);
        let to = match key {
            Key::Left => (chosen + count - 1) % count,
            Key::Up if row > 0 => chosen - COLUMNS,
            Key::Up => {
                let column = (column + columns - 1) % columns;
                (rows(column) - 1) * COLUMNS + column
            }
            Key::Down if row + 1 < rows(column) => chosen + COLUMNS,
            Key::Down => (column + 1) % columns,
            _ => (chosen + 1) % count,
        };
        if to == chosen {
            return;
        }
        self.menu = Some(Menu { chosen: to, ..menu });
        self.say_text("\n\r");
        self.say_choice(chosen, false);
        if row > 0 {
            self.say_move(row, b'A');
        }
        self.say_move(1, b'G');
        self.say_choice(to, true);
        self.say_move(to / COLUMNS + 1, b'A');
        self.say_column(self.cursor);
    }

    fn say_choice(&mut self, number: usize, is_chosen: bool) {
        if number >= COLUMNS {
            self.say_move(number / COLUMNS, b'B');
        }
        self.say_move(number % COLUMNS * COLUMN + 1, b'G');
        self.say(Piece::Choice { number, is_chosen });
    }
}

fn letters(text: &[u8]) -> usize {
    text.iter().filter(|byte| **byte & 0xC0 != 0x80).count()
}

#[derive(PartialEq)]
enum Kind {
    Word,
    Space,
    Other,
}

fn kind(byte: u8) -> Kind {
    match byte {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | 0x80.. => Kind::Word,
        b' ' => Kind::Space,
        _ => Kind::Other,
    }
}

/// How many letters are different, each at its own place.
fn distance(one: &[u8], other: &[u8]) -> usize {
    one.iter().zip(other).filter(|(one, other)| one != other).count() + one.len().abs_diff(other.len())
}
