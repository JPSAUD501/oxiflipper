// SPDX-License-Identifier: GPL-3.0-only

//! A song as Flizzer Tracker has it: patterns of steps, the order in which they are played, and the instruments.

use oxiflipper_synth::VOICES;

pub const MOST_ROWS: u16 = 256;
pub const MOST_POSITIONS: u16 = 256;
pub const MOST_INSTRUMENTS: u8 = 31;
/// The steps of all patterns together: 144 patterns with 64 rows. Every other one of them is in the memory of the app
/// all the time, so this is what makes a song too large.
pub const ROOM: usize = 9_216;

pub const SONG_LETTERS: usize = 16;
pub const INSTRUMENT_LETTERS: usize = 13;

/// B-7.
pub const HIGHEST: u8 = 95;
/// C-4, which is how an instrument sounds by itself.
pub const MIDDLE: u8 = 48;

/// What the first column of a step says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Note {
    Nothing,
    /// The key comes up, and the sound ends as the instrument says.
    Release,
    /// The sound ends at once.
    Cut,
    /// In semitones from C-0 on.
    Key(u8),
}

/// One row of one pattern, as it is in a file. The instrument and the volume have five bits, and the fifth ones are
/// where the note and the command have none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Step(pub [u8; 4]);

const NO_VALUE: u8 = 31;

impl Step {
    pub const EMPTY: Self = Self([0xff, 0xff, 0x00, 0x80]);

    pub const fn note(self) -> Note {
        match self.0[0] & 0x7f {
            127 => Note::Nothing,
            126 => Note::Release,
            125 => Note::Cut,
            key => Note::Key(key),
        }
    }

    pub fn set_note(&mut self, note: Note) {
        let note = match note {
            Note::Nothing => 127,
            Note::Release => 126,
            Note::Cut => 125,
            Note::Key(key) => key.min(HIGHEST),
        };
        self.0[0] = self.0[0] & 0x80 | note;
    }

    pub fn instrument(self) -> Option<u8> {
        Some((self.0[0] & 0x80) >> 3 | self.0[1] >> 4).filter(|value| *value != NO_VALUE)
    }

    pub fn set_instrument(&mut self, instrument: Option<u8>) {
        let instrument = instrument.unwrap_or(NO_VALUE);
        self.0[0] = self.0[0] & 0x7f | (instrument & 0x10) << 3;
        self.0[1] = self.0[1] & 0x0f | instrument << 4;
    }

    /// From 0 to 30, where nothing is as loud as the instrument is.
    pub fn volume(self) -> Option<u8> {
        Some((self.0[3] & 0x80) >> 3 | self.0[1] & 0x0f).filter(|value| *value != NO_VALUE)
    }

    pub fn set_volume(&mut self, volume: Option<u8>) {
        let volume = volume.unwrap_or(NO_VALUE);
        self.0[3] = self.0[3] & 0x7f | (volume & 0x10) << 3;
        self.0[1] = self.0[1] & 0xf0 | volume & 0x0f;
    }

    /// The number of the effect and its value. 0 is none.
    pub const fn command(self) -> u16 {
        u16::from_le_bytes([self.0[2], self.0[3] & 0x7f])
    }

    pub fn set_command(&mut self, command: u16) {
        let [value, effect] = command.to_le_bytes();
        self.0[2] = value;
        self.0[3] = self.0[3] & 0x80 | effect & 0x7f;
    }
}

/// What an instrument says beside its numbers. Bits that nobody knows stay as they are.
pub mod flag {
    pub const VIBRATO: u16 = 1;
    /// The pulse gets wider and narrower by itself.
    pub const SWAY: u16 = 2;
    pub const KEEPS_PROGRAM: u16 = 4;
    pub const SETS_FILTER: u16 = 8;
    pub const SETS_WIDTH: u16 = 16;
    pub const PRESSES_ON_SLIDE: u16 = 32;
}

/// The same for the synthesizer.
pub mod sound {
    pub const FILTER: u16 = 1;
    pub const RING: u16 = 4;
    pub const SYNC: u16 = 8;
    pub const STARTS_ANEW: u16 = 16;
}

pub const PROGRAM: usize = 16;

/// The commands that there are only in a program.
pub mod program {
    pub const LOOP: u16 = 0x7d00;
    pub const LOOP_END: u16 = 0x7e00;
    pub const JUMP: u16 = 0x7f00;
    pub const NOTHING: u16 = 0x7ffe;
    pub const END: u16 = 0x7fff;
    /// This step and the next one are done at once.
    pub const TOGETHER: u16 = 0x8000;
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Instrument {
    pub name: [u8; INSTRUMENT_LETTERS + 1],
    pub wave: u8,
    pub flags: u16,
    pub sound: u16,
    pub base: u8,
    pub finetune: i8,
    pub slide: u8,
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    pub release: u8,
    pub volume: u8,
    pub width: u8,
    pub ring: u8,
    pub sync: u8,
    pub program: [u16; PROGRAM],
    /// In ticks for each step. 0 is no program.
    pub period: u8,
    pub vibrato: [u8; 3],
    pub sway: [u8; 3],
    pub cutoff: u8,
    pub resonance: u8,
    pub mix: u8,
}

impl Instrument {
    pub const NEW: Self = Self {
        name: [0; INSTRUMENT_LETTERS + 1],
        wave: 2,
        flags: flag::SETS_FILTER | flag::SETS_WIDTH | flag::VIBRATO,
        sound: sound::STARTS_ANEW,
        base: MIDDLE,
        finetune: 0,
        slide: 0,
        attack: 4,
        decay: 0x28,
        sustain: 0,
        release: 0,
        volume: 0x80,
        width: 0x80,
        ring: 0,
        sync: 0,
        program: [program::NOTHING; PROGRAM],
        period: 1,
        vibrato: [0x60, 0x20, 0x20],
        sway: [0; 3],
        cutoff: 0xd0,
        resonance: 0,
        mix: 1,
    };

    pub fn name(&self) -> &str {
        text(&self.name)
    }
}

/// What is before the first zero. The keyboard of Momentum only gives these letters, so others are of no text.
pub fn text(name: &[u8]) -> &str {
    let end = name.iter().position(|byte| !(b' '..=b'~').contains(byte)).unwrap_or(name.len());
    str::from_utf8(&name[..end]).unwrap_or_default()
}

/// A name as both firmwares can show it: in capitals, and with no accents.
pub fn named<const BYTES: usize>(text: &str) -> [u8; BYTES] {
    let mut name = [0; BYTES];
    let letters = text.chars().map(|letter| match letter {
        'á' | 'à' | 'â' | 'ã' | 'Á' | 'À' | 'Â' | 'Ã' => b'A',
        'é' | 'ê' | 'É' | 'Ê' => b'E',
        'í' | 'Í' => b'I',
        'ó' | 'ô' | 'õ' | 'Ó' | 'Ô' | 'Õ' => b'O',
        'ú' | 'ü' | 'Ú' | 'Ü' => b'U',
        'ç' | 'Ç' => b'C',
        ' '..='~' => letter.to_ascii_uppercase() as u8,
        _ => b'?',
    });
    // The last byte says that the name is over.
    name[..BYTES - 1].iter_mut().zip(letters).for_each(|(place, letter)| *place = letter);
    name
}

#[derive(Clone)]
pub struct Song {
    pub name: [u8; SONG_LETTERS + 1],
    /// Positions of the order. With both at 0 the song has an end.
    pub loop_start: u8,
    pub loop_end: u8,
    /// Ticks for each row.
    pub speed: u8,
    /// Ticks in a second.
    pub rate: u8,
    rows: u16,
    order: [[u8; VOICES]; MOST_POSITIONS as usize],
    positions: u16,
    patterns: u8,
    instruments: [Instrument; MOST_INSTRUMENTS as usize],
    instrument_count: u8,
    /// One pattern after the other, with `rows` of them each.
    steps: [Step; ROOM],
}

/// How large a song is, which is known before the rest of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    pub rows: u16,
    pub patterns: u8,
}

impl Size {
    pub fn fits(self) -> bool {
        usize::from(self.rows) * usize::from(self.patterns) <= ROOM
    }
}

impl Song {
    pub const NEW: Self = {
        let mut order = [[0; VOICES]; MOST_POSITIONS as usize];
        order[0] = [1, 2, 3, 4];
        Self {
            name: [0; SONG_LETTERS + 1],
            loop_start: 0,
            loop_end: 0,
            speed: 6,
            rate: 50,
            rows: 64,
            order,
            positions: 1,
            patterns: 5,
            instruments: [Instrument::NEW; MOST_INSTRUMENTS as usize],
            instrument_count: 1,
            steps: [Step::EMPTY; ROOM],
        }
    };

    pub fn name(&self) -> &str {
        text(&self.name)
    }

    pub const fn size(&self) -> Size {
        Size { rows: self.rows, patterns: self.patterns }
    }

    pub const fn rows(&self) -> u16 {
        self.rows
    }

    pub const fn patterns(&self) -> u8 {
        self.patterns
    }

    pub const fn positions(&self) -> u16 {
        self.positions
    }

    pub const fn has_loop(&self) -> bool {
        self.loop_start != 0 || self.loop_end != 0
    }

    /// Empty, with patterns of this many rows. What comes from a file goes in after this.
    pub(crate) fn begin(&mut self, rows: u16, positions: u16) {
        (self.rows, self.patterns, self.positions) = (rows, 0, positions);
        self.instrument_count = 0;
        self.steps.fill(Step::EMPTY);
        self.order.fill([0; VOICES]);
    }

    /// Right after [`Song::begin`], when all of them are empty.
    pub(crate) const fn set_patterns(&mut self, patterns: u8) {
        self.patterns = patterns;
    }

    pub fn clear(&mut self) {
        self.begin(64, 1);
        self.set_patterns(5);
        self.order[0] = [1, 2, 3, 4];
        (self.name, self.loop_start, self.loop_end) = ([0; SONG_LETTERS + 1], 0, 0);
        (self.speed, self.rate) = (6, 50);
        self.push_instrument(Instrument::NEW);
    }

    fn place(&self, pattern: u8, row: u16) -> Option<usize> {
        let is_there = pattern < self.patterns && row < self.rows;
        is_there.then(|| usize::from(pattern) * usize::from(self.rows) + usize::from(row))
    }

    /// A pattern that is not there is empty. The order of a file may ask for one.
    pub fn step(&self, pattern: u8, row: u16) -> Step {
        self.place(pattern, row).map_or(Step::EMPTY, |place| self.steps[place])
    }

    pub fn set_step(&mut self, pattern: u8, row: u16, step: Step) {
        if let Some(place) = self.place(pattern, row) {
            self.steps[place] = step;
        }
    }

    pub fn pattern(&self, pattern: u8) -> &[Step] {
        self.place(pattern, 0).map_or(&[], |place| &self.steps[place..place + usize::from(self.rows)])
    }

    fn pattern_mut(&mut self, pattern: u8) -> &mut [Step] {
        let rows = usize::from(self.rows);
        self.place(pattern, 0).map_or(&mut [], |place| &mut self.steps[place..place + rows])
    }

    pub fn is_empty(&self, pattern: u8) -> bool {
        self.pattern(pattern).iter().all(|step| *step == Step::EMPTY)
    }

    pub fn clear_pattern(&mut self, pattern: u8) {
        self.pattern_mut(pattern).fill(Step::EMPTY);
    }

    pub fn copy_pattern(&mut self, from: u8, to: u8) {
        if let (Some(source), Some(place)) = (self.place(from, 0), self.place(to, 0)) {
            self.steps.copy_within(source..source + usize::from(self.rows), place);
        }
    }

    /// A new pattern after the last one, which has something in it, or it is as good as new itself.
    pub fn add_pattern(&mut self) -> Option<u8> {
        let new = self.patterns;
        // A file counts them in one byte.
        let size = Size { patterns: new.checked_add(1)?, ..self.size() };
        if !size.fits() || new > 0 && self.is_empty(new - 1) {
            return None;
        }
        self.patterns = size.patterns;
        self.clear_pattern(new);
        Some(new)
    }

    /// Whether something is lost when patterns have only this many rows.
    pub fn loses_with(&self, rows: u16) -> bool {
        let rest = |pattern| self.pattern(pattern).iter().skip(usize::from(rows)).any(|step| *step != Step::EMPTY);
        (0..self.patterns).any(rest)
    }

    /// Says whether there was room for it.
    pub fn set_rows(&mut self, rows: u16) -> bool {
        let rows = rows.clamp(1, MOST_ROWS);
        let size = Size { rows, ..self.size() };
        if !size.fits() {
            return false;
        }
        let (old, new) = (usize::from(self.rows), usize::from(rows));
        let stays = old.min(new);
        // Each goes to where nothing is that was not moved yet.
        let mut carry = |pattern: usize| {
            self.steps.copy_within(pattern * old..pattern * old + stays, pattern * new);
            if new > old {
                self.steps[pattern * new + stays..(pattern + 1) * new].fill(Step::EMPTY);
            }
        };
        if new > old {
            (0..usize::from(self.patterns)).rev().for_each(&mut carry);
        } else {
            (0..usize::from(self.patterns)).for_each(&mut carry);
        }
        self.rows = rows;
        true
    }

    /// Which patterns are played at this position.
    pub fn at(&self, position: u16) -> [u8; VOICES] {
        self.order.get(usize::from(position)).copied().unwrap_or_default()
    }

    pub fn set_at(&mut self, position: u16, patterns: [u8; VOICES]) {
        if let Some(place) = self.order.get_mut(usize::from(position)) {
            *place = patterns;
        }
    }

    /// Puts one after this position, with the same patterns. The loop stays around what it was around.
    pub fn repeat_position(&mut self, position: u16) -> bool {
        if self.positions >= MOST_POSITIONS || position >= self.positions {
            return false;
        }
        let (at, end) = (usize::from(position), usize::from(self.positions));
        self.order.copy_within(at..end, at + 1);
        self.positions += 1;
        if self.has_loop() {
            let moved = |point: u8| if u16::from(point) > position { point.saturating_add(1) } else { point };
            (self.loop_start, self.loop_end) = (moved(self.loop_start), moved(self.loop_end));
        }
        true
    }

    /// The last one stays, because a song has something to play.
    pub fn remove_position(&mut self, position: u16) -> bool {
        if self.positions <= 1 || position >= self.positions {
            return false;
        }
        let (at, end) = (usize::from(position), usize::from(self.positions));
        self.order.copy_within(at + 1..end, at);
        self.positions -= 1;
        self.order[end - 1] = [0; VOICES];
        if self.has_loop() {
            let last = (self.positions - 1) as u8;
            let moved = |point: u8| if u16::from(point) > position { point - 1 } else { point }.min(last);
            (self.loop_start, self.loop_end) = (moved(self.loop_start), moved(self.loop_end));
        }
        true
    }

    pub fn instruments(&self) -> &[Instrument] {
        &self.instruments[..usize::from(self.instrument_count)]
    }

    pub fn instrument(&self, number: u8) -> Option<&Instrument> {
        self.instruments().get(usize::from(number))
    }

    pub fn instrument_mut(&mut self, number: u8) -> Option<&mut Instrument> {
        self.instruments[..usize::from(self.instrument_count)].get_mut(usize::from(number))
    }

    pub(crate) fn push_instrument(&mut self, instrument: Instrument) {
        if let Some(place) = self.instruments.get_mut(usize::from(self.instrument_count)) {
            *place = instrument;
            self.instrument_count += 1;
        }
    }

    /// One that is as new: the last one when nobody changed it yet, or one more, if there is room for it.
    pub fn new_instrument(&mut self) -> Option<u8> {
        if self.instruments().last() != Some(&Instrument::NEW) {
            if self.instrument_count >= MOST_INSTRUMENTS {
                return None;
            }
            self.push_instrument(Instrument::NEW);
        }
        Some(self.instrument_count - 1)
    }

    /// How much of the room for patterns is taken, from 0 to 100.
    pub fn percent(&self) -> u32 {
        let used = u32::from(self.rows) * u32::from(self.patterns);
        (used * 100).div_ceil(ROOM as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_keep_their_rows_when_they_get_longer_and_shorter() {
        let mut song = Song::NEW;
        let mark = |pattern: u8, row: u16| Step([pattern, row as u8, 0, 0]);
        let all = |song: &Song| (0..song.patterns()).flat_map(move |pattern| (0..64).map(move |row| (pattern, row)));
        for (pattern, row) in all(&song).collect::<Vec<_>>() {
            song.set_step(pattern, row, mark(pattern, row));
        }
        assert!(song.set_rows(200) && !song.loses_with(64) && song.loses_with(63));
        assert!(all(&song).all(|(pattern, row)| song.step(pattern, row) == mark(pattern, row)));
        assert!((64..200).all(|row| song.step(2, row) == Step::EMPTY));
        assert!(song.set_rows(10));
        assert!((0..5).all(|pattern| (0..10).all(|row| song.step(pattern, row) == mark(pattern, row))));
    }

    #[test]
    fn the_loop_stays_around_the_same_positions() {
        let mut song = Song::NEW;
        (0..5).for_each(|_| assert!(song.repeat_position(0)));
        (song.loop_start, song.loop_end) = (2, 4);
        assert!(song.repeat_position(0) && (song.loop_start, song.loop_end) == (3, 5));
        assert!(song.repeat_position(4) && (song.loop_start, song.loop_end) == (3, 6));
        assert!(song.remove_position(3) && (song.loop_start, song.loop_end) == (3, 5));
        (0..4).for_each(|_| assert!(song.remove_position(3)));
        assert!(song.loop_end < song.positions() as u8);
    }
}
