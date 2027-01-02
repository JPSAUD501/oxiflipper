// SPDX-License-Identifier: GPL-3.0-only

//! The sound of Flizzer Tracker: four voices, each with its waves, an envelope, a filter, ring modulation and hard
//! sync, one sample at a time. It follows the sound engine of LTVA's app closely (NOTICE), so a song sounds here as it
//! does there. It knows nothing of songs, patterns or instruments: that is the tracker's, whose tests also compare
//! these samples with recorded ones.

#![no_std]
#![forbid(unsafe_code)]

mod envelope;
mod filter;
mod pitch;
mod wave;

pub use envelope::Envelope;
pub use filter::{Filter, Mix};
pub use wave::{Wave, triangle};

/// How many samples there are in a second.
pub const RATE: u32 = 44_100;
pub const VOICES: usize = 4;
/// As loud as an instrument is by itself. There is more, up to 255, and then the loudest parts are cut.
pub const FULL: u8 = 0x80;

/// The place in a wave goes round here.
const TURN: u32 = 1 << 22;
/// A wave goes from 0 to this.
const HEIGHT: i32 = 1 << 16;

/// Which voice another one listens to, for ring modulation and hard sync.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Itself,
    Voice(u8),
}

impl Source {
    /// As an instrument and a file have it, where 255 is the voice itself.
    pub const fn from_byte(byte: u8) -> Self {
        if byte == 0xff { Self::Itself } else { Self::Voice(byte) }
    }

    /// None is a voice that there is not. An effect can ask for one, and Momentum's engine then reads whatever is in
    /// memory there. Here nothing is modulated with it.
    fn of(self, own: usize) -> Option<usize> {
        match self {
            Self::Itself => Some(own),
            Self::Voice(voice) => Some(usize::from(voice)).filter(|voice| *voice < VOICES),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Voice {
    /// How far the wave goes in a sample. With 0 the voice is silent, and stands still.
    step: u32,
    at: u32,
    noise: u32,
    pub wave: Wave,
    /// Of the pulse, from 0 to 0xfff.
    pub width: u16,
    pub envelope: Envelope,
    pub filter: Filter,
    /// With the filter off, it keeps its place.
    pub is_filtered: bool,
    pub mix: Mix,
    pub is_ringing: bool,
    pub ring: Source,
    pub is_synced: bool,
    pub sync: Source,
    /// The wave went round in this sample.
    went_round: bool,
    /// The wave before the envelope, for whoever is modulated with it.
    output: i32,
}

impl Voice {
    const SILENT: Self = Self {
        step: 0,
        at: 0,
        noise: wave::SEED,
        wave: Wave::NONE,
        width: 0,
        envelope: Envelope::NEW,
        filter: Filter::NEW,
        is_filtered: false,
        mix: Mix::NONE,
        is_ringing: false,
        ring: Source::Voice(0),
        is_synced: false,
        sync: Source::Voice(0),
        went_round: false,
        output: 0,
    };

    /// The pitch, in 256ths of a semitone from C-0 on. What is over B-7 is B-7.
    pub fn set_note(&mut self, note: u16) {
        self.step = pitch::step(note);
    }

    /// The wave starts again, and the noise is the same as after any other start.
    pub const fn restart(&mut self) {
        (self.at, self.noise) = (0, wave::SEED);
    }
}

#[derive(Clone, Debug)]
pub struct Synth {
    pub voices: [Voice; VOICES],
}

impl Default for Synth {
    fn default() -> Self {
        Self::new()
    }
}

impl Synth {
    pub const fn new() -> Self {
        Self { voices: [Voice::SILENT; VOICES] }
    }

    /// As a new one, where it is.
    pub fn silence(&mut self) {
        self.voices.iter_mut().for_each(|voice| *voice = Voice::SILENT);
    }

    /// The next sample. A voice at [`FULL`] goes to 32,768 on each side, so all four stay within 131,072, but for what
    /// a filter with much resonance or a volume over [`FULL`] adds.
    pub fn sample(&mut self) -> i32 {
        let mut sum = 0i32;
        for own in 0..VOICES {
            sum = sum.wrapping_add(self.sample_of(own));
        }
        sum
    }

    fn sample_of(&mut self, own: usize) -> i32 {
        let voice = &mut self.voices[own];
        if voice.step == 0 {
            return 0;
        }
        let before = voice.at;
        let after = before + voice.step;
        voice.went_round = after > TURN;
        voice.at = after & (TURN - 1);
        // It can listen to itself, so this comes after its own turn.
        let source = voice.is_synced.then_some(voice.sync).and_then(|sync| sync.of(own));
        let is_reset = source.is_some_and(|source| self.voices[source].went_round);
        let voice = &mut self.voices[own];
        if is_reset {
            voice.at = 0;
        }
        voice.output = voice.wave.at(before, voice.at, voice.width, &mut voice.noise) - HEIGHT / 2;
        if let Some(source) = voice.is_ringing.then_some(voice.ring).and_then(|ring| ring.of(own)) {
            // Each is at most half of HEIGHT, so this fits.
            let output = self.voices[own].output * self.voices[source].output / HEIGHT;
            self.voices[own].output = output;
        }
        let voice = &mut self.voices[own];
        let output = voice.envelope.next(voice.output);
        if voice.is_filtered { voice.filter.next(output, voice.mix) } else { output }
    }
}
