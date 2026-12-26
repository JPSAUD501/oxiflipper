// SPDX-License-Identifier: GPL-3.0-only

/// The speaker, for whoever plays one tone at a time.
pub trait Speaker {
    /// Plays this one until the next, or nothing. It never waits.
    fn play(&mut self, tone: Option<Tone>);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tone {
    /// In hundredths of a hertz.
    pub pitch: u32,
    /// In percent of how loud the speaker can be.
    pub volume: u8,
}

/// A tone that sounds until this is dropped.
pub struct Sounding<'s>(&'s mut dyn Speaker);

impl<'s> Sounding<'s> {
    pub fn new(speaker: &'s mut dyn Speaker, tone: Tone) -> Self {
        speaker.play(Some(tone));
        Self(speaker)
    }
}

impl Drop for Sounding<'_> {
    fn drop(&mut self) {
        self.0.play(None);
    }
}
