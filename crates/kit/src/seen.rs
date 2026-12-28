// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Line, Writer};

use crate::{Fault, Files, NotSaved, Over, Trouble};

/// A file that only its app writes, and what the card had in it when the app last read or wrote it. The card may be
/// another one by now, or may have said nothing when the app opened. What the person never saw is not written over.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    file: &'static str,
    /// Of what the file had, and of what it may have since a save that went wrong.
    sums: [Option<u32>; 2],
}

/// FNV-1a. It tells one save from another, and nobody has a reason to deceive it.
const START: u32 = 0x811c_9dc5;

fn add(sum: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(sum, |sum, byte| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193))
}

/// None is that there is no such file.
fn sum(files: &mut dyn Files, file: &str) -> Result<Option<u32>, Trouble> {
    let (mut sum, mut from) = (START, 0);
    loop {
        let mut piece = [0; 128];
        match files.read(file, from, &mut piece) {
            Ok(0) => return Ok(Some(sum)),
            Ok(count) => (sum, from) = (add(sum, &piece[..count]), from + count as u32),
            Err(Trouble::Gone) => return Ok(None),
            Err(trouble) => return Err(trouble),
        }
    }
}

/// What came of reading a file that only its app writes: one that is gone, or that says what cannot be, is as if there
/// was nothing. A card that did not answer is not.
pub fn as_nothing<T>(read: Result<(), Fault>, value: Option<T>) -> Result<Option<T>, Trouble> {
    match read {
        Ok(()) => Ok(value),
        Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(None),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

impl Seen {
    pub const fn nothing(file: &'static str) -> Self {
        Self { file, sums: [None; 2] }
    }

    /// With no card there is still something to begin with, and it is only said when there is something to keep.
    pub fn open<T>(
        file: &'static str,
        files: &mut dyn Files,
        read: impl FnOnce(&mut dyn Files) -> Result<Option<T>, Trouble>,
    ) -> (Option<T>, Self) {
        let read = read(files).and_then(|value| Ok((value, sum(files, file)?)));
        read.map_or((None, Self::nothing(file)), |(value, sum)| (value, Self { file, sums: [sum, None] }))
    }

    fn check(&self, files: &mut dyn Files) -> Result<(), NotSaved> {
        let there = sum(files, self.file)?;
        if there.is_none() || self.sums.contains(&there) { Ok(()) } else { Err(NotSaved::Another) }
    }

    /// As [`Files::save`], over what was seen.
    pub fn save(&mut self, files: &mut dyn Files, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), NotSaved> {
        self.check(files)?;
        let mut sum = START;
        let saved = files.save(self.file, Over::Itself, &mut |piece| {
            let count = fill(piece);
            sum = add(sum, &piece[..count]);
            count
        });
        self.sums = if saved.is_ok() { [Some(sum), None] } else { [self.sums[0], Some(sum)] };
        Ok(saved?)
    }

    pub fn save_bytes(&mut self, files: &mut dyn Files, bytes: &[u8]) -> Result<(), NotSaved> {
        let mut rest = bytes;
        self.save(files, &mut |piece| {
            let (now, later) = rest.split_at(piece.len().min(rest.len()));
            piece[..now.len()].copy_from_slice(now);
            rest = later;
            now.len()
        })
    }

    pub fn save_lines<'a>(
        &mut self,
        files: &mut dyn Files,
        lines: impl IntoIterator<Item = Line<'a>>,
    ) -> Result<(), NotSaved> {
        let mut writer = Writer::new(lines);
        self.save(files, &mut |piece| writer.fill(piece))
    }

    /// Takes away what was seen.
    pub fn delete(&mut self, files: &mut dyn Files) -> Result<(), NotSaved> {
        self.check(files)?;
        match files.delete(self.file) {
            Ok(()) | Err(Trouble::Gone) => self.sums = [None; 2],
            Err(trouble) => return Err(trouble.into()),
        }
        Ok(())
    }
}
