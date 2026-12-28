// SPDX-License-Identifier: GPL-3.0-only

//! The two lists, and the files of Momentum's Tasks that they are in. A file has a line for the name of a task and one
//! for what it is about, and no end of a line after the last one.

use oxiflipper_kit::{Files, Over, Trouble};

/// For the text of all tasks, which is some hundred of them.
pub const ROOM: usize = 16 * 1024;

/// Momentum has its row for a new task in the file too, as the first one of the tasks to do.
const NEW: &str = "+ New task";
const ABOUT_NEW: &str = "Describes a new task";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    ToDo,
    Done,
}

impl Kind {
    pub const fn other(self) -> Self {
        match self {
            Self::ToDo => Self::Done,
            Self::Done => Self::ToDo,
        }
    }

    const fn file(self) -> &'static str {
        match self {
            Self::ToDo => "todo.save",
            Self::Done => "done.save",
        }
    }
}

/// Why the lists are not what the person has on the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    Card(Trouble),
    /// There is more than [`ROOM`] of it.
    TooLong,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Task<'a> {
    pub name: &'a str,
    pub about: &'a str,
}

pub struct Lists {
    /// Each task as its name and what it is about, with the end of a line after each of them: those to do, and then
    /// those that are done.
    text: [u8; ROOM],
    length: usize,
    /// Where those that are done begin.
    done: usize,
    /// What the card does not have yet, in the order of [`Kind`].
    is_changed: [bool; 2],
    /// The list that got a task from the other one last.
    got: Kind,
}

impl Default for Lists {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl Lists {
    pub const EMPTY: Self = Self { text: [0; ROOM], length: 0, done: 0, is_changed: [false; 2], got: Kind::ToDo };

    pub fn read(&mut self, files: &mut dyn Files) -> Result<(), Problem> {
        (self.length, self.done, self.is_changed) = (0, 0, [false; 2]);
        for kind in [Kind::ToDo, Kind::Done] {
            self.done = self.length;
            self.read_one(kind, files)?;
        }
        Ok(())
    }

    fn read_one(&mut self, kind: Kind, files: &mut dyn Files) -> Result<(), Problem> {
        let mut lines = Lines { task: self.length, line: self.length, is_first: true, is_name: true, is_cut: false };
        let mut from = 0;
        loop {
            let mut piece = [0; 128];
            let count = match files.read(kind.file(), from, &mut piece) {
                Ok(count) => count,
                Err(Trouble::Gone) => return Ok(()),
                Err(trouble) => return Err(Problem::Card(trouble)),
            };
            if count == 0 {
                break;
            }
            from += count as u32;
            for byte in &piece[..count] {
                match byte {
                    b'\n' => self.end_line(kind, &mut lines)?,
                    // Momentum writes a text with all of the place that it had in memory.
                    0 => lines.is_cut = true,
                    b'\r' => {}
                    _ if lines.is_cut => {}
                    byte => self.push(&[*byte])?,
                }
            }
        }
        if from > 0 {
            self.end_line(kind, &mut lines)?;
            if !lines.is_name {
                self.end_line(kind, &mut lines)?;
            }
        }
        Ok(())
    }

    fn end_line(&mut self, kind: Kind, lines: &mut Lines) -> Result<(), Problem> {
        self.make_letters(lines.line)?;
        self.push(b"\n")?;
        if !lines.is_name {
            let task = self.text.get(lines.task..self.length).unwrap_or_default();
            let after_new = task.strip_prefix(NEW.as_bytes()).filter(|_| kind == Kind::ToDo && lines.is_first);
            let is_new = after_new.is_some_and(|rest| rest.starts_with(b"\n"));
            // A file that ends with the end of a line has nothing after it.
            if is_new || task == b"\n\n" {
                self.length = lines.task;
            }
            (lines.task, lines.is_first) = (self.length, false);
        }
        (lines.line, lines.is_name, lines.is_cut) = (self.length, !lines.is_name, false);
        Ok(())
    }

    /// Whatever is no UTF-8 is read as Latin-1, so that it is still there and can be shown.
    fn make_letters(&mut self, from: usize) -> Result<(), Problem> {
        let line = self.text.get(from..self.length).unwrap_or_default();
        if str::from_utf8(line).is_ok() {
            return Ok(());
        }
        let more = line.iter().filter(|byte| !byte.is_ascii()).count();
        if self.length + more > ROOM {
            return Err(Problem::TooLong);
        }
        let mut to = self.length + more;
        for at in (from..self.length).rev() {
            let byte = self.text[at];
            if byte.is_ascii() {
                to -= 1;
                self.text[to] = byte;
            } else {
                to -= 2;
                (self.text[to], self.text[to + 1]) = (0xC0 | (byte >> 6), 0x80 | (byte & 0x3F));
            }
        }
        self.length += more;
        Ok(())
    }

    fn push(&mut self, bytes: &[u8]) -> Result<(), Problem> {
        let end = self.length + bytes.len();
        self.text.get_mut(self.length..end).ok_or(Problem::TooLong)?.copy_from_slice(bytes);
        self.length = end;
        Ok(())
    }

    fn list(&self, kind: Kind) -> &[u8] {
        match kind {
            Kind::ToDo => &self.text[..self.done],
            Kind::Done => &self.text[self.done..self.length],
        }
    }

    pub fn count(&self, kind: Kind) -> usize {
        self.list(kind).iter().filter(|byte| **byte == b'\n').count() / 2
    }

    pub fn task(&self, kind: Kind, at: usize) -> Task<'_> {
        let mut lines = self.list(kind).split(|byte| *byte == b'\n').skip(2 * at);
        let mut line = || lines.next().and_then(|line| str::from_utf8(line).ok()).unwrap_or_default();
        Task { name: line(), about: line() }
    }

    /// Where a task is in the text.
    fn place(&self, kind: Kind, at: usize) -> (usize, usize) {
        let start = if kind == Kind::ToDo { 0 } else { self.done };
        let list = self.list(kind);
        let mut ends = (0..).zip(list).filter(|(_, byte)| **byte == b'\n').map(|(at, _)| at + 1).skip(1).step_by(2);
        let from = if at == 0 { 0 } else { ends.nth(at - 1).unwrap_or(list.len()) };
        (start + from, start + ends.next().unwrap_or(list.len()))
    }

    /// Puts a new one at the end of those to do. False is that there is no room for it.
    pub fn add(&mut self, name: &str) -> bool {
        if self.length + name.len() + 2 > ROOM {
            return false;
        }
        let end = self.done;
        self.splice(Kind::ToDo, end, 0, "\n\n") && self.splice(Kind::ToDo, end, 0, name)
    }

    pub fn change(&mut self, kind: Kind, at: usize, name: Option<&str>, about: Option<&str>) -> bool {
        let (from, to) = self.place(kind, at);
        let old = self.task(kind, at);
        // The text moves as the new one gets its place, so what stays of the old one is not part of it.
        let lengths = (old.name.len(), old.about.len());
        match (name, about) {
            (Some(name), _) => self.splice(kind, from, lengths.0, name),
            (_, Some(about)) => self.splice(kind, to - 1 - lengths.1, lengths.1, about),
            _ => true,
        }
    }

    pub fn remove(&mut self, kind: Kind, at: usize) {
        let (from, to) = self.place(kind, at);
        self.splice(kind, from, to - from, "");
    }

    /// Takes a task to the end of the other list.
    pub fn mark(&mut self, kind: Kind, at: usize) {
        let (from, to) = self.place(kind, at);
        match kind {
            Kind::ToDo => {
                self.text[from..self.length].rotate_left(to - from);
                self.done -= to - from;
            }
            Kind::Done => {
                self.text[self.done..to].rotate_right(to - from);
                self.done += to - from;
            }
        }
        (self.is_changed, self.got) = ([true; 2], kind.other());
    }

    /// Puts this text in the place of so many bytes.
    fn splice(&mut self, kind: Kind, at: usize, taken: usize, text: &str) -> bool {
        let (after, new) = (at + taken, text.len());
        if self.length + new - taken > ROOM {
            return false;
        }
        self.text.copy_within(after..self.length, at + new);
        self.text[at..at + new].copy_from_slice(text.as_bytes());
        self.length = self.length + new - taken;
        if kind == Kind::ToDo {
            self.done = self.done + new - taken;
        }
        self.is_changed[kind as usize] = true;
        true
    }

    /// Writes what changed. The list that got a task comes first, so a card that goes away halfway has it twice, and never
    /// not at all.
    pub fn save(&mut self, files: &mut dyn Files) -> Result<(), Trouble> {
        for kind in [self.got, self.got.other()] {
            if self.is_changed[kind as usize] {
                self.save_one(kind, files)?;
                self.is_changed[kind as usize] = false;
            }
        }
        Ok(())
    }

    fn save_one(&self, kind: Kind, files: &mut dyn Files) -> Result<(), Trouble> {
        let list = self.list(kind);
        let list = list.strip_suffix(b"\n").unwrap_or(list);
        let new = if kind == Kind::ToDo { [NEW, "\n", ABOUT_NEW] } else { [""; 3] };
        let between = if kind == Kind::ToDo && !list.is_empty() { "\n" } else { "" };
        let mut pieces = new.into_iter().chain([between]).map(str::as_bytes).chain([list]);
        let mut left: &[u8] = &[];
        files.save(kind.file(), Over::Itself, &mut |into| {
            let mut count = 0;
            while count < into.len() {
                if left.is_empty() {
                    let Some(piece) = pieces.next() else { break };
                    left = piece;
                }
                let length = left.len().min(into.len() - count);
                let (now, then) = left.split_at(length);
                into[count..count + length].copy_from_slice(now);
                (left, count) = (then, count + length);
            }
            count
        })
    }
}

/// Where the reading of a file is, in the text of the lists.
struct Lines {
    task: usize,
    line: usize,
    /// The task is the first one of the file.
    is_first: bool,
    is_name: bool,
    /// The rest of the line is no text.
    is_cut: bool,
}
