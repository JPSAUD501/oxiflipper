// SPDX-License-Identifier: GPL-3.0-only

//! From a song to a recording, a piece at a time, because the recording is many times longer than the memory.

use oxiflipper_design::Line;
use oxiflipper_files::Writer;
use oxiflipper_kit::{Fault, Files, Trouble};
use oxiflipper_subghz::Radio;

use crate::song::{Notes, Song};
use crate::tone::Tone;

/// Where the recording is until all of it is there. One that is left goes when the card comes again.
const UNFINISHED: &str = ".oxiflip-flip.part";
const _: () = assert!(oxiflipper_kit::is_draft(UNFINISHED));
/// How much is written in one go. The card takes about as long for less.
const PIECE: usize = 2048;

pub struct Conversion {
    /// By the clock of the app. It goes on from then until it is over.
    pub began: u32,
    song: Song,
    source: Line,
    size: u32,
    /// The letters that were read from the song, and which one is next.
    letters: [u8; 64],
    count: usize,
    at: usize,
    /// How far into the file the next letters are.
    from: u32,
    is_read: bool,
    notes: Notes,
    tone: Option<Tone>,
    has_notes: bool,
}

pub enum Went {
    On,
    /// All of it is there, under the name for unfinished ones.
    Over,
    /// The song has no notes.
    Silent,
}

impl Conversion {
    pub fn begin(files: &mut dyn Files, source: &Line, radio: &Radio, now: u32) -> Result<Self, Fault> {
        let song = Song::open(files, source.as_str())?;
        let size = files.size(source.as_str())?;
        discard(files);
        let mut header = Writer::new(radio.recording_lines());
        let mut piece = [0; 256];
        loop {
            let count = header.fill(&mut piece);
            if count == 0 {
                break;
            }
            files.add(UNFINISHED, &piece[..count])?;
        }
        Ok(Self {
            began: now,
            song,
            source: source.clone(),
            size,
            letters: [0; 64],
            count: 0,
            at: 0,
            from: song.notes,
            is_read: false,
            notes: Notes::default(),
            tone: None,
            has_notes: false,
        })
    }

    pub fn source(&self) -> &Line {
        &self.source
    }

    pub fn percent(&self) -> u8 {
        let (done, all) = (self.from.saturating_sub(self.song.notes), self.size.saturating_sub(self.song.notes));
        (u64::from(done) * 100 / u64::from(all.max(1))).min(100) as u8
    }

    /// Does the next piece.
    pub fn go_on(&mut self, files: &mut dyn Files) -> Result<Went, Fault> {
        let mut text = [0; PIECE];
        let mut length = 0;
        let is_over = loop {
            if let Some(tone) = &mut self.tone {
                length += tone.fill(&mut text[length..]);
                if !tone.is_over() {
                    break false;
                }
                self.tone = None;
            } else {
                self.tone = self.next_tone(files)?;
                if self.tone.is_none() {
                    break true;
                }
                self.has_notes = true;
            }
        };
        if length > 0 {
            files.add(UNFINISHED, &text[..length])?;
        }
        Ok(match is_over {
            false => Went::On,
            true if self.has_notes => Went::Over,
            true => Went::Silent,
        })
    }

    fn next_tone(&mut self, files: &mut dyn Files) -> Result<Option<Tone>, Trouble> {
        while !self.is_read {
            if self.at == self.count {
                self.count = files.read(self.source.as_str(), self.from, &mut self.letters)?;
                self.from += self.count as u32;
                self.at = 0;
            }
            let letter = self.letters[..self.count].get(self.at).copied();
            self.at += 1;
            let note = match letter {
                Some(letter) if letter != b'\n' || !self.song.is_one_line => self.notes.feed(letter),
                _ => {
                    self.is_read = true;
                    self.notes.finish()
                }
            };
            if let Some(note) = note {
                return Ok(Some(Tone::new(&note, &self.song.tempo)));
            }
        }
        Ok(None)
    }
}

/// Gives the recording its name. Says no when another file has it, and then both are still there.
pub fn give_name(files: &mut dyn Files, name: &str, replaces: bool) -> Result<(), Trouble> {
    if replaces { files.replace(UNFINISHED, name) } else { files.rename(UNFINISHED, name) }
}

/// Deletes the unfinished one, if there is any. When the card does not do it, it is there until the next one begins.
pub fn discard(files: &mut dyn Files) {
    let _ = files.delete(UNFINISHED);
}
