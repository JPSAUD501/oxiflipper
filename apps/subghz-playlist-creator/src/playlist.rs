// SPDX-License-Identifier: GPL-3.0-only

//! The text of a playlist. Each signal is a line, `sub: /ext/subghz/Gate.sub`. Whatever else the file has, such as the
//! notes of a person, stays where it is.

use core::ops::Range;

use oxiflipper_kit::{Fault, Files, Over, Trouble};

pub const ENDS: &str = ".txt";
pub const FOLDER: &str = "/ext/subghz/playlist/";

/// About a hundred signals.
const ROOM: usize = 4096;
const KEY: &str = "sub:";

/// It is made of whole lines, and is always a text.
#[derive(Clone)]
pub struct Playlist {
    text: [u8; ROOM],
    length: usize,
}

/// Why a file is not opened. Cut short, the rest of it would be lost when it is saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unread {
    Fault(Fault),
    TooLong,
    NotText,
}

impl Playlist {
    pub fn new() -> Self {
        let mut new = Self { text: [0; ROOM], length: 0 };
        new.push("# SubGhz Playlist\n");
        new
    }

    pub fn read(files: &mut dyn Files, name: &str) -> Result<Self, Unread> {
        let mut new = Self { text: [0; ROOM], length: 0 };
        let mut from = 0;
        loop {
            let mut piece = [0; 256];
            let count = files.read(name, from, &mut piece).map_err(|trouble| Unread::Fault(trouble.into()))?;
            if count == 0 {
                break;
            }
            from += count as u32;
            // Another system may end a line with two letters.
            for byte in piece[..count].iter().filter(|byte| **byte != b'\r') {
                *new.text.get_mut(new.length).ok_or(Unread::TooLong)? = *byte;
                new.length += 1;
            }
        }
        str::from_utf8(&new.text[..new.length]).map_err(|_| Unread::NotText)?;
        if !new.as_str().is_empty() && !new.as_str().ends_with('\n') && !new.push("\n") {
            return Err(Unread::TooLong);
        }
        Ok(new)
    }

    pub fn save(&self, files: &mut dyn Files, name: &str, over: Over) -> Result<(), Trouble> {
        let mut rest = &self.text[..self.length];
        files.save(name, over, &mut |piece| {
            let (now, later) = rest.split_at(rest.len().min(piece.len()));
            piece[..now.len()].copy_from_slice(now);
            rest = later;
            now.len()
        })
    }

    pub fn count(&self) -> usize {
        self.signals().count()
    }

    /// The file of a signal.
    pub fn signal(&self, at: usize) -> Option<&str> {
        self.signals().nth(at).map(|(_, file)| file)
    }

    /// Whether there was room for it.
    pub fn add(&mut self, file: &str) -> bool {
        let is_room = KEY.len() + 1 + file.len() < ROOM - self.length;
        is_room && self.push(KEY) && self.push(" ") && self.push(file) && self.push("\n")
    }

    /// The first signal from `first` on that `is_it` is true for, or else the end.
    pub fn place(&self, first: usize, is_it: impl Fn(&str) -> bool) -> usize {
        let place = self.signals().skip(first).position(|(_, file)| is_it(file));
        place.map_or_else(|| self.count(), |place| first + place)
    }

    /// Puts one before the signal that is there, or at the end. It says whether there was room for it.
    pub fn insert(&mut self, at: usize, file: &str) -> bool {
        let end = self.length;
        let start = self.line(at).map_or(end, |line| line.start);
        let is_in = self.add(file);
        self.text[start..self.length].rotate_right(self.length - end);
        is_in
    }

    pub fn remove(&mut self, at: usize) {
        if let Some(line) = self.line(at) {
            self.text.copy_within(line.end..self.length, line.start);
            self.length -= line.len();
        }
    }

    /// This signal and the next one change places.
    pub fn swap(&mut self, at: usize) {
        if let (Some(one), Some(other)) = (self.line(at), self.line(at + 1)) {
            // What is between the two stays there.
            let end = one.start + other.len();
            self.text[one.start..other.end].rotate_left(other.start - one.start);
            self.text[end..other.end].rotate_left(one.len());
        }
    }

    fn line(&self, at: usize) -> Option<Range<usize>> {
        self.signals().nth(at).map(|(line, _)| line)
    }

    fn signals(&self) -> impl Iterator<Item = (Range<usize>, &str)> {
        let mut start = 0;
        self.as_str().split_inclusive('\n').filter_map(move |line| {
            let place = start..start + line.len();
            start = place.end;
            Some((place, line.strip_prefix(KEY)?.trim()))
        })
    }

    fn as_str(&self) -> &str {
        str::from_utf8(&self.text[..self.length]).unwrap_or_default()
    }

    fn push(&mut self, text: &str) -> bool {
        let end = self.length + text.len();
        let Some(room) = self.text.get_mut(self.length..end) else { return false };
        room.copy_from_slice(text.as_bytes());
        self.length = end;
        true
    }
}
