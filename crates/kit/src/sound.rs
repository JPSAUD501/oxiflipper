// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;

/// The speaker, for the app whose screen is on. It gives one tone, or one stream of samples, and never two things at
/// once.
///
/// What an app gives it goes on by itself, whatever the app does meanwhile. It stops when something of the firmware
/// covers the screen, a question of the app too, and when the app closes. Until the app is on the screen again the
/// speaker takes nothing, and nothing comes back by itself: the app begins again when there is a reason to.
///
/// While a call of [`Files`](crate::Files) gives or takes something piece by piece, the speaker takes nothing from in there.
///
/// How loud it is belongs to the person. With the sound of the device off everything here takes as long as ever, in
/// silence, so an app does not ask, and nothing waits for what nobody hears.
pub trait Sound {
    /// Plays these in the place of what is heard now, from the first on, and says how many it took: at most [`NOTES`].
    /// The next one begins as the one before ends, however late the app is called, so who has more gives them with
    /// [`Sound::add`] a while before these are over.
    fn play(&mut self, notes: &[Note]) -> usize;

    /// The same, after what is there already, as many as there is room for. After a stream or a note without an end
    /// nothing would come, so there it is [`Sound::play`].
    fn add(&mut self, notes: &[Note]) -> usize;

    /// Plays samples in the place of what is heard now, this many in a second. The platform asks for them with
    /// [`App::samples`](crate::App::samples), a little before they are needed.
    ///
    /// False is that nothing plays: the rate is not one of [`RATES`], or the app is not on the screen.
    #[must_use]
    fn stream(&mut self, rate: u32) -> bool;

    fn stop(&mut self);
}

/// How many notes there are at most, with the one that is heard.
pub const NOTES: usize = 32;
/// How many samples an app is asked for at once. With 44,100 in a second that is every 11 ms.
pub const SAMPLES: usize = 512;
/// How many samples in a second a stream may have.
pub const RATES: RangeInclusive<u32> = 1_000..=96_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Note {
    pub pitch: Pitch,
    /// None is until something else plays.
    pub milliseconds: Option<u16>,
    /// From 0, which is a rest, to 100, which is as loud as the person allows.
    pub volume: u8,
    /// It gets weaker from its start on, as a string does: after 254 ms half of the volume is left. The songs of
    /// Momentum's music player sound like that.
    pub fades: bool,
}

/// How high a tone is, in hundredths of a hertz. What the speaker cannot give is the closest that it can.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Pitch(pub u32);

impl Note {
    pub const fn new(pitch: Pitch, milliseconds: u16) -> Self {
        Self { pitch, milliseconds: Some(milliseconds), volume: 100, fades: false }
    }

    /// Until something else plays.
    pub const fn held(pitch: Pitch) -> Self {
        Self { pitch, milliseconds: None, volume: 100, fades: false }
    }

    pub const fn rest(milliseconds: u16) -> Self {
        Self { volume: 0, ..Self::new(Pitch(0), milliseconds) }
    }

    #[must_use]
    pub const fn at(self, volume: u8) -> Self {
        Self { volume, ..self }
    }

    #[must_use]
    pub const fn fading(self) -> Self {
        Self { fades: true, ..self }
    }
}

impl Pitch {
    pub const fn hertz(hertz: u32) -> Self {
        Self(hertz.saturating_mul(100))
    }

    /// A key of the piano, by its number in MIDI, up to 127. Each one more is a semitone: 60 is the C in the middle, 69
    /// the A of 440 Hz, and 72 the note that Momentum calls C5.
    pub const fn key(number: u8) -> Self {
        /// The keys from 120 on.
        const HIGHEST: [u32; 12] = [
            837_202, 886_984, 939_727, 995_606, 1_054_808, 1_117_530, 1_183_982, 1_254_385, 1_328_975, 1_408_000,
            1_491_724, 1_580_427,
        ];
        let number = if number > 127 { 127 } else { number };
        let octaves = 10 - number / 12;
        Self((HIGHEST[(number % 12) as usize] + (1 << octaves) / 2) >> octaves)
    }
}
