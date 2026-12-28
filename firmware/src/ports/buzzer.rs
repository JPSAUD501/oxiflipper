// SPDX-License-Identifier: GPL-3.0-only

//! The speaker, for whoever plays one tone at a time.

use oxiflipper_kit::Pitch;
use oxiflipper_ports::{Speaker, Tone};

use crate::{light, speaker::Tones};

/// Nothing plays any more when this is dropped.
pub struct Buzzer<'s>(Tones<'s>);

impl<'s> Buzzer<'s> {
    pub const fn new(tones: Tones<'s>) -> Self {
        Self(tones)
    }
}

impl Speaker for Buzzer<'_> {
    /// How loud it is goes by what the person set, as with every other sound.
    fn play(&mut self, tone: Option<Tone>) {
        let Tone { pitch, volume } = tone.unwrap_or(Tone { pitch: 0, volume: 0 });
        self.0.play(Pitch(pitch), |most| light::comfort().push_part(u16::from(volume) * 10, most));
    }
}
