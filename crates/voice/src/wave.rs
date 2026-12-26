// SPDX-License-Identifier: GPL-3.0-only

//! Makes the wave of a phrase: two sines and a square that start again at each pulse of the voice, and noise.

use crate::phrase::{End, Phrase, Unit};
use crate::sounds::{Kind, Noise, Sound};
use crate::{RATE, Voice};

/// The program of 1982 counts in steps of 162 microseconds. This is how many samples make one, in 65,536ths.
const STEP: u32 = (RATE as u64 * 65_536 * 162 / 1_000_000) as u32;
/// Frames that the pitch takes to fall at the end of a sentence, or to rise at the end of a question.
const FALL: u16 = 30;
/// How much longer or shorter a pulse is for each strength of stress, in steps.
const STRESSED: [i32; 9] = [0, -32, -26, -20, -13, -7, 0, 6, 12];
/// Shortest and longest pulse, in steps.
const PULSE: core::ops::RangeInclusive<i32> = 16..=255;

static SINE: [i16; 256] = sines();

pub(crate) struct Wave {
    voice: Voice,
    unit: usize,
    frame: u8,
    /// Samples left in the frame.
    left: u32,
    now: Frame,
    /// Samples since the pulse began.
    pulse: u32,
    period: u32,
    phase: [u32; 3],
    /// What is left of each wave in this pulse, in 65,536ths. They ring out, as in a real throat.
    ring: [u32; 3],
    random: u32,
    /// The last two values of the filter that colors the noise.
    noise: [i32; 2],
}

/// What is heard for the length of one frame.
#[derive(Clone, Copy, Default)]
struct Frame {
    /// How far each wave goes in a sample, where 65,536 is a whole turn.
    turn: [u32; 3],
    /// How loud each wave is, up to 240.
    loud: [i32; 3],
    period: u32,
    has_voice: bool,
    hiss: Hiss,
}

#[derive(Clone, Copy, Default)]
struct Hiss {
    /// The filter: how much of the last value, of the one before, and of the noise.
    back: i32,
    far: i32,
    gain: i32,
    loud: i32,
}

/// The place of the three waves, and how loud they are, up to 240.
#[derive(Clone, Copy)]
struct Shape {
    hertz: [i32; 3],
    loud: [i32; 3],
}

impl Wave {
    pub(crate) fn new(voice: Voice) -> Self {
        Self {
            voice,
            unit: 0,
            frame: 0,
            left: 0,
            now: Frame::default(),
            pulse: 0,
            period: 1,
            phase: [0; 3],
            ring: [0; 3],
            random: 0x2A6D_365B,
            noise: [0; 2],
        }
    }

    pub(crate) fn restart(&mut self) {
        (self.unit, self.frame, self.left) = (0, 0, 0);
    }

    pub(crate) fn letter(&self, phrase: &Phrase) -> u8 {
        phrase.units().get(self.unit).or(phrase.units().last()).map_or(0, |unit| unit.letter)
    }

    /// The next sample, or `None` at the end of the phrase.
    pub(crate) fn next(&mut self, phrase: &Phrase) -> Option<i16> {
        if self.left == 0 {
            while phrase.units().get(self.unit)?.frames <= self.frame {
                self.unit += 1;
                self.frame = 0;
            }
            self.now = self.frame(phrase);
            self.frame += 1;
            self.left = (u32::from(self.voice.speed.max(1)) * STEP) >> 16;
        }
        self.left -= 1;
        let mut sum = 0;
        if self.pulse >= self.period {
            self.pulse = 0;
            self.period = self.now.period.max(1);
            self.phase = [0; 3];
            self.ring = [65_536; 3];
        }
        let is_late = self.pulse * 4 > self.period * 3;
        let buzzes = self.now.has_voice && self.now.hiss.loud > 0;
        if self.now.has_voice && !(buzzes && is_late) {
            for wave in 0..3 {
                let at = (self.phase[wave] >> 8) as usize & 255;
                let height = match wave {
                    2 if at < 128 => 112 << 8,
                    2 => -(112 << 8),
                    _ => i32::from(SINE[at]),
                };
                let ring = (self.ring[wave] >> 8).cast_signed();
                sum += (((height * self.now.loud[wave]) >> 8) * ring) >> 8;
                self.phase[wave] = self.phase[wave].wrapping_add(self.now.turn[wave]);
                self.ring[wave] -= self.ring[wave] >> RING[wave];
            }
        }
        if self.now.hiss.loud > 0 && (!self.now.has_voice || is_late) {
            sum += self.hiss();
        }
        self.pulse += 1;
        Some(soft(sum))
    }

    fn hiss(&mut self) -> i32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        let raw = (self.random >> 17).cast_signed() - 16_384;
        let Hiss { back, far, gain, loud } = self.now.hiss;
        let new = (raw * gain + self.noise[0] * back - self.noise[1] * far) >> 14;
        self.noise = [new.clamp(-30_000, 30_000), self.noise[0]];
        (new * loud) >> 7
    }

    /// Everything about the frame that comes now.
    fn frame(&self, phrase: &Phrase) -> Frame {
        let units = phrase.units();
        let unit = units[self.unit];
        let last = self.unit.checked_sub(1).map(|at| units[at]);
        let next = units.get(self.unit + 1).copied();
        let sound = unit.sound;
        let frame = self.frame;
        let left = unit.frames - frame;
        let mut shape = own_shape(unit, frame);
        if let Some(next) = next {
            shape = blend(shape, unit, next, i32::from(unit.frames) - i32::from(frame));
        }
        if let Some(last) = last {
            shape = blend(shape, last, unit, -i32::from(frame));
        }
        let (noise, loud, has_voice) = noise_of(unit, frame, left, last, next, &shape);
        let width = [i32::from(self.voice.mouth), i32::from(self.voice.throat), 128];
        let turn = core::array::from_fn(|wave| {
            let hertz = (shape.hertz[wave] * width[wave] / 128).clamp(60, 5000).cast_unsigned();
            hertz * 65_536 / RATE
        });
        let mut pulse = self.pulse_at(units, frame);
        if !self.voice.sings {
            // The higher the first wave, the shorter the pulse.
            pulse -= (shape.hertz[0] / 54).clamp(3, 13);
        }
        let to_go = self.frames_to_go(phrase);
        if to_go < FALL {
            let turned = i32::from(FALL - to_go);
            pulse += match phrase.end {
                End::Stop => turned,
                End::Question => -turned,
                End::Open | End::Dash | End::Comma => 0,
            };
        }
        let period = (pulse.clamp(*PULSE.start(), *PULSE.end()).cast_unsigned() * STEP) >> 16;
        let loudness = if has_voice { shape.loud } else { [0; 3] };
        Frame { turn, loud: loudness, period, has_voice: has_voice && sound != Sound::Pause, hiss: hiss(noise, loud) }
    }

    fn frames_to_go(&self, phrase: &Phrase) -> u16 {
        let gone: u16 = phrase.units()[..self.unit].iter().map(|unit| u16::from(unit.frames)).sum();
        phrase.frames.saturating_sub(gone + u16::from(self.frame))
    }

    /// The length of a pulse, in a straight line from the middle of one sound to the middle of the next.
    fn pulse_at(&self, units: &[Unit], frame: u8) -> i32 {
        let of = |unit: Unit| i32::from(self.voice.pitch) + STRESSED[usize::from(unit.stress.min(8))];
        let unit = units[self.unit];
        let (frame, middle) = (i32::from(frame), i32::from(unit.frames) / 2);
        let other = if frame < middle { self.unit.checked_sub(1) } else { Some(self.unit + 1) };
        let Some(other) = other.and_then(|at| units.get(at)).filter(|other| other.sound != Sound::Pause) else {
            return of(unit);
        };
        let way = middle.abs_diff(frame).cast_signed();
        let whole = (i32::from(unit.frames) / 2 + i32::from(other.frames) / 2).max(1);
        of(unit) + (of(*other) - of(unit)) * way / whole
    }
}

/// How fast each wave dies out in a pulse: this many halvings of the width of a sample. More is slower.
const RING: [u32; 3] = [7, 7, 6];

/// What the sound is by itself.
fn own_shape(unit: Unit, frame: u8) -> Shape {
    let row = unit.sound.row();
    let (at, last) = (i32::from(frame), i32::from(unit.frames.max(2)) - 1);
    Shape {
        hertz: core::array::from_fn(|wave| {
            let (from, to) = (i32::from(row.from[wave]), i32::from(row.to[wave]));
            from + (to - from) * at / last
        }),
        loud: row.loud.map(|loud| i32::from(loud) * 16),
    }
}

/// How a sound runs into its neighbor. Of the two, the one of higher rank decides.
struct Reach {
    rank: u8,
    /// Over how many frames of the neighbor and of itself the waves move to their new place.
    places: [i32; 2],
    /// The same, for how loud they are.
    louds: [i32; 2],
}

fn reach(kind: Kind) -> Reach {
    let (rank, places, louds) = match kind {
        Kind::Pause => (0, [0, 0], [2, 0]),
        Kind::Vowel | Kind::Diphthong => (1, [3, 3], [3, 3]),
        Kind::Ending => (2, [4, 3], [3, 3]),
        Kind::Liquid => (3, [4, 2], [3, 2]),
        Kind::Glide => (4, [5, 3], [3, 3]),
        Kind::Hiss | Kind::Breath => (5, [4, 2], [2, 0]),
        Kind::Buzz => (6, [4, 2], [2, 1]),
        Kind::SoftStop | Kind::HardStop | Kind::Burst | Kind::Flap | Kind::Glottal => (7, [4, 1], [1, 0]),
        Kind::Nasal => (8, [4, 1], [1, 1]),
    };
    Reach { rank, places, louds }
}

/// Moves a shape toward the neighbor. `ahead` is how many frames there are to the border, less than one after it.
fn blend(shape: Shape, first: Unit, second: Unit, ahead: i32) -> Shape {
    let (one, two) = (reach(first.sound.kind()), reach(second.sound.kind()));
    let rules_first = one.rank >= two.rank;
    let decides = if rules_first { one } else { two };
    let widths = |[other, own]: [i32; 2]| {
        let (before, after) = if rules_first { (own, other) } else { (other, own) };
        (before.min((i32::from(first.frames) + 1) / 2), after.min((i32::from(second.frames) + 1) / 2))
    };
    let mix = |(before, after): (i32, i32), from: i32, to: i32, kept: i32| {
        if ahead > before || -ahead >= after {
            return kept;
        }
        let place = (before - ahead) * 2 + 1;
        from + (to - from) * place / ((before + after) * 2).max(1)
    };
    let end = own_shape(first, first.frames.saturating_sub(1));
    let start = own_shape(second, 0);
    let places = widths(decides.places);
    let louds = widths(decides.louds);
    let is_silent = first.sound == Sound::Pause || second.sound == Sound::Pause;
    Shape {
        hertz: core::array::from_fn(|wave| {
            if is_silent {
                shape.hertz[wave]
            } else {
                mix(places, end.hertz[wave], start.hertz[wave], shape.hertz[wave])
            }
        }),
        loud: core::array::from_fn(|wave| mix(louds, end.loud[wave], start.loud[wave], shape.loud[wave])),
    }
}

/// The noise of a frame, how loud it is up to 240, and whether the voice goes on.
fn noise_of(
    unit: Unit,
    frame: u8,
    left: u8,
    last: Option<Unit>,
    next: Option<Unit>,
    shape: &Shape,
) -> (Noise, i32, bool) {
    let row = unit.sound.row();
    let full = i32::from(row.noise.loud) * 16;
    let kind = row.kind;
    // Noise comes and goes over one frame.
    let soft = if frame == 0 || left == 1 { full / 2 } else { full };
    let meets_vowel = next.is_some_and(|next| !next.sound.is_stop() && next.sound != Sound::Pause);
    // Breath has the color of the vowel that it goes to.
    let breath = |loud| Noise { hertz: u16::try_from(shape.hertz[1]).unwrap_or(1500), width: 500, loud };
    match kind {
        Kind::Hiss => (row.noise, soft, false),
        Kind::Breath => (breath(row.noise.loud), soft, false),
        Kind::Buzz | Kind::Glide => (row.noise, soft, true),
        Kind::HardStop => {
            // After S there is no breath, and the sound is a soft one already.
            let open = if meets_vowel { 4 } else { 2 };
            match left {
                _ if left > open => (row.noise, 0, false),
                _ if left == open => (row.noise, full, false),
                _ if left + 1 == open => (row.noise, full / 2, false),
                _ => (breath(5), 5 * 16, false),
            }
        }
        Kind::SoftStop => match left {
            1 => (row.noise, full, true),
            _ => (row.noise, 0, last.is_some_and(|last| last.sound.has_voice()) || left < 4),
        },
        Kind::Burst => {
            let closed = if unit.sound == Sound::J { 4 } else { 5 };
            let loud = if frame < closed { 0 } else { soft };
            (row.noise, loud, unit.sound.has_voice())
        }
        Kind::Pause
        | Kind::Vowel
        | Kind::Diphthong
        | Kind::Ending
        | Kind::Liquid
        | Kind::Nasal
        | Kind::Flap
        | Kind::Glottal => (row.noise, 0, unit.sound.has_voice()),
    }
}

/// A filter that lets through what is near the middle of the color.
fn hiss(noise: Noise, loud: i32) -> Hiss {
    if loud == 0 {
        return Hiss::default();
    }
    let rate = RATE.cast_signed();
    // How much is left after one sample: 1 - pi * width / rate, near enough, in 16,384ths.
    let kept = (16_384 - 51_472 * i32::from(noise.width) / rate).clamp(4_000, 16_300);
    let quarter = (usize::from(noise.hertz) * 256 / RATE as usize + 64) & 255;
    let cosine = i32::from(SINE[quarter]) * 16_384 / i32::from(SINE[64]);
    Hiss { back: (kept * cosine) >> 13, far: (kept * kept) >> 14, gain: (16_384 - kept).max(1), loud }
}

/// Bends what is too loud instead of cutting it: a tangent that ends at the edge of a sample.
fn soft(sum: i32) -> i16 {
    const ONE: i32 = 4096;
    let x = (sum / 6).clamp(-3 * ONE, 3 * ONE);
    let square = (x * x) >> 12;
    let bent = x * (27 * ONE + square) / ((27 * ONE + 9 * square) >> 3);
    i16::try_from(bent).unwrap_or(if bent < 0 { i16::MIN } else { i16::MAX })
}

/// One turn, 112 high, in 256ths.
const fn sines() -> [i16; 256] {
    let mut table = [0; 256];
    let mut at = 0;
    while at < 256 {
        // Bhaskara's formula, right to a thousandth.
        let half = (at % 128) as i32;
        let part = half * (128 - half);
        let height = (112 * 256 * 16 * part) / (5 * 128 * 128 - 4 * part);
        table[at] = if at < 128 { height as i16 } else { -height as i16 };
        at += 1;
    }
    table
}
