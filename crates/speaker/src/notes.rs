// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{NOTES, Note, Pitch};

/// The notes that an app gave and that are not over yet. Each begins as the one before ends, whenever somebody looks.
/// Times are in milliseconds.
#[derive(Clone, Debug)]
pub struct Notes {
    waiting: [Note; NOTES],
    count: usize,
    /// When the first of them began.
    since: u64,
}

/// What the speaker gives now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Heard {
    pub pitch: Pitch,
    /// In thousandths of what the person allows. 0 is a rest.
    pub strength: u16,
    /// When it is something else. None is not before there are other notes.
    pub until: Option<u64>,
}

impl Notes {
    pub const NONE: Self = Self { waiting: [Note::held(Pitch(0)).at(0); NOTES], count: 0, since: 0 };

    /// Adds as many as there is room for, and says how many. Nothing comes after a note without an end.
    pub fn add(&mut self, notes: &[Note], now: u64) -> usize {
        self.pass(now);
        if self.count == 0 {
            self.since = now;
        }
        let before = self.count;
        for note in notes {
            if self.has_no_end() || self.count == NOTES {
                break;
            }
            self.waiting[self.count] = *note;
            self.count += 1;
        }
        self.count - before
    }

    /// The last one goes on until something else plays.
    pub fn has_no_end(&self) -> bool {
        self.waiting[..self.count].last().is_some_and(|last| last.milliseconds.is_none())
    }

    /// None is that all of them are over.
    pub fn heard(&mut self, now: u64) -> Option<Heard> {
        /// How long a note that gets weaker stays the same. The next step is 2 percent less.
        const STEP: u64 = 8;
        self.pass(now);
        let note = self.waiting[..self.count].first()?;
        let end = end(self.since, note);
        if note.volume == 0 || note.pitch.0 == 0 {
            return Some(Heard { pitch: note.pitch, strength: 0, until: end });
        }
        let left = if note.fades { left(now - self.since) } else { 1000 };
        let step = note.fades.then_some(now + STEP);
        Some(Heard {
            pitch: note.pitch,
            strength: (u32::from(note.volume.min(100)) * left / 100) as u16,
            until: end.into_iter().chain(step).min(),
        })
    }

    /// Forgets the ones that are over.
    fn pass(&mut self, now: u64) {
        let mut over = 0;
        while let Some(end) = self.waiting[over..self.count].first().and_then(|note| end(self.since, note))
            && end <= now
        {
            self.since = end;
            over += 1;
        }
        self.waiting.copy_within(over..self.count, 0);
        self.count -= over;
    }
}

fn end(since: u64, note: &Note) -> Option<u64> {
    note.milliseconds.map(|time| since + u64::from(time))
}

/// What is left of a note that gets weaker, in thousandths: half of it after each 254 ms, and a straight line between.
fn left(age: u64) -> u32 {
    const HALF: u64 = 254;
    let whole = 1000 >> (age / HALF).min(16);
    (whole - whole * (age % HALF) / (2 * HALF)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tune_keeps_its_time_however_late_somebody_looks() {
        let (one, other) = (Pitch::hertz(440), Pitch::hertz(880));
        let mut notes = Notes::NONE;
        assert_eq!(notes.add(&[Note::new(one, 100), Note::rest(50), Note::new(other, 100).at(50)], 1000), 3);
        let heard = |pitch, strength, until| Some(Heard { pitch, strength, until });
        assert_eq!(notes.heard(1099), heard(one, 1000, Some(1100)));
        assert_eq!(notes.heard(1100), heard(Pitch(0), 0, Some(1150)));
        // One more comes in time, begins as the last one ends, and has no end of its own.
        assert_eq!(notes.add(&[Note::held(one), Note::new(other, 10)], 1180), 1);
        assert_eq!(notes.heard(1240), heard(other, 500, Some(1250)));
        assert_eq!(notes.heard(9000), heard(one, 1000, None));
    }

    #[test]
    fn a_full_line_takes_no_more_and_the_next_tune_begins_when_it_comes() {
        let note = Note::new(Pitch::hertz(440), 10);
        let mut notes = Notes::NONE;
        assert_eq!(notes.add(&[note; NOTES + 1], 0), NOTES);
        assert!(notes.heard(319).is_some());
        assert_eq!(notes.heard(320), None);
        assert_eq!(notes.add(&[note], 500), 1);
        assert_eq!(notes.heard(500).and_then(|heard| heard.until), Some(510));
    }

    #[test]
    fn a_string_is_half_as_loud_after_254_ms() {
        let mut notes = Notes::NONE;
        notes.add(&[Note::new(Pitch::hertz(440), 600).fading()], 0);
        let heard = [0, 254, 381, 508, 599].map(|now| notes.heard(now).map(|heard| (heard.strength, heard.until)));
        let expected = [(1000, Some(8)), (500, Some(262)), (375, Some(389)), (250, Some(516)), (206, Some(600))];
        assert_eq!(heard, expected.map(Some));
    }
}
