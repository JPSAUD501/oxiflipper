// SPDX-License-Identifier: GPL-3.0-only

//! The files of Momentum's app: a song, an instrument, and its one setting. The numbers in them are little endian, and
//! what an instrument does not use is left out.

use oxiflipper_design::Line;
use oxiflipper_files::{Error, Fault as Wrong};
use oxiflipper_kit::{Fault, Files, Over, Trouble};

use crate::song::{
    Instrument, MOST_INSTRUMENTS, MOST_POSITIONS, MOST_ROWS, PROGRAM, Size, Song, Step, flag, program, sound,
};

pub const SONG: &str = ".fzt";
pub const INSTRUMENT: &str = ".fzi";
/// Where Momentum's app keeps the instruments.
pub const INSTRUMENTS: &str = "instruments/";
/// The song that was not saved as the app closed. Neither firmware shows it among the songs.
const KEPT: &str = "unsaved.song";

const SONG_MARK: &[u8; 8] = b"FZT!SONG";
const INSTRUMENT_MARK: &[u8; 8] = b"FZT!INST";
const VERSION: u8 = 1;

/// The most bytes that an instrument can take, with what is before it in a file of its own.
const LARGEST: usize = SONG_MARK.len() + 1 + 80;

const fn wrong(fault: Wrong) -> Fault {
    // There are no lines in it.
    Fault::Content(Error { line: 0, fault })
}

/// Reads a file from a place on, as [`Files::read`] does.
type Read<'a> = dyn FnMut(u32, &mut [u8]) -> Result<usize, Trouble> + 'a;

/// A file, byte by byte. After a fault there are only zeros, and [`Source::done`] says what it was.
struct Source<'a> {
    read: &'a mut Read<'a>,
    from: u32,
    piece: [u8; 128],
    at: usize,
    count: usize,
    fault: Option<Fault>,
}

impl<'a> Source<'a> {
    fn open(read: &'a mut Read<'a>, mark: &[u8; 8]) -> Result<Self, Fault> {
        let mut source = Self { read, from: 0, piece: [0; 128], at: 0, count: 0, fault: None };
        let is_ours = source.take() == *mark;
        if !is_ours && !matches!(source.fault, Some(Fault::Card(_))) {
            return Err(wrong(Wrong::OtherKind));
        }
        let version = source.byte();
        if version > VERSION {
            source.refuse(Wrong::OtherVersion(version.into()));
        }
        source.done().map(|()| source)
    }

    /// What came first is what is wrong.
    fn refuse(&mut self, fault: Wrong) {
        self.fault.get_or_insert(wrong(fault));
    }

    fn done(&self) -> Result<(), Fault> {
        self.fault.map_or(Ok(()), Err)
    }

    fn byte(&mut self) -> u8 {
        if self.at == self.count && self.fault.is_none() {
            self.at = 0;
            self.count = (self.read)(self.from, &mut self.piece).unwrap_or_else(|trouble| {
                self.fault = Some(trouble.into());
                0
            });
            self.from += self.count as u32;
            if self.count == 0 {
                self.refuse(Wrong::Missing(""));
            }
        }
        if self.fault.is_some() {
            return 0;
        }
        self.at += 1;
        self.piece.get(self.at - 1).copied().unwrap_or(0)
    }

    fn fill(&mut self, into: &mut [u8]) {
        for byte in into {
            *byte = self.byte();
        }
    }

    fn take<const COUNT: usize>(&mut self) -> [u8; COUNT] {
        let mut bytes = [0; COUNT];
        self.fill(&mut bytes);
        bytes
    }

    fn number(&mut self) -> u16 {
        u16::from_le_bytes(self.take())
    }

    fn instrument(&mut self) -> Instrument {
        let mut new = Instrument::NEW;
        self.fill(&mut new.name);
        new.wave = self.byte();
        (new.flags, new.sound) = (self.number(), self.number());
        (new.base, new.finetune, new.slide) = (self.byte(), self.byte().cast_signed(), self.byte());
        [new.attack, new.decay, new.sustain, new.release, new.volume, new.width] = self.take();
        if new.sound & sound::RING != 0 {
            new.ring = self.byte();
        }
        if new.sound & sound::SYNC != 0 {
            new.sync = self.byte();
        }
        let steps = usize::from(self.byte());
        if steps > PROGRAM {
            self.refuse(Wrong::OutOfRange);
        }
        for step in new.program.iter_mut().take(steps) {
            *step = self.number();
        }
        new.period = self.byte();
        if new.flags & flag::VIBRATO != 0 {
            new.vibrato = self.take();
        }
        if new.flags & flag::SWAY != 0 {
            new.sway = self.take();
        }
        if new.sound & sound::FILTER != 0 {
            [new.cutoff, new.resonance, new.mix] = self.take();
        }
        new
    }

    /// Goes through all of a song, and keeps it when there is a place for it.
    fn song(&mut self, mut into: Option<&mut Song>) -> Result<(), Fault> {
        let name = self.take();
        let [loop_start, loop_end] = self.take();
        let rows = self.number();
        let [speed, rate] = self.take();
        let positions = self.number();
        if !(1..=MOST_ROWS).contains(&rows) || !(1..=MOST_POSITIONS).contains(&positions) {
            self.refuse(Wrong::OutOfRange);
            return self.done();
        }
        if let Some(song) = &mut into {
            song.begin(rows, positions);
            (song.name, song.loop_start, song.loop_end, song.speed, song.rate) =
                (name, loop_start, loop_end, speed, rate);
        }
        for position in 0..positions {
            let patterns = self.take();
            if let Some(song) = &mut into {
                song.set_at(position, patterns);
            }
        }
        let size = Size { rows, patterns: self.byte() };
        if !size.fits() {
            self.refuse(Wrong::TooMany);
            return self.done();
        }
        if let Some(song) = &mut into {
            song.set_patterns(size.patterns);
        }
        for pattern in 0..size.patterns {
            for row in 0..rows {
                let step = Step(self.take());
                if let Some(song) = &mut into {
                    song.set_step(pattern, row, step);
                }
            }
        }
        let instruments = self.byte();
        if !(1..=MOST_INSTRUMENTS).contains(&instruments) {
            self.refuse(Wrong::OutOfRange);
        }
        for _ in 0..instruments.min(MOST_INSTRUMENTS) {
            let instrument = self.instrument();
            if let Some(song) = &mut into {
                song.push_instrument(instrument);
            }
        }
        self.done()
    }
}

/// Goes through a file, and says whether there is a song in it that can be opened.
pub fn check_song(files: &mut dyn Files, name: &str) -> Result<(), Fault> {
    let mut read = |from, into: &mut [u8]| files.read(name, from, into);
    Source::open(&mut read, SONG_MARK)?.song(None)
}

/// Puts the song of a file in the place of this one. When the card goes away halfway it is a new song, and not half of
/// one, so a file is checked before this.
pub fn load_song(files: &mut dyn Files, name: &str, song: &mut Song) -> Result<(), Fault> {
    let mut read = |from, into: &mut [u8]| files.read(name, from, into);
    let loaded = Source::open(&mut read, SONG_MARK).and_then(|mut source| source.song(Some(song)));
    if loaded.is_err() {
        song.clear();
    }
    loaded
}

pub fn read_instrument(files: &mut dyn Files, name: &str) -> Result<Instrument, Fault> {
    let mut read = |from, into: &mut [u8]| files.read(name, from, into);
    let mut source = Source::open(&mut read, INSTRUMENT_MARK)?;
    let instrument = source.instrument();
    source.done().map(|()| instrument)
}

/// The next bytes of a file.
struct Piece {
    bytes: [u8; LARGEST],
    count: usize,
}

impl Piece {
    fn add(&mut self, bytes: &[u8]) {
        for (place, byte) in self.bytes.iter_mut().skip(self.count).zip(bytes) {
            *place = *byte;
            self.count += 1;
        }
    }

    fn add_instrument(&mut self, from: &Instrument) {
        self.add(&from.name);
        self.add(&[from.wave]);
        self.add(&from.flags.to_le_bytes());
        self.add(&from.sound.to_le_bytes());
        self.add(&[from.base, from.finetune.cast_unsigned(), from.slide]);
        self.add(&[from.attack, from.decay, from.sustain, from.release, from.volume, from.width]);
        if from.sound & sound::RING != 0 {
            self.add(&[from.ring]);
        }
        if from.sound & sound::SYNC != 0 {
            self.add(&[from.sync]);
        }
        let is_step = |step: &u16| step & !program::TOGETHER != program::NOTHING;
        let steps = from.program.iter().rposition(is_step).map_or(0, |last| last + 1);
        self.add(&[steps as u8]);
        for step in &from.program[..steps] {
            self.add(&step.to_le_bytes());
        }
        self.add(&[from.period]);
        if from.flags & flag::VIBRATO != 0 {
            self.add(&from.vibrato);
        }
        if from.flags & flag::SWAY != 0 {
            self.add(&from.sway);
        }
        if from.sound & sound::FILTER != 0 {
            self.add(&[from.cutoff, from.resonance, from.mix]);
        }
    }
}

/// What of a song comes next.
#[derive(Clone, Copy)]
enum Part {
    Head,
    Position(u16),
    Patterns,
    Step(u8, u16),
    Instruments,
    Instrument(u8),
    /// The name of its file, from this byte on.
    File(usize),
}

/// The bytes of a song, and then the name of its file, for one that was not saved.
struct SongBytes<'a> {
    song: &'a Song,
    file: Option<&'a str>,
    next: Option<Part>,
    piece: Piece,
    at: usize,
}

impl<'a> SongBytes<'a> {
    const fn new(song: &'a Song, file: Option<&'a str>) -> Self {
        Self { song, file, next: Some(Part::Head), piece: Piece { bytes: [0; LARGEST], count: 0 }, at: 0 }
    }

    /// Puts this part in the piece, and says which one is after it.
    fn add(&mut self, part: Part) -> Option<Part> {
        let (song, piece) = (self.song, &mut self.piece);
        Some(match part {
            Part::Head => {
                piece.add(SONG_MARK);
                piece.add(&[VERSION]);
                piece.add(&song.name);
                piece.add(&[song.loop_start, song.loop_end]);
                piece.add(&song.rows().to_le_bytes());
                piece.add(&[song.speed, song.rate]);
                piece.add(&song.positions().to_le_bytes());
                Part::Position(0)
            }
            Part::Position(position) if position < song.positions() => {
                piece.add(&song.at(position));
                Part::Position(position + 1)
            }
            Part::Position(_) => Part::Patterns,
            Part::Patterns => {
                piece.add(&[song.patterns()]);
                Part::Step(0, 0)
            }
            Part::Step(pattern, _) if pattern >= song.patterns() => Part::Instruments,
            Part::Step(pattern, row) if row < song.rows() => {
                piece.add(&song.step(pattern, row).0);
                Part::Step(pattern, row + 1)
            }
            Part::Step(pattern, _) => Part::Step(pattern + 1, 0),
            Part::Instruments => {
                piece.add(&[song.instruments().len() as u8]);
                Part::Instrument(0)
            }
            Part::Instrument(number) => match song.instrument(number) {
                Some(instrument) => {
                    piece.add_instrument(instrument);
                    Part::Instrument(number + 1)
                }
                None => {
                    piece.add(&[self.file?.len() as u8]);
                    Part::File(0)
                }
            },
            Part::File(from) => {
                piece.add(self.file?.as_bytes().get(from..).filter(|rest| !rest.is_empty())?);
                Part::File(from + piece.count)
            }
        })
    }
}

impl Iterator for SongBytes<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        while self.at == self.piece.count {
            (self.at, self.piece.count) = (0, 0);
            self.next = self.add(self.next?);
        }
        self.at += 1;
        self.piece.bytes.get(self.at - 1).copied()
    }
}

fn save(files: &mut dyn Files, name: &str, over: Over, bytes: &mut dyn Iterator<Item = u8>) -> Result<(), Trouble> {
    files.save(name, over, &mut |piece| piece.iter_mut().zip(&mut *bytes).map(|(place, byte)| *place = byte).count())
}

pub fn save_song(files: &mut dyn Files, name: &str, over: Over, song: &Song) -> Result<(), Trouble> {
    save(files, name, over, &mut SongBytes::new(song, None))
}

pub fn save_instrument(files: &mut dyn Files, name: &str, over: Over, from: &Instrument) -> Result<(), Trouble> {
    let mut piece = Piece { bytes: [0; LARGEST], count: 0 };
    piece.add(INSTRUMENT_MARK);
    piece.add(&[VERSION]);
    piece.add_instrument(from);
    save(files, name, over, &mut piece.bytes.into_iter().take(piece.count))
}

/// Keeps a song that was not saved, with the name of its file after it, if it has one.
pub fn keep(files: &mut dyn Files, song: &Song, file: Option<&Line>) -> Result<(), Trouble> {
    save(files, KEPT, Over::Itself, &mut SongBytes::new(song, Some(file.map_or("", Line::as_str))))
}

pub fn has_kept(files: &mut dyn Files) -> bool {
    files.size(KEPT).is_ok()
}

/// The song that was kept, and the file that it is a change of, if it has one.
pub fn read_kept(files: &mut dyn Files, song: &mut Song, file: &mut Option<Line>) -> Result<(), Fault> {
    load_song(files, KEPT, song)?;
    name_kept(files, file)
}

#[inline(never)] // So that the name is not on the stack while the song is read.
fn name_kept(files: &mut dyn Files, file: &mut Option<Line>) -> Result<(), Fault> {
    let mut read = |from, into: &mut [u8]| files.read(KEPT, from, into);
    let mut source = Source::open(&mut read, SONG_MARK)?;
    source.song(None)?;
    let mut name = [0; 255];
    let name = &mut name[..usize::from(source.byte())];
    source.fill(name);
    source.done()?;
    *file = None;
    if let Ok(name) = str::from_utf8(name)
        && !name.is_empty()
    {
        *file = Line::whole(name);
    }
    Ok(())
}

pub fn forget_kept(files: &mut dyn Files) -> Result<(), Trouble> {
    match files.delete(KEPT) {
        Err(Trouble::Gone) => Ok(()),
        done => done,
    }
}

/// The song in these bytes, and the bytes that it is saved as.
#[cfg(test)]
pub fn read_and_save(bytes: &[u8]) -> (Song, Vec<u8>) {
    let mut song = Song::NEW;
    let mut read = |from: u32, into: &mut [u8]| {
        let rest = &bytes[bytes.len().min(from as usize)..];
        let count = rest.len().min(into.len());
        into[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    };
    let source = Source::open(&mut read, SONG_MARK);
    source.and_then(|mut source| source.song(Some(&mut song))).expect("it is a song");
    let saved = bytes_of(&song);
    (song, saved)
}

#[cfg(test)]
pub fn bytes_of(song: &Song) -> Vec<u8> {
    SongBytes::new(song, None).collect()
}
