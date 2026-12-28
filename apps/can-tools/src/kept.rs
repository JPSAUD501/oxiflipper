// SPDX-License-Identifier: GPL-3.0-only

//! The signals that are on the card, one in each file. Momentum's app has its own in the same folder.

use core::cmp::Ordering;

use oxiflipper_can::{ENDS, Id, Signal, SignalReader, Word, lines};
use oxiflipper_design::{Text, is_same_name};
use oxiflipper_files::{Data, Line as FileLine, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, free_file, read_lines, save_lines};

/// How many there is room for. Momentum's app has it for 32.
pub const ROOM: usize = 64;
/// Momentum's app only looks at files that end with `.txt`.
const SETTINGS: &str = "can_tools.conf";

/// In the folder of the app, with its ending.
pub type FileName = Text<64>;

pub struct Entry {
    pub file: FileName,
    pub signal: Result<Signal, Fault>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    Name,
    Id,
}

/// In the order in which they are shown. Those that cannot be read come last.
pub struct Kept {
    entries: [Option<Entry>; ROOM],
    count: usize,
    /// Where in the folder the next file is. None is that all were read.
    next: Option<u32>,
    pub trouble: Option<Trouble>,
    /// Files there was no room for, or with a name there was none for.
    pub left_out: usize,
    by: By,
}

impl Kept {
    pub const NONE: Self =
        Self { entries: [const { None }; ROOM], count: 0, next: None, trouble: None, left_out: 0, by: By::Name };

    /// Begins with those of this card. They are read one by one, with [`Kept::go_on`].
    pub fn open(&mut self, files: &mut dyn Files) {
        self.entries.iter_mut().for_each(|entry| *entry = None);
        (self.count, self.next, self.trouble, self.left_out, self.by) = (0, Some(0), None, 0, By::Name);
        let by = &mut self.by;
        // What cannot be read is as if it had never been chosen.
        let _ = read_lines::<64>(files, SETTINGS, |part| {
            if part.field.is_some_and(|field| field.key == "Order" && field.value.text() == Ok("ID")) {
                *by = By::Id;
            }
            Ok(())
        });
    }

    pub const fn is_ready(&self) -> bool {
        self.next.is_none()
    }

    /// Reads one more file.
    pub fn go_on(&mut self, files: &mut dyn Files) {
        let Some(from) = self.next.take() else { return };
        let (mut file, mut next) = (None, None);
        let listed = files.list_from("", from, &mut |entry| {
            if entry.is_folder || !entry.name.ends_with(ENDS) || entry.name.starts_with('.') {
                return true;
            }
            if file.is_none() {
                file = Some(FileName::whole(entry.name));
                return true;
            }
            next = Some(entry.place);
            false
        });
        self.next = next;
        self.trouble = listed.err();
        match file {
            Some(Some(file)) if self.count < ROOM => {
                let signal = read(files, file.as_str());
                self.entries[self.count] = Some(Entry { file, signal });
                self.count += 1;
            }
            Some(_) => self.left_out += 1,
            None => {}
        }
        if self.is_ready() {
            self.sort();
        }
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    pub fn get(&self, at: usize) -> Option<&Entry> {
        self.entries.get(at)?.as_ref()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().flatten()
    }

    /// Those that could be read. They are the first ones, so the place of each is also its place among all.
    pub fn signals(&self) -> impl Iterator<Item = &Signal> {
        self.iter().filter_map(|entry| entry.signal.as_ref().ok())
    }

    /// The messages that have signals, each of them once, from the lowest number on.
    pub fn ids(&self) -> impl Iterator<Item = Id> {
        let after = |last: Option<Id>| {
            self.signals().map(|signal| signal.id).filter(|id| last.is_none_or(|last| *id > last)).min()
        };
        core::iter::successors(after(None), move |last| after(Some(*last)))
    }

    /// Whether a signal of another file has this name.
    pub fn has_name(&self, name: &str, own: Option<&FileName>) -> bool {
        let others = self.iter().filter(|entry| Some(&entry.file) != own);
        others.filter_map(|entry| entry.signal.as_ref().ok()).any(|signal| is_same_name(signal.name.as_str(), name))
    }

    pub fn place_of(&self, file: &FileName) -> Option<usize> {
        self.iter().position(|entry| entry.file == *file)
    }

    pub const fn by(&self) -> By {
        self.by
    }

    pub fn change_order(&mut self, files: &mut dyn Files) {
        self.by = if self.by == By::Name { By::Id } else { By::Name };
        self.sort();
        let order = Data::Text(if self.by == By::Name { "Name" } else { "ID" });
        let lines = header("CAN Tools Settings", 1).into_iter().chain([FileLine::Field("Order", order)]);
        // When the card does not take it, it is only the order of this time.
        let _ = save_lines(files, SETTINGS, Over::Itself, lines);
    }

    /// Saves a signal in its file, or in a new one, and gives the file that it is in now. That is also so when it could
    /// not be saved.
    pub fn save(
        &mut self,
        files: &mut dyn Files,
        file: &mut Option<FileName>,
        signal: Signal,
        has_new_name: bool,
    ) -> Result<(), Trouble> {
        let old = file.clone();
        let named = match &old {
            Some(old) if !has_new_name => old.clone(),
            _ => file_for(files, &signal.name, old.as_ref())?,
        };
        if let Some(old) = old.as_ref().filter(|old| **old != named) {
            // It has its new name before anything is written, so one of them is always whole.
            match files.rename(old.as_str(), named.as_str()) {
                // On another card there is no old one.
                Ok(()) | Err(Trouble::Gone) => {}
                Err(trouble) => return Err(trouble),
            }
            let place = self.place_of(old);
            if let Some(entry) = place.and_then(|at| self.entries[at].as_mut()) {
                entry.file = named.clone();
            }
            *file = Some(named.clone());
        }
        let over = if old.is_some() { Over::Itself } else { Over::Nothing };
        save_lines(files, named.as_str(), over, lines(&signal))?;
        let entry = Entry { file: named.clone(), signal: Ok(signal) };
        match self.place_of(&named) {
            Some(at) => self.entries[at] = Some(entry),
            None if self.count < ROOM => {
                self.entries[self.count] = Some(entry);
                self.count += 1;
            }
            None => self.left_out += 1,
        }
        *file = Some(named);
        self.sort();
        Ok(())
    }

    pub fn delete(&mut self, files: &mut dyn Files, at: usize) -> Result<(), Trouble> {
        let Some(entry) = self.get(at) else { return Ok(()) };
        match files.delete(entry.file.as_str()) {
            Ok(()) | Err(Trouble::Gone) => {}
            Err(trouble) => return Err(trouble),
        }
        self.entries[at..self.count].rotate_left(1);
        self.count -= 1;
        self.entries[self.count] = None;
        Ok(())
    }

    fn sort(&mut self) {
        let by = self.by;
        self.entries[..self.count].sort_unstable_by(|one, other| match (one, other) {
            (Some(one), Some(other)) => compare(one, other, by),
            _ => Ordering::Equal,
        });
    }
}

pub fn read(files: &mut dyn Files, file: &str) -> Result<Signal, Fault> {
    let mut reader = SignalReader::default();
    read_lines::<128>(files, file, |part| reader.read(&part))?;
    Ok(reader.finish()?)
}

fn compare(one: &Entry, other: &Entry, by: By) -> Ordering {
    let letters = |one: &str, other: &str| {
        let small = |text| str::bytes(text).map(|letter| letter.to_ascii_lowercase());
        small(one).cmp(small(other))
    };
    let first = match (&one.signal, &other.signal) {
        (Ok(one), Ok(other)) => {
            let ids = if by == By::Id { one.id.cmp(&other.id) } else { Ordering::Equal };
            ids.then_with(|| letters(one.name.as_str(), other.name.as_str()))
        }
        (one, other) => one.is_err().cmp(&other.is_err()),
    };
    first.then_with(|| letters(one.file.as_str(), other.file.as_str()))
}

/// As Momentum's app calls it: "Pump current" is in `Pump_current.txt`. When another signal has that one, a number goes
/// behind.
fn file_for(files: &mut dyn Files, name: &Word, old: Option<&FileName>) -> Result<FileName, Trouble> {
    let mut file = FileName::default();
    let letters = name.as_str().chars().map(|letter| if letter.is_ascii_alphanumeric() { letter } else { '_' });
    letters.chain(ENDS.chars()).for_each(|letter| {
        file.push(letter);
    });
    if old.is_some_and(|old| is_same_name(old.as_str(), file.as_str())) {
        return Ok(file);
    }
    FileName::whole(free_file(files, "", file.as_str())?.as_str()).ok_or(Trouble::BadName)
}
