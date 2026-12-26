// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{SAMPLES, With};
use oxiflipper_player::Heard;
use oxiflipper_voice::{RATE, Speech, Tongue, Voice};

/// More pieces than can wait in the speaker.
const PIECES: usize = 8;
/// How often the mouth moves, in milliseconds.
const PACE: u32 = 60;
/// From which loudness on the mouth opens, a little, half and all the way. Half of what is heard is over 8,500.
const OPENS: [u32; 3] = [1_000, 6_000, 9_500];

/// A speech that is heard.
pub struct Talk {
    speech: Speech,
    heard: Heard,
    given: u32,
    /// The mouth of each of the last pieces, by its number.
    mouths: [u8; PIECES],
    is_whole: bool,
    pub mouth: u8,
    /// How far it is. It is kept here because samples are asked for between two pictures, and change neither.
    pub percent: u8,
    pub wakes: u32,
}

impl Talk {
    /// None is that there is nothing to say.
    pub fn new(text: &str, tongue: Tongue, voice: Voice, with: &With<'_>) -> Option<Self> {
        let speech = Speech::new(text, tongue, voice)?;
        let heard = Heard::new(RATE, with.now);
        Some(Self {
            speech,
            heard,
            given: 0,
            mouths: [0; PIECES],
            is_whole: false,
            mouth: 0,
            percent: 0,
            wakes: with.now,
        })
    }

    pub fn give(&mut self, into: &mut [i16], now: u32) -> usize {
        let count = self.speech.fill(into);
        let loudness = into[..count].iter().map(|sample| u32::from(sample.unsigned_abs())).sum::<u32>();
        let loudness = loudness / (count as u32).max(1);
        let piece = self.given as usize / SAMPLES % PIECES;
        self.mouths[piece] = OPENS.iter().filter(|least| loudness >= **least).count() as u8;
        self.given += count as u32;
        self.is_whole = count < into.len();
        self.heard.gave(count, now);
        count
    }

    /// The time went on. False is that all of it was heard.
    pub fn turn(&mut self, now: u32) -> bool {
        self.wakes = now.wrapping_add(PACE);
        let at = self.given.saturating_sub(self.heard.waiting(now));
        self.mouth = self.mouths[at as usize / SAMPLES % PIECES];
        self.percent = self.speech.percent();
        !(self.is_whole && self.heard.is_silent(now))
    }
}
