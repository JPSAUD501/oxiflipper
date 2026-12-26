// SPDX-License-Identifier: GPL-3.0-only

//! A phrase: what is worked out before any of it is heard. The sounds change with their neighbors, and get a length.

use crate::Tongue;
use crate::sounds::{Kind, Sound};

/// The most sounds in a phrase. What is said between two marks may be longer, and is then more than one phrase.
const SOUNDS: usize = 96;
/// A new word starts in the phrase only while it has fewer sounds than this.
const FULL: usize = 56;
/// A word goes on in the phrase only while it has fewer sounds than this. What follows still has to fit: the last sounds
/// of a rule, the stop between two vowels and the pause.
const CROWDED: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unit {
    pub sound: Sound,
    /// From 0, for none, to 8.
    pub stress: u8,
    pub frames: u8,
    /// The letter it came from.
    pub letter: u8,
    is_first: bool,
}

/// How a phrase ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// It goes on in the next one.
    Open,
    Dash,
    Comma,
    Stop,
    Question,
}

pub(crate) struct Phrase {
    units: [Unit; SOUNDS],
    count: usize,
    pub end: End,
    /// Frames before the pause at the end.
    pub frames: u16,
}

const SILENT: Unit = Unit { sound: Sound::Pause, stress: 0, frames: 0, letter: 0, is_first: true };

impl Phrase {
    pub(crate) fn new() -> Self {
        Self { units: [SILENT; SOUNDS], count: 0, end: End::Open, frames: 0 }
    }

    pub(crate) fn units(&self) -> &[Unit] {
        &self.units[..self.count]
    }

    pub(crate) fn clear(&mut self) {
        self.count = 0;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(crate) fn len(&self) -> usize {
        self.count
    }

    pub(crate) fn takes_word(&self) -> bool {
        self.count < FULL
    }

    pub(crate) fn takes_letter(&self) -> bool {
        self.count < CROWDED
    }

    /// Adds a sound of the word that starts at `start`. A consonant that comes twice is said once.
    pub(crate) fn push(&mut self, sound: Sound, letter: u8, start: usize) {
        let is_twice = self.units[start..self.count].last().is_some_and(|last| last.sound == sound);
        if (is_twice && !sound.is_vowel()) || self.count == SOUNDS {
            return;
        }
        self.units[self.count] = Unit { sound, stress: 0, frames: 0, letter, is_first: self.count == start };
        self.count += 1;
    }

    pub(crate) fn stress(&mut self, at: usize, stress: u8) {
        if let Some(unit) = self.units[..self.count].get_mut(at) {
            unit.stress = stress;
        }
    }

    /// The throat closes between two words when one ends and the next starts with a vowel that has stress.
    pub(crate) fn part_from_last(&mut self, start: usize) {
        let is_open = |unit: &Unit| unit.sound.is_vowel() && unit.stress > 0;
        let meets = start > 0 && start < self.count && is_open(&self.units[start - 1]) && is_open(&self.units[start]);
        if meets && self.count < SOUNDS {
            self.units.copy_within(start..self.count, start + 1);
            self.units[start] = Unit { sound: Sound::Q, stress: 0, frames: 0, ..self.units[start] };
            self.units[start + 1].is_first = false;
            self.count += 1;
        }
    }

    pub(crate) fn finish(&mut self, end: End, tongue: Tongue) {
        self.end = end;
        self.change(tongue);
        self.measure(end);
        self.frames = self.units().iter().map(|unit| u16::from(unit.frames)).sum();
        let pause = match end {
            End::Open => return,
            End::Dash => 8,
            End::Comma | End::Stop | End::Question => 18,
        };
        if self.count < SOUNDS {
            let letter = self.units().last().map_or(0, |last| last.letter);
            self.units[self.count] = Unit { frames: pause, letter, ..SILENT };
            self.count += 1;
        }
    }

    fn change(&mut self, tongue: Tongue) {
        let is_english = tongue == Tongue::English;
        for at in 0..self.count {
            let unit = self.units[at];
            let last = at.checked_sub(1).map(|at| self.units[at]);
            let next = self.units[..self.count].get(at + 1).copied();
            // Neighbors within the word.
            let before = last.filter(|_| !unit.is_first).map(|last| last.sound);
            let after = next.filter(|next| !next.is_first).map(|next| next.sound);
            let is_after_vowel = before.is_some_and(Sound::is_vowel);
            let meets_vowel = after.is_some_and(Sound::is_vowel);
            let is_weak_next = next.is_some_and(|next| next.stress == 0);
            let is_front = after.is_some_and(|after| {
                matches!(after, Sound::Iy | Sound::Ih | Sound::Eh | Sound::Ae | Sound::Ey | Sound::Ec | Sound::Y)
            });
            let sound = match unit.sound {
                Sound::T if is_english && after == Some(Sound::R) => Sound::Ch,
                Sound::D if is_english && after == Some(Sound::R) => Sound::J,
                Sound::T | Sound::D if is_english && is_after_vowel && meets_vowel && is_weak_next => Sound::Dx,
                Sound::R if is_after_vowel && !meets_vowel => Sound::Rx,
                Sound::L if is_after_vowel && !meets_vowel && after != Some(Sound::Y) => Sound::Lx,
                Sound::P if before == Some(Sound::S) => Sound::B,
                Sound::T if before == Some(Sound::S) && after.is_some() => Sound::D,
                Sound::K if before == Some(Sound::S) && is_front => Sound::G,
                Sound::K if before == Some(Sound::S) => Sound::Gx,
                Sound::K if !is_front => Sound::Kx,
                Sound::G if !is_front => Sound::Gx,
                Sound::Uw if is_english && before.is_some_and(is_tip) => Sound::Ux,
                sound => sound,
            };
            self.units[at].sound = sound;
        }
        for at in 1..self.count {
            let vowel = self.units[at];
            if vowel.sound.is_vowel() && vowel.stress > 0 && !self.units[at - 1].sound.is_vowel() {
                self.units[at - 1].stress = vowel.stress + 1;
            }
        }
    }

    fn measure(&mut self, end: End) {
        // From the last vowel before the pause on, what has a voice is drawn out.
        let drawn = match end {
            End::Open => self.count,
            _ => self.units().iter().rposition(|unit| unit.sound.is_vowel()).unwrap_or(self.count),
        };
        for at in 0..self.count {
            let unit = self.units[at];
            let row = unit.sound.row();
            let next = self.units[..self.count].get(at + 1).map(|next| next.sound);
            let last = at.checked_sub(1).map(|at| self.units[at].sound);
            let mut frames = if unit.stress > 0 { row.strong } else { row.plain };
            match row.kind {
                Kind::Vowel | Kind::Diphthong => match next.map(Sound::kind) {
                    Some(Kind::HardStop) => frames -= frames / 8,
                    Some(Kind::SoftStop | Kind::Buzz) => frames += frames / 4 + 1,
                    _ => {}
                },
                Kind::Nasal if next.is_some_and(Sound::is_stop) => frames = 5,
                Kind::SoftStop | Kind::HardStop if next.is_some_and(Sound::is_stop) => frames = frames / 2 + 1,
                Kind::Liquid | Kind::Glide if last.is_some_and(Sound::is_stop) => frames -= 2,
                _ => {}
            }
            if at >= drawn && !matches!(row.kind, Kind::Hiss | Kind::Breath) {
                frames += frames / 2 + 1;
            }
            self.units[at].frames = frames;
        }
    }
}

/// Sounds made with the tip of the tongue.
fn is_tip(sound: Sound) -> bool {
    use Sound::{Ch, D, Dh, Dx, J, L, N, R, S, Sh, T, Th, Z, Zh};
    matches!(sound, T | D | Dx | S | Z | Sh | Zh | Ch | J | Th | Dh | N | L | R)
}
