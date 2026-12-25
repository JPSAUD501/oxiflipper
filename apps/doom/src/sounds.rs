// SPDX-License-Identifier: GPL-3.0-only

//! What is heard. The song and the sounds were made for Oxiflipper: the song of Momentum's app is the one of the first
//! level of the game of id Software. Only the two sounds that it has besides, of a shot and of something found, are the
//! same.

use oxiflipper_kit::{Note, Pitch, Sound};

use crate::world::Cry;

const fn note(key: u8, milliseconds: u16) -> Note {
    Note::new(Pitch::key(key), milliseconds)
}

pub fn of(cry: Cry) -> &'static [Note] {
    match cry {
        Cry::Shot => const { &[note(72, 50)] },
        Cry::Found => const { &[note(48, 100)] },
        Cry::Ball => const { &[note(64, 30), note(59, 30), note(54, 40)] },
        Cry::Door => const { &[note(43, 60), note(45, 60), note(47, 60), note(50, 90)] },
        Cry::Locked => const { &[note(46, 60), Note::rest(40), note(46, 90)] },
        Cry::FoeHurt => const { &[note(72, 30), note(56, 50)] },
        Cry::FoeDown => const { &[note(72, 30), note(55, 60), note(50, 60), note(43, 140)] },
        Cry::Hurt => const { &[note(51, 50), note(45, 70)] },
        Cry::Died => const { &[note(57, 120), note(53, 120), note(50, 120), note(45, 400).fading()] },
    }
}

pub const DONE: &[Note] = &[note(64, 110), note(67, 110), note(71, 110), note(76, 330).fading()];
pub const OUT: &[Note] = &[
    note(64, 110),
    note(67, 110),
    note(71, 110),
    note(76, 220),
    note(74, 110),
    note(76, 110),
    note(79, 110),
    note(83, 500).fading(),
];

/// One beat of the song is a note and two that are half as long.
const LONG: u16 = 220;
const SHORT: u16 = LONG / 2;

const fn long(key: u8) -> Note {
    note(key, LONG).at(50).fading()
}

const fn short(key: u8) -> Note {
    note(key, SHORT).at(50).fading()
}

const fn beat(low: u8, high: u8) -> [Note; 3] {
    [long(high), short(low), short(low)]
}

/// Low notes that gallop under a slow line, four beats for each bar.
const SONG: [[Note; 3]; 32] = [
    beat(45, 45),
    beat(45, 60),
    beat(45, 57),
    beat(45, 51),
    beat(45, 45),
    beat(45, 60),
    beat(45, 62),
    beat(45, 63),
    beat(45, 45),
    beat(45, 60),
    beat(45, 57),
    beat(45, 51),
    beat(43, 55),
    beat(43, 58),
    beat(44, 56),
    beat(44, 59),
    beat(50, 50),
    beat(50, 65),
    beat(50, 62),
    beat(50, 56),
    beat(50, 50),
    beat(50, 65),
    beat(50, 67),
    beat(50, 68),
    beat(45, 69),
    beat(45, 68),
    beat(45, 65),
    beat(45, 63),
    beat(43, 58),
    beat(43, 55),
    beat(44, 59),
    beat(44, 56),
];
/// The speaker gets more of it when only this much is left.
const EARLY: u32 = 700;

/// The song, round and round, a few notes at a time.
#[derive(Default)]
pub struct Song {
    /// The note that the speaker does not have yet.
    next: usize,
    /// When it is over with those that it has. None is that it is silent.
    until: Option<u32>,
}

impl Song {
    /// From the first note on, when it does not play.
    pub fn begin(&mut self, now: u32, sound: &mut dyn Sound) {
        if self.until.is_none() {
            self.next = 0;
            let notes = self.beats();
            let count = sound.play(notes);
            self.gave(&notes[..count], now);
        }
    }

    pub fn wakes(&self) -> Option<u32> {
        self.until.map(|until| until.wrapping_sub(EARLY))
    }

    pub fn go_on(&mut self, sound: &mut dyn Sound) {
        let Some(until) = self.until else { return };
        let notes = self.beats();
        let count = sound.add(notes);
        self.gave(&notes[..count], until);
    }

    /// Whoever covers the screen stopped it, or it is not wanted any more.
    pub fn end(&mut self) {
        self.until = None;
    }

    /// What comes next, with no more than half of what there is room for.
    fn beats(&self) -> &'static [Note] {
        let notes = const { &SONG }.as_flattened();
        &notes[self.next..notes.len().min(self.next + 16)]
    }

    fn gave(&mut self, notes: &[Note], from: u32) {
        self.next = (self.next + notes.len()) % SONG.as_flattened().len();
        let time: u32 = notes.iter().filter_map(|note| note.milliseconds).map(u32::from).sum();
        // The speaker takes nothing when something is over the screen.
        self.until = (!notes.is_empty()).then(|| from.wrapping_add(time));
    }
}
