// SPDX-License-Identifier: GPL-3.0-only

//! Plays a song: the notes, the effects and the programs of the instruments, tick by tick. It follows the tracker
//! engine of LTVA's app closely (NOTICE), with its order of things and its corners, because songs were made by ear with
//! them.

use oxiflipper_synth::{FULL, Mix, RATE, Source, Synth, VOICES, Wave, triangle};

use crate::song::{HIGHEST, Instrument, MIDDLE, Note, PROGRAM, Song, Step, flag, program, sound};

/// Where vibrato and the movement of the pulse begin with a key: in the middle, on the way up.
const MIDDLE_OF_SWING: u32 = 1 << 29;
const WIDEST: u16 = 0xfff;
const HIGHEST_CUTOFF: u16 = 0x7ff;
/// A program jumps back this often in a tick at most. Momentum's engine does not come back from some that go round.
const MOST_JUMPS: usize = 4 * PROGRAM;

/// What a voice does with the song, beside what the synthesizer knows of it.
#[derive(Clone)]
struct Track {
    instrument: Option<u8>,
    is_playing: bool,
    has_program: bool,
    vibrates: bool,
    sways: bool,
    /// Notes are in 256ths of a semitone.
    note: u16,
    target: u16,
    last: u16,
    /// An arpeggio of notes, and not of steps from the note.
    fixed: Option<u16>,
    detune: i16,
    arpeggio: u8,
    /// What the pattern gives to the arpeggio of the program.
    given: [u8; 2],
    volume: u8,
    /// Of the program: the ticks of this step, the step, how often the loop went, and the ticks for each step.
    counter: u8,
    step: u8,
    laps: u8,
    period: u8,
    cutoff: u16,
    resonance: u16,
    vibrato: Swing,
    sway: Swing,
    width: u16,
    slide: u8,
}

impl Track {
    const NEW: Self = Self {
        instrument: None,
        is_playing: false,
        has_program: false,
        vibrates: false,
        sways: false,
        note: 0,
        target: 0,
        last: 0,
        fixed: None,
        detune: 0,
        arpeggio: 0,
        given: [0; 2],
        volume: 0,
        counter: 0,
        step: 0,
        laps: 0,
        period: 0,
        cutoff: 0,
        resonance: 0,
        vibrato: Swing::STILL,
        sway: Swing::STILL,
        width: 0,
        slide: 0,
    };
}

/// Something that goes up and down by itself.
#[derive(Clone)]
struct Swing {
    speed: u8,
    depth: u8,
    delay: u8,
    at: u32,
}

impl Swing {
    const STILL: Self = Self { speed: 0, depth: 0, delay: 0, at: 0 };

    fn set(&mut self, [speed, depth, delay]: [u8; 3]) {
        (self.speed, self.depth, self.delay) = (speed, depth, delay);
    }

    /// Both digits of an effect.
    fn set_by(&mut self, value: u8) {
        (self.speed, self.depth) = (value & 0xf0, value << 4);
    }

    /// Goes on by a tick, and gives how far it is from the middle.
    fn swing(&mut self, by: u32, part: i32) -> i32 {
        if self.delay > 0 {
            self.delay -= 1;
            return 0;
        }
        self.at = self.at.wrapping_add(u32::from(self.speed) << by);
        (triangle(self.at >> 9) as i32 - 0x8000) * i32::from(self.depth) / part
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plays {
    Nothing,
    Song,
    /// One instrument, for as long as a key is down.
    Key,
}

pub struct Player {
    synth: Synth,
    tracks: [Track; VOICES],
    pub muted: [bool; VOICES],
    pub plays: Plays,
    pub position: u16,
    pub row: u16,
    tick: u8,
    /// The song has its own, and effects change these while it plays.
    pub speed: u8,
    pub rate: u8,
    /// Up to 255, where 128 leaves everything as it is.
    pub master: u8,
    /// How often the pattern loop goes back.
    laps: Option<u8>,
    /// A tick comes each time that this gets to [`RATE`].
    until_tick: u32,
}

/// The volume that a voice gets, of its own and of the whole. More than 255 goes round, as in Momentum's engine.
fn mixed(volume: u8, master: u8) -> u8 {
    (u32::from(volume) * u32::from(master) / u32::from(FULL)) as u8
}

/// A note of a pattern as this instrument plays it.
fn tuned(note: u8, instrument: &Instrument) -> u16 {
    let semitones = i32::from(note) + i32::from(instrument.base) - i32::from(MIDDLE);
    (semitones * 256 + i32::from(instrument.finetune)) as u16
}

impl Player {
    pub const NEW: Self = Self {
        synth: Synth::new(),
        tracks: [Track::NEW; VOICES],
        muted: [false; VOICES],
        plays: Plays::Nothing,
        position: 0,
        row: 0,
        tick: 0,
        speed: 6,
        rate: 50,
        master: FULL,
        laps: None,
        until_tick: 0,
    };

    /// From the row where it is. Who is muted stays so.
    pub fn play(&mut self, song: &Song) {
        self.begin(Plays::Song, song.rate);
        self.speed = song.speed;
    }

    fn begin(&mut self, plays: Plays, rate: u8) {
        (self.synth, self.tracks) = (Synth::new(), [Track::NEW; VOICES]);
        (self.plays, self.tick, self.laps, self.rate) = (plays, 0, None, rate);
        // The first tick is right away.
        self.until_tick = RATE;
    }

    pub fn stop(&mut self) {
        self.plays = Plays::Nothing;
        self.synth = Synth::new();
    }

    /// The key of an instrument goes down.
    pub fn press(&mut self, instrument: u8, note: u8, song: &Song) {
        self.begin(Plays::Key, song.rate);
        self.trigger(0, instrument, u16::from(note) << 8, song);
    }

    /// The key comes up, and the instrument sounds until it is over.
    pub fn lift(&mut self) {
        self.synth.voices[0].envelope.lift();
    }

    fn is_sounding(&self) -> bool {
        self.plays == Plays::Song || self.synth.voices.iter().any(|voice| voice.envelope.is_open())
    }

    /// The next samples, and how many there are until nothing is heard any more.
    pub fn fill(&mut self, song: &Song, into: &mut [i16]) -> usize {
        for (count, place) in into.iter_mut().enumerate() {
            let Some(sum) = self.next(song) else { return count };
            // Four voices at their loudest are just as loud as a sample can be.
            *place = (sum >> 2).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        }
        into.len()
    }

    /// All voices together, or none when it is over.
    fn next(&mut self, song: &Song) -> Option<i32> {
        if self.until_tick >= RATE {
            self.until_tick -= RATE;
            self.advance(song);
            if !self.is_sounding() {
                self.plays = Plays::Nothing;
                return None;
            }
        }
        self.until_tick += u32::from(self.rate.max(1));
        Some(self.synth.sample())
    }

    /// Who hears one instrument wants to hear it, whoever is muted in the song.
    fn is_muted(&self, voice: usize) -> bool {
        self.muted[voice] && self.plays == Plays::Song
    }

    /// One tick.
    fn advance(&mut self, song: &Song) {
        let is_song = match self.plays {
            // What sounds after the end of the song only fades.
            Plays::Nothing => return,
            Plays::Song => true,
            Plays::Key => false,
        };
        for voice in 0..VOICES {
            if is_song {
                self.read_step(voice, song);
            }
            self.advance_voice(voice, song);
        }
        if is_song {
            self.tick = self.tick.saturating_add(1);
            if self.tick >= self.speed {
                self.next_row(song);
            }
        }
    }

    fn step_of(&self, voice: usize, song: &Song) -> Step {
        song.step(song.at(self.position)[voice], self.row)
    }

    fn read_step(&mut self, voice: usize, song: &Song) {
        let step = self.step_of(voice, song);
        let command = step.command();
        let delay = if command & 0x7ff0 == 0x0ed0 { command as u8 & 0xf } else { 0 };
        if self.tick == delay {
            self.read_note(voice, step, song);
        }
        let track = &self.tracks[voice];
        if let (Some(volume), false) = (step.volume(), self.is_muted(voice)) {
            self.synth.voices[voice].envelope.volume = (u16::from(track.volume) * u16::from(volume) / 31) as u8;
        }
        if track.instrument.is_some() && command != 0 {
            if command & 0x7f00 == 0 {
                self.tracks[voice].given = [command as u8 >> 4, command as u8 & 0xf];
            } else {
                self.command(voice, command, self.tick, false, song);
            }
        }
        if self.is_muted(voice) {
            self.synth.voices[voice].envelope.volume = 0;
        }
    }

    fn read_note(&mut self, voice: usize, step: Step, song: &Song) {
        let track = &mut self.tracks[voice];
        let sounding = &mut self.synth.voices[voice].envelope;
        let given = step.instrument();
        let number = match given {
            None => track.instrument,
            Some(number) => {
                let number = song.instrument(number).map(|_| number);
                track.instrument = number.or(track.instrument);
                number
            }
        };
        match step.note() {
            Note::Nothing => {}
            Note::Release => sounding.lift(),
            Note::Cut => {
                sounding.lift();
                (sounding.volume, track.volume) = (0, 0);
            }
            Note::Key(key) => {
                let Some((number, instrument)) = number.and_then(|number| Some((number, song.instrument(number)?)))
                else {
                    return;
                };
                let (volume, note) = (sounding.volume, tuned(key, instrument));
                match step.command() >> 8 {
                    0x03 => {
                        if instrument.flags & flag::PRESSES_ON_SLIDE != 0 {
                            let from = track.note;
                            self.trigger(voice, number, u16::from(key) << 8, song);
                            self.tracks[voice].note = from;
                        }
                        let track = &mut self.tracks[voice];
                        (track.target, track.slide) = (note, step.command() as u8);
                    }
                    0x21 => (track.note, track.target, track.last) = (note, note, note),
                    _ => self.trigger(voice, number, u16::from(key) << 8, song),
                }
                if given.is_none() {
                    self.synth.voices[voice].envelope.volume = volume;
                }
            }
        }
    }

    /// The key of an instrument goes down in this voice.
    fn trigger(&mut self, voice: usize, number: u8, note: u16, song: &Song) {
        let Some(instrument) = song.instrument(number) else { return };
        let (track, voice) = (&mut self.tracks[voice], &mut self.synth.voices[voice]);
        let has = |flag| instrument.flags & flag != 0;
        let sounds = |flag| instrument.sound & flag != 0;

        (track.instrument, track.is_playing) = (Some(number), true);
        track.period = instrument.period;
        track.has_program = !has(flag::KEEPS_PROGRAM) && instrument.period > 0;
        if track.has_program {
            (track.counter, track.laps, track.step) = (0, 1, 0);
        }
        (track.vibrates, track.sways) = (has(flag::VIBRATO), has(flag::SWAY));
        (track.arpeggio, track.fixed, track.given) = (0, None, [0; 2]);
        track.note = note.wrapping_add(tuned(0, instrument));
        (track.last, track.target) = (track.note, track.note);
        if track.vibrates {
            track.vibrato.set(instrument.vibrato);
        }
        if track.sways {
            track.sway.set(instrument.sway);
        }
        track.slide = instrument.slide;
        track.volume = mixed(instrument.volume, self.master);

        voice.wave = Wave(instrument.wave);
        voice.set_note(track.note);
        if sounds(sound::STARTS_ANEW) {
            (track.vibrato.at, track.sway.at) = (MIDDLE_OF_SWING, MIDDLE_OF_SWING);
            voice.restart();
        }
        if has(flag::SETS_FILTER) {
            (track.cutoff, track.resonance) = (u16::from(instrument.cutoff) << 3, u16::from(instrument.resonance));
            voice.filter.clear();
            voice.filter.set(track.cutoff, track.resonance);
        }
        voice.is_filtered = sounds(sound::FILTER);
        if voice.is_filtered {
            voice.mix = Mix::from_byte(instrument.mix);
        }
        if has(flag::SETS_WIDTH) {
            track.width = u16::from(instrument.width) << 4;
            voice.width = track.width;
        }
        (voice.is_ringing, voice.ring) = (sounds(sound::RING), Source::from_byte(instrument.ring));
        (voice.is_synced, voice.sync) = (sounds(sound::SYNC), Source::from_byte(instrument.sync));
        let envelope = &mut voice.envelope;
        envelope.set_attack(instrument.attack);
        envelope.set_decay(instrument.decay);
        envelope.sustain = instrument.sustain;
        envelope.set_release(instrument.release);
        envelope.volume = track.volume;
        envelope.press();
    }

    /// What goes on in a voice by itself: slides, the program, vibrato and the pulse.
    fn advance_voice(&mut self, voice: usize, song: &Song) {
        if self.tracks[voice].is_playing {
            let track = &mut self.tracks[voice];
            // Momentum's engine means to do something else here, and what comes of it is heard: no vibrato after the end.
            track.vibrates &= self.synth.voices[voice].envelope.is_open();
            let (way, step) = (track.note.abs_diff(track.target), u16::from(track.slide) * 4);
            if track.note < track.target {
                track.note += way.min(step);
            } else {
                track.note -= way.min(step);
            }
            if track.has_program {
                let is_last = u16::from(track.counter) + 1 >= u16::from(track.period);
                self.run_program(voice, is_last, song);
                let track = &mut self.tracks[voice];
                track.counter = if is_last { 0 } else { track.counter.wrapping_add(1) };
            }

            let track = &mut self.tracks[voice];
            let vibrato = if track.vibrates { track.vibrato.swing(21, 256 * 128) } else { 0 };
            let sway = if track.sways { track.sway.swing(20, 256 * 16) } else { 0 };
            let synth = &mut self.synth.voices[voice];
            synth.width = (i32::from(track.width) + sway).clamp(0, i32::from(WIDEST)) as u16;
            // Notes from 128 on are under all others, as Momentum's engine counts them.
            let note = i32::from(track.fixed.unwrap_or(track.note).cast_signed())
                + vibrato
                + i32::from(track.arpeggio) * 256
                + i32::from(track.detune);
            synth.set_note(note.clamp(0, i32::from(HIGHEST) * 256) as u16);
        }
        if self.is_muted(voice) {
            self.synth.voices[voice].envelope.volume = 0;
        }
    }

    /// `is_last` is whether the next tick is for the next step.
    fn run_program(&mut self, voice: usize, is_last: bool, song: &Song) {
        let Some(instrument) = self.tracks[voice].instrument.and_then(|number| song.instrument(number)) else { return };
        let steps = &instrument.program;
        let mut at = usize::from(self.tracks[voice].step) % PROGRAM;
        let mut visited = [false; PROGRAM];
        for _ in 0..MOST_JUMPS {
            let step = steps[at];
            let command = step & 0x7fff;
            let kind = step & 0x7f00;
            let mut is_short_loop = false;
            match (command, kind) {
                (program::END, _) => {
                    self.tracks[voice].has_program = false;
                    return;
                }
                (program::NOTHING, _) => {}
                (_, program::JUMP) => {
                    if visited[at] {
                        return;
                    }
                    visited[at] = true;
                    at = usize::from(step) % PROGRAM;
                    continue;
                }
                (_, program::LOOP) => {}
                (_, program::LOOP_END) => {
                    let track = &mut self.tracks[voice];
                    if track.laps == step as u8 {
                        if is_last {
                            track.laps = 1;
                        }
                    } else {
                        if is_last {
                            track.laps = track.laps.wrapping_add(1);
                        }
                        let mut length = 0;
                        while steps[at] & 0x7f00 != program::LOOP && at > 0 {
                            at -= 1;
                            length += u8::from(steps[at] & program::TOGETHER == 0);
                        }
                        is_short_loop = length <= 1;
                        // The loop begins again at this step, and not after it.
                        at = (at + PROGRAM - 1) % PROGRAM;
                    }
                }
                _ => self.command(voice, command, self.tracks[voice].counter, true, song),
            }
            at = (at + 1) % PROGRAM;
            let goes_on = step & program::TOGETHER != 0 || kind == program::LOOP;
            if !goes_on || command == program::NOTHING || is_short_loop {
                break;
            }
        }
        if is_last {
            self.tracks[voice].step = at as u8;
        }
    }

    /// An effect. Some are for the first tick of a row, or of a step of a program, and others for each of them.
    fn command(&mut self, number: usize, command: u16, tick: u8, is_program: bool, song: &Song) {
        let is_muted = self.is_muted(number);
        let (track, voice) = (&mut self.tracks[number], &mut self.synth.voices[number]);
        let value = command as u8;
        let digit = value & 0xf;
        let is_first = tick == 0;
        let volume = |track: &Track| mixed(track.volume, self.master);
        match command >> 8 {
            0x00 if is_first => {
                if track.fixed.take().is_some() {
                    track.note = track.last;
                }
                track.arpeggio = match value {
                    0xf0 => track.given[0],
                    0xf1 => track.given[1],
                    value => value,
                };
            }
            0x01 => track.bend(i32::from(value) * 4),
            0x02 => track.bend(-i32::from(value) * 4),
            0x04 if is_first => {
                track.vibrates = value != 0;
                if track.vibrates {
                    track.vibrato.set_by(value);
                }
            }
            0x05 if is_first => {
                track.sways = value != 0;
                if track.sways {
                    track.sway.set_by(value);
                }
            }
            0x06 if is_first => track.width = u16::from(value) << 4,
            0x07 => track.width = track.width.saturating_sub(u16::from(value)),
            0x08 => track.width = (track.width + u16::from(value)).min(WIDEST),
            0x09 if is_first => {
                track.cutoff = u16::from(value) << 3;
                voice.filter.set(track.cutoff, track.resonance);
            }
            0x0a if !is_muted => {
                track.quieter(digit);
                track.louder(value >> 4);
                voice.envelope.volume = volume(track);
            }
            0x0b if is_first => voice.wave = Wave(value & 0x3f),
            0x0c if is_first && !is_muted => {
                track.volume = value;
                voice.envelope.volume = volume(track);
            }
            0x0e => match value >> 4 {
                0x0 if is_first => voice.is_filtered = digit != 0,
                0x1 if is_first => track.bend(i32::from(digit)),
                0x2 if is_first => track.bend(-i32::from(digit)),
                0x3 if is_first => voice.mix = Mix::from_byte(digit),
                0x9 if digit > 0 && tick.is_multiple_of(digit) => {
                    let volumes = (track.volume, voice.envelope.volume);
                    if let (Some(instrument), last) = (track.instrument, track.last) {
                        self.trigger(number, instrument, last, song);
                        (self.tracks[number].volume, self.synth.voices[number].envelope.volume) = volumes;
                    }
                }
                0xa if is_first => {
                    track.quieter(digit);
                    voice.envelope.volume = volume(track);
                }
                0xb if is_first => {
                    track.louder(digit);
                    voice.envelope.volume = volume(track);
                }
                0xc if digit <= tick => (voice.envelope.volume, track.volume) = (0, 0),
                0xf if tick == digit => voice.restart(),
                _ => {}
            },
            0x0f if is_first && is_program => track.period = value,
            0x0f if is_first => self.speed = value,
            0x10 => {
                track.cutoff = (track.cutoff + u16::from(value)).min(HIGHEST_CUTOFF);
                voice.filter.set(track.cutoff, track.resonance);
            }
            0x11 => {
                track.cutoff = track.cutoff.saturating_sub(u16::from(value));
                voice.filter.set(track.cutoff, track.resonance);
            }
            0x12 if is_first => {
                track.resonance = u16::from(value);
                voice.filter.set(track.cutoff, track.resonance);
            }
            0x13 => {
                track.resonance = (track.resonance + u16::from(value)).min(0xff);
                voice.filter.set(track.cutoff, track.resonance);
            }
            0x14 => {
                track.resonance = track.resonance.saturating_sub(u16::from(value));
                voice.filter.set(track.cutoff, track.resonance);
            }
            0x15 if is_first => voice.envelope.set_attack(value),
            0x16 if is_first => voice.envelope.set_decay(value),
            0x17 if is_first => voice.envelope.sustain = value,
            0x18 if is_first => voice.envelope.set_release(value),
            0x19 if is_first => (track.counter, track.laps, track.period, track.step) = (0, 0, 0, 0),
            0x1a if is_first && value > 0 => self.rate = value,
            0x1b if is_first => voice.ring = Source::from_byte(value),
            0x1c if is_first => voice.sync = Source::from_byte(value),
            0x1d => track.bend(i32::from(value) * 256),
            0x1e => track.bend(-i32::from(value) * 256),
            0x1f => track.detune = (i16::from(value) - 0x80) * 2,
            0x22 => (track.arpeggio, track.fixed) = (0, Some(u16::from(value) << 8)),
            0x23 if tick == value => voice.envelope.lift(),
            _ => {}
        }
    }

    fn next_row(&mut self, song: &Song) {
        let mut stays = true;
        for voice in 0..VOICES {
            // The row may be another one by now, because of the voice before.
            let command = self.step_of(voice, song).command();
            if command & 0x7ff0 == 0x0e60 && command & 0xf != 0 {
                self.go_back(song.at(self.position)[voice], command as u8 & 0xf, song);
            }
            if command & 0x7f00 == 0x0d00 {
                (self.position, self.row, stays) = (self.position + 1, 0, false);
                if self.position >= song.positions() {
                    return self.end(song);
                }
            }
        }
        if stays {
            self.row += 1;
        }
        self.tick = 0;
        if self.row >= song.rows() {
            self.row = 0;
            let is_loop = song.has_loop() && self.position == u16::from(song.loop_end);
            self.position = if is_loop { u16::from(song.loop_start) } else { self.position + 1 };
            if self.position >= song.positions() {
                self.end(song);
            }
        }
    }

    /// The end of a loop within a pattern.
    fn go_back(&mut self, pattern: u8, times: u8, song: &Song) {
        let left = self.laps.map_or(times, |laps| laps - 1);
        self.laps = Some(left).filter(|left| *left > 0);
        let start = (0..=self.row).rev().find(|row| song.step(pattern, *row).command() == 0x0e60);
        if let (Some(start), true) = (start, left > 0) {
            // The row after this one is next, so a loop that begins at the first row leaves it out, as Momentum's does.
            self.row = start.saturating_sub(1);
        }
    }

    /// The song is over. It stays at its last row, and what sounds ends as with keys that come up.
    fn end(&mut self, song: &Song) {
        self.plays = Plays::Nothing;
        (self.position, self.row) = (song.positions() - 1, song.rows() - 1);
        self.synth.voices.iter_mut().for_each(|voice| voice.envelope.lift());
    }
}

impl Track {
    /// Up or down, and no further than there are notes. A slide ends with it.
    fn bend(&mut self, by: i32) {
        self.note = (i32::from(self.note) + by).clamp(0, 0xffff) as u16;
        self.target = self.note;
    }

    fn quieter(&mut self, by: u8) {
        let volume = self.volume.wrapping_sub(by);
        // Over the loudest one it was under 0, or it was too loud before.
        self.volume = if volume > FULL { 0 } else { volume };
    }

    fn louder(&mut self, by: u8) {
        self.volume = self.volume.wrapping_add(by).min(FULL);
    }
}

#[cfg(test)]
mod tests;
