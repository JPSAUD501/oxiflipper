// SPDX-License-Identifier: GPL-3.0-only

//! The files of Momentum's app: a song, an instrument, and its one setting. The numbers in them are little endian, and
//! what an instrument does not use is left out.

use oxiflipper_design::Line;
use oxiflipper_files::{Error, Fault as Wrong};
use oxiflipper_kit::{Fault, Files, Over, Trouble};
use oxiflipper_synth::VOICES;

use crate::song::{
    Instrument, MOST_INSTRUMENTS, MOST_POSITIONS, MOST_ROWS, PROGRAM, Size, Song, Step, flag, program, sound,
};

pub const SONG: &str = ".fzt";
pub const INSTRUMENT: &str = ".fzi";
/// Where Momentum's app keeps the instruments.
pub const INSTRUMENTS: &str = "instruments/";
/// The song that was not saved as the app closed. Neither firmware shows it among the songs.
const KEPT: &str = "unsaved.song";
const SETTINGS: &str = "settings.cfg";

const SONG_MARK: &[u8; 8] = b"FZT!SONG";
const INSTRUMENT_MARK: &[u8; 8] = b"FZT!INST";
const VERSION: u8 = 1;

/// The most bytes that an instrument can take.
const LARGEST: usize = 80;

const fn wrong(fault: Wrong) -> Fault {
    // There are no lines in it.
    Fault::Content(Error { line: 0, fault })
}

/// Reads a file from a place on, as [`Files::read`] does.
type Read<'a> = dyn FnMut(u32, &mut [u8]) -> Result<usize, Trouble> + 'a;

/// A file, byte by byte.
struct Source<'a> {
    read: &'a mut Read<'a>,
    from: u32,
    piece: [u8; 512],
    at: usize,
    count: usize,
}

impl<'a> Source<'a> {
    fn open(read: &'a mut Read<'a>, mark: &[u8; 8]) -> Result<Self, Fault> {
        let mut source = Self { read, from: 0, piece: [0; 512], at: 0, count: 0 };
        let is_ours = match source.take::<8>() {
            Err(Fault::Content(_)) => false,
            found => found? == *mark,
        };
        if !is_ours {
            return Err(wrong(Wrong::OtherKind));
        }
        match source.byte()? {
            0..=VERSION => Ok(source),
            version => Err(wrong(Wrong::OtherVersion(version.into()))),
        }
    }

    fn byte(&mut self) -> Result<u8, Fault> {
        if self.at == self.count {
            self.count = (self.read)(self.from, &mut self.piece)?;
            self.from += self.count as u32;
            self.at = 0;
        }
        let byte = self.piece[..self.count].get(self.at).ok_or(wrong(Wrong::Missing("")))?;
        self.at += 1;
        Ok(*byte)
    }

    fn take<const COUNT: usize>(&mut self) -> Result<[u8; COUNT], Fault> {
        let mut bytes = [0; COUNT];
        for byte in &mut bytes {
            *byte = self.byte()?;
        }
        Ok(bytes)
    }

    fn number(&mut self) -> Result<u16, Fault> {
        self.take().map(u16::from_le_bytes)
    }

    fn instrument(&mut self) -> Result<Instrument, Fault> {
        let mut new = Instrument { name: self.take()?, ..Instrument::NEW };
        new.wave = self.byte()?;
        (new.flags, new.sound) = (self.number()?, self.number()?);
        (new.base, new.finetune, new.slide) = (self.byte()?, self.byte()?.cast_signed(), self.byte()?);
        [new.attack, new.decay, new.sustain, new.release, new.volume, new.width] = self.take()?;
        if new.sound & sound::RING != 0 {
            new.ring = self.byte()?;
        }
        if new.sound & sound::SYNC != 0 {
            new.sync = self.byte()?;
        }
        let steps = usize::from(self.byte()?);
        if steps > PROGRAM {
            return Err(wrong(Wrong::OutOfRange));
        }
        for step in &mut new.program[..steps] {
            *step = self.number()?;
        }
        new.period = self.byte()?;
        if new.flags & flag::VIBRATO != 0 {
            new.vibrato = self.take()?;
        }
        if new.flags & flag::SWAY != 0 {
            new.sway = self.take()?;
        }
        if new.sound & sound::FILTER != 0 {
            [new.cutoff, new.resonance, new.mix] = self.take()?;
        }
        Ok(new)
    }

    /// Goes through all of a song, and keeps it when there is a place for it.
    fn song(&mut self, mut into: Option<&mut Song>) -> Result<(), Fault> {
        let name = self.take()?;
        let [loop_start, loop_end] = self.take()?;
        let rows = self.number()?;
        let [speed, rate] = self.take()?;
        let positions = self.number()?;
        if !(1..=MOST_ROWS).contains(&rows) || !(1..=MOST_POSITIONS).contains(&positions) {
            return Err(wrong(Wrong::OutOfRange));
        }
        let mut order = [[0; VOICES]; MOST_POSITIONS as usize];
        for place in &mut order[..usize::from(positions)] {
            *place = self.take()?;
        }
        let size = Size { rows, patterns: self.byte()? };
        if !size.fits() {
            return Err(wrong(Wrong::TooMany));
        }
        if let Some(song) = &mut into {
            song.begin(size, positions);
            (song.name, song.loop_start, song.loop_end, song.speed, song.rate) =
                (name, loop_start, loop_end, speed, rate);
            (0..positions).zip(order).for_each(|(position, patterns)| song.set_at(position, patterns));
        }
        for (pattern, row) in (0..size.patterns).flat_map(|pattern| (0..rows).map(move |row| (pattern, row))) {
            let step = Step(self.take()?);
            if let Some(song) = &mut into {
                song.set_step(pattern, row, step);
            }
        }
        let instruments = self.byte()?;
        if !(1..=MOST_INSTRUMENTS).contains(&instruments) {
            return Err(wrong(Wrong::OutOfRange));
        }
        for _ in 0..instruments {
            let instrument = self.instrument()?;
            if let Some(song) = &mut into {
                song.push_instrument(instrument);
            }
        }
        Ok(())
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
    Source::open(&mut |from, into| files.read(name, from, into), INSTRUMENT_MARK)?.instrument()
}

/// The bytes of an instrument, one after the other.
struct Bytes {
    bytes: [u8; LARGEST],
    count: usize,
}

impl Bytes {
    fn add(&mut self, bytes: &[u8]) {
        if let Some(place) = self.bytes.get_mut(self.count..self.count + bytes.len()) {
            place.copy_from_slice(bytes);
            self.count += bytes.len();
        }
    }

    fn of(from: &Instrument) -> Self {
        let mut all = Self { bytes: [0; LARGEST], count: 0 };
        all.add(&from.name);
        all.add(&[from.wave]);
        all.add(&from.flags.to_le_bytes());
        all.add(&from.sound.to_le_bytes());
        all.add(&[from.base, from.finetune.cast_unsigned(), from.slide]);
        all.add(&[from.attack, from.decay, from.sustain, from.release, from.volume, from.width]);
        if from.sound & sound::RING != 0 {
            all.add(&[from.ring]);
        }
        if from.sound & sound::SYNC != 0 {
            all.add(&[from.sync]);
        }
        let is_step = |step: &u16| step & !program::TOGETHER != program::NOTHING;
        let steps = from.program.iter().rposition(is_step).map_or(0, |last| last + 1);
        all.add(&[steps as u8]);
        from.program[..steps].iter().for_each(|step| all.add(&step.to_le_bytes()));
        all.add(&[from.period]);
        if from.flags & flag::VIBRATO != 0 {
            all.add(&from.vibrato);
        }
        if from.flags & flag::SWAY != 0 {
            all.add(&from.sway);
        }
        if from.sound & sound::FILTER != 0 {
            all.add(&[from.cutoff, from.resonance, from.mix]);
        }
        all
    }

    fn iter(self) -> impl Iterator<Item = u8> {
        self.bytes.into_iter().take(self.count)
    }
}

fn song_bytes(song: &Song) -> impl Iterator<Item = u8> {
    let ([rows, rows_high], [positions, positions_high]) = (song.rows().to_le_bytes(), song.positions().to_le_bytes());
    let numbers = [song.loop_start, song.loop_end, rows, rows_high, song.speed, song.rate, positions, positions_high];
    let steps = (0..song.patterns()).flat_map(|pattern| song.pattern(pattern)).flat_map(|step| step.0);
    let instruments = song.instruments();
    SONG_MARK
        .iter()
        .copied()
        .chain([VERSION])
        .chain(song.name)
        .chain(numbers)
        .chain((0..song.positions()).flat_map(|position| song.at(position)))
        .chain([song.patterns()])
        .chain(steps)
        .chain([instruments.len() as u8])
        .chain(instruments.iter().flat_map(|instrument| Bytes::of(instrument).iter()))
}

fn save(files: &mut dyn Files, name: &str, over: Over, bytes: impl Iterator<Item = u8>) -> Result<(), Trouble> {
    let mut bytes = bytes.fuse();
    files.save(name, over, &mut |piece| piece.iter_mut().zip(bytes.by_ref()).map(|(place, byte)| *place = byte).count())
}

pub fn save_song(files: &mut dyn Files, name: &str, over: Over, song: &Song) -> Result<(), Trouble> {
    save(files, name, over, song_bytes(song))
}

pub fn save_instrument(files: &mut dyn Files, name: &str, over: Over, from: &Instrument) -> Result<(), Trouble> {
    let mark = INSTRUMENT_MARK.iter().copied().chain([VERSION]);
    save(files, name, over, mark.chain(Bytes::of(from).iter()))
}

/// Keeps a song that was not saved, with the name of its file after it, if it has one.
pub fn keep(files: &mut dyn Files, song: &Song, file: Option<&Line>) -> Result<(), Trouble> {
    let name = file.map_or("", Line::as_str).bytes();
    save(files, KEPT, Over::Itself, song_bytes(song).chain([name.len() as u8]).chain(name))
}

pub fn has_kept(files: &mut dyn Files) -> bool {
    files.size(KEPT).is_ok()
}

/// The song that was kept, if there is one, and the file that it is a change of.
pub fn read_kept(files: &mut dyn Files, song: &mut Song) -> Result<Option<Line>, Fault> {
    load_song(files, KEPT, song)?;
    let mut read = |from, into: &mut [u8]| files.read(KEPT, from, into);
    let mut source = Source::open(&mut read, SONG_MARK)?;
    source.song(None)?;
    let mut name = [0; 255];
    let name = &mut name[..usize::from(source.byte()?)];
    for byte in &mut *name {
        *byte = source.byte()?;
    }
    let mut file = Line::default();
    let is_whole = str::from_utf8(name).is_ok_and(|name| name.chars().all(|letter| file.push(letter)));
    Ok((is_whole && !name.is_empty()).then_some(file))
}

pub fn forget_kept(files: &mut dyn Files) -> Result<(), Trouble> {
    match files.delete(KEPT) {
        Err(Trouble::Gone) => Ok(()),
        done => done,
    }
}

/// Whether the sound is for a pin, and not for the speaker. Momentum's app has it on the pin until somebody chooses.
pub fn is_on_pin(files: &mut dyn Files) -> bool {
    let mut text = [0; 64];
    let Ok(count) = files.read(SETTINGS, 0, &mut text) else { return false };
    let words = str::from_utf8(&text[..count]).ok().and_then(|text| text.lines().next()?.split_once('='));
    words.is_some_and(|(key, value)| key.trim() == "external_audio" && value.trim() == "true")
}

pub fn save_is_on_pin(files: &mut dyn Files, is_on_pin: bool) -> Result<(), Trouble> {
    let text = if is_on_pin { "external_audio = true\n" } else { "external_audio = false\n" };
    save(files, SETTINGS, Over::Itself, text.bytes())
}

/// The song in these bytes, and the bytes that it is saved as.
#[cfg(test)]
pub fn read_and_save(bytes: &[u8]) -> (Song, Vec<u8>) {
    let mut song = Song::default();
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
    song_bytes(song).collect()
}
