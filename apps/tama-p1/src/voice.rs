// SPDX-License-Identifier: GPL-3.0-only

//! What the buzzer of the toy does, as notes for the speaker. The toy lives in pieces of some 30 ms, and each piece is
//! heard a little after it was: so a tone that ends in the middle of one is as long as it was in the toy.

use oxiflipper_e0c6s46::Tone;
use oxiflipper_kit::{NOTES, Note, Pitch, Sound};

use crate::toy::PARTS;

/// How far what is heard is behind the toy, in milliseconds. A piece that comes this late still has no gap before it.
const BEHIND: u16 = 60;
/// After this long without a tone there is nothing to go on with, and the next one begins anew.
const QUIET: u32 = 300;

pub struct Voice {
    notes: [Note; NOTES],
    count: usize,
    /// What the buzzer does now, and for how long it did, in [`PARTS`].
    tone: Option<Tone>,
    time: u32,
    /// The speaker has some of it.
    is_on: bool,
    /// For how many milliseconds it only got rests.
    quiet: u32,
}

/// What became of a piece.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    Nothing,
    Heard,
    /// The toy made a sound, and the speaker belongs to something else.
    Unheard,
}

/// A narrow wave is weaker than an even one. This is close to how much of its lowest tone is left.
fn volume(tone: Tone) -> u8 {
    let duty = tone.duty();
    (4 * duty * (1000 - duty) / 10_000) as u8
}

impl Voice {
    pub const fn new() -> Self {
        Self { notes: [Note::rest(0); NOTES], count: 0, tone: None, time: 0, is_on: false, quiet: 0 }
    }

    pub fn hear(&mut self, tone: Option<Tone>, time: u32) {
        if tone != self.tone {
            self.end_note();
            self.tone = tone;
        }
        self.time += time;
    }

    /// What is less than a millisecond goes to the next one.
    fn end_note(&mut self) {
        let milliseconds = (self.time / PARTS) as u16;
        self.time %= PARTS;
        if milliseconds == 0 {
            return;
        }
        let note = match self.tone {
            Some(tone) => Note::new(Pitch(tone.centihertz()), milliseconds).at(volume(tone)),
            None => Note::rest(milliseconds),
        };
        if let Some(place) = self.notes.get_mut(self.count) {
            *place = note;
            self.count += 1;
        } else if let Some(Note { milliseconds: Some(last), .. }) = self.notes.last_mut() {
            // More than this in one piece is a noise, and only its length matters.
            *last = last.saturating_add(milliseconds);
        }
    }

    /// The piece is over.
    pub fn give(&mut self, sound: &mut dyn Sound) -> Said {
        self.end_note();
        let notes = &self.notes[..core::mem::take(&mut self.count)];
        if notes.iter().all(|note| note.volume == 0) {
            self.quiet += notes.iter().filter_map(|note| note.milliseconds).map(u32::from).sum::<u32>();
            self.is_on &= self.quiet < QUIET;
            if self.is_on {
                sound.add(notes);
            }
            return Said::Nothing;
        }
        self.quiet = 0;
        if !self.is_on {
            sound.play(&[Note::rest(BEHIND)]);
        }
        self.is_on = sound.add(notes) > 0;
        if self.is_on { Said::Heard } else { Said::Unheard }
    }

    /// The toy stands still, and its buzzer with it.
    pub fn stop(&mut self, sound: &mut dyn Sound) {
        if self.is_on {
            sound.stop();
        }
        *self = Self::new();
    }
}
