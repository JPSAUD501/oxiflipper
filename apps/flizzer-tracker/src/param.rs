// SPDX-License-Identifier: GPL-3.0-only

//! What there is to set of an instrument, in groups.

use oxiflipper_design::Line;
use oxiflipper_kit::{Both, Language};
use oxiflipper_synth::{Mix, VOICES, Wave};

use crate::{
    grid::note_signs,
    song::{HIGHEST, Instrument, Note, flag, sound},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Wave,
    Envelope,
    Pitch,
    Filter,
    Mixing,
    Vibrato,
    Pulse,
    Program,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Param {
    Noise,
    Pulse,
    Triangle,
    Saw,
    Metal,
    Sine,
    StartsAnew,
    Attack,
    Decay,
    Sustain,
    Release,
    Volume,
    Base,
    Finetune,
    Slide,
    PressesOnSlide,
    Filters,
    Cutoff,
    Resonance,
    Mix,
    SetsFilter,
    Rings,
    RingSource,
    Syncs,
    SyncSource,
    Vibrates,
    VibratoSpeed,
    VibratoDepth,
    VibratoDelay,
    Width,
    SetsWidth,
    Sways,
    SwaySpeed,
    SwayDepth,
    SwayDelay,
    Period,
    KeepsProgram,
}

/// Where it is in an instrument, and what kind of a thing it is.
enum Place<'a> {
    Wave(&'a mut u8, Wave),
    Flag(&'a mut u16, u16),
    Number(&'a mut u8),
    Note(&'a mut u8),
    Fine(&'a mut i8),
    Mix(&'a mut u8),
    /// Another channel, or the voice itself.
    Source(&'a mut u8),
}

/// As a person sees it.
#[expect(clippy::large_enum_variant, reason = "there is no heap, and it is there for one row at a time")]
pub enum Shown {
    Switch(bool),
    Text(Line),
    /// Which of the types.
    Mix(usize),
    Itself,
}

/// The source of a file that is no channel.
const ITSELF: u8 = 0xff;

fn turned(value: u8, by: i32, most: i32) -> u8 {
    (i32::from(value) + by).clamp(0, most) as u8
}

impl Param {
    pub const fn name(self, language: Language) -> &'static str {
        const fn both(english: &'static str, portuguese: &'static str) -> Both<&'static str> {
            Both { english, portuguese }
        }
        let names = match self {
            Self::Noise => both("Noise", "Ruído"),
            Self::Pulse => both("Pulse", "Pulso"),
            Self::Triangle => both("Triangle", "Triângulo"),
            Self::Saw => both("Sawtooth", "Serra"),
            Self::Metal => both("Metal", "Metálico"),
            Self::Sine => both("Sine", "Senoide"),
            Self::StartsAnew => both("Start anew", "Do zero"),
            Self::Attack => both("Attack", "Ataque"),
            Self::Decay => both("Decay", "Decaimento"),
            Self::Sustain => both("Sustain", "Sustentação"),
            Self::Release => both("Release", "Soltura"),
            Self::Volume => both("Volume", "Volume"),
            Self::Base => both("Base note", "Nota base"),
            Self::Finetune => both("Fine tune", "Ajuste fino"),
            Self::Slide => both("Slide", "Deslize"),
            Self::PressesOnSlide => both("Retrigger", "Reinicia"),
            Self::Filters | Self::Vibrates | Self::Sways => both("On", "Ligado"),
            Self::Cutoff => both("Cutoff", "Corte"),
            Self::Resonance => both("Resonance", "Ressonância"),
            Self::Mix => both("Type", "Tipo"),
            Self::SetsFilter | Self::SetsWidth => both("Each note", "Por nota"),
            Self::Rings => both("Ring", "Anel"),
            Self::RingSource => both("Ring from", "Anel de"),
            Self::Syncs => both("Sync", "Sincronia"),
            Self::SyncSource => both("Sync from", "Sincr. de"),
            Self::VibratoSpeed | Self::SwaySpeed => both("Speed", "Velocidade"),
            Self::VibratoDepth | Self::SwayDepth => both("Depth", "Força"),
            Self::VibratoDelay | Self::SwayDelay => both("Delay", "Espera"),
            Self::Width => both("Width", "Largura"),
            Self::Period => both("Ticks a step", "Tiques"),
            Self::KeepsProgram => both("Runs on", "Continua"),
        };
        names.of(language)
    }

    const fn place(self, of: &mut Instrument) -> Place<'_> {
        match self {
            Self::Noise => Place::Wave(&mut of.wave, Wave::NOISE),
            Self::Pulse => Place::Wave(&mut of.wave, Wave::PULSE),
            Self::Triangle => Place::Wave(&mut of.wave, Wave::TRIANGLE),
            Self::Saw => Place::Wave(&mut of.wave, Wave::SAW),
            Self::Metal => Place::Wave(&mut of.wave, Wave::METAL),
            Self::Sine => Place::Wave(&mut of.wave, Wave::SINE),
            Self::StartsAnew => Place::Flag(&mut of.sound, sound::STARTS_ANEW),
            Self::Filters => Place::Flag(&mut of.sound, sound::FILTER),
            Self::Rings => Place::Flag(&mut of.sound, sound::RING),
            Self::Syncs => Place::Flag(&mut of.sound, sound::SYNC),
            Self::PressesOnSlide => Place::Flag(&mut of.flags, flag::PRESSES_ON_SLIDE),
            Self::SetsFilter => Place::Flag(&mut of.flags, flag::SETS_FILTER),
            Self::SetsWidth => Place::Flag(&mut of.flags, flag::SETS_WIDTH),
            Self::Vibrates => Place::Flag(&mut of.flags, flag::VIBRATO),
            Self::Sways => Place::Flag(&mut of.flags, flag::SWAY),
            Self::KeepsProgram => Place::Flag(&mut of.flags, flag::KEEPS_PROGRAM),
            Self::Attack => Place::Number(&mut of.attack),
            Self::Decay => Place::Number(&mut of.decay),
            Self::Sustain => Place::Number(&mut of.sustain),
            Self::Release => Place::Number(&mut of.release),
            Self::Volume => Place::Number(&mut of.volume),
            Self::Slide => Place::Number(&mut of.slide),
            Self::Cutoff => Place::Number(&mut of.cutoff),
            Self::Resonance => Place::Number(&mut of.resonance),
            Self::VibratoSpeed => Place::Number(&mut of.vibrato[0]),
            Self::VibratoDepth => Place::Number(&mut of.vibrato[1]),
            Self::VibratoDelay => Place::Number(&mut of.vibrato[2]),
            Self::Width => Place::Number(&mut of.width),
            Self::SwaySpeed => Place::Number(&mut of.sway[0]),
            Self::SwayDepth => Place::Number(&mut of.sway[1]),
            Self::SwayDelay => Place::Number(&mut of.sway[2]),
            Self::Period => Place::Number(&mut of.period),
            Self::Base => Place::Note(&mut of.base),
            Self::Finetune => Place::Fine(&mut of.finetune),
            Self::Mix => Place::Mix(&mut of.mix),
            Self::RingSource => Place::Source(&mut of.ring),
            Self::SyncSource => Place::Source(&mut of.sync),
        }
    }

    pub fn shown(self, of: &Instrument) -> Shown {
        // An instrument is 80 bytes, and so there is one way to where each thing is.
        match self.place(&mut of.clone()) {
            Place::Wave(waves, wave) => Shown::Switch(*waves & wave.0 != 0),
            Place::Flag(flags, flag) => Shown::Switch(*flags & flag != 0),
            Place::Number(number) => Shown::Text(Line::from_format(format_args!("{number:02X}"))),
            Place::Note(note) => {
                let signs = note_signs(Note::Key(*note));
                Shown::Text(Line::from_format(format_args!("{}", str::from_utf8(&signs).unwrap_or_default())))
            }
            Place::Fine(fine) => Shown::Text(match *fine {
                fine @ ..0 => Line::from_format(format_args!("−{}", fine.unsigned_abs())),
                fine => Line::from_format(format_args!("{fine}")),
            }),
            Place::Mix(mix) => Shown::Mix((*mix).into()),
            Place::Source(source) if usize::from(*source) < VOICES => {
                Shown::Text(Line::from_format(format_args!("{}", *source + 1)))
            }
            Place::Source(_) => Shown::Itself,
        }
    }

    /// What a person types in hex.
    pub fn number(self, of: &Instrument) -> Option<u8> {
        match self.place(&mut of.clone()) {
            Place::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub fn set(self, of: &mut Instrument, value: u8) {
        if let Place::Number(number) = self.place(of) {
            *number = value;
        }
    }

    /// Goes on by this much, or to the next one of a few.
    pub fn turn(self, of: &mut Instrument, by: i32) {
        match self.place(of) {
            Place::Wave(waves, wave) => *waves ^= wave.0,
            Place::Flag(flags, flag) => *flags ^= flag,
            Place::Number(number) => *number = turned(*number, by, 0xff),
            Place::Note(note) => *note = turned(*note, by.signum(), HIGHEST.into()),
            Place::Fine(fine) => *fine = (i32::from(*fine) + by).clamp(i8::MIN.into(), i8::MAX.into()) as i8,
            Place::Mix(mix) => *mix = (i32::from(*mix) + by.signum()).rem_euclid(i32::from(Mix::COUNT)) as u8,
            Place::Source(source) => {
                // The voice itself comes after the last channel.
                let at = i32::from(*source).min(VOICES as i32);
                let at = (at + by.signum()).rem_euclid(VOICES as i32 + 1) as u8;
                *source = if usize::from(at) < VOICES { at } else { ITSELF };
            }
        }
    }

    /// Whether there are so few that a key that stays down would only go past the right one.
    pub fn has_few(self, of: &Instrument) -> bool {
        !matches!(self.place(&mut of.clone()), Place::Number(_) | Place::Note(_) | Place::Fine(_))
    }
}
