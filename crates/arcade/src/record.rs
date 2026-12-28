// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Files, GameOver, Trouble};

use crate::Best;

/// The best of a game that is saved again and again while it goes on. The game that goes on is not in it, so that it
/// can still beat it at its end, however often it was saved before.
pub struct Record {
    file: Best,
    /// Of the games before this one, as far as this app knows.
    before: u32,
    /// What the card has, as far as this app knows.
    kept: u32,
}

impl Record {
    /// With no card there is still a game. It is only said when there is something to keep.
    pub fn open(file: Best, files: &mut dyn Files) -> Self {
        let kept = file.read(files).unwrap_or(0);
        Self { file, before: kept, kept }
    }

    pub fn with(&self, score: u32) -> u32 {
        self.before.max(score)
    }

    pub const fn is_beaten_by(&self, score: u32) -> bool {
        score > self.before
    }

    /// How a game with this many ends. It is asked after [`Record::keep`], because the card may know of a better one.
    pub const fn ending(&self, score: u32) -> GameOver {
        GameOver::scored(score, self.before)
    }

    /// The game with this many is over for good, and the next one has it to beat.
    pub fn count(&mut self, score: u32) {
        self.before = self.with(score);
    }

    /// Saves what the card does not have yet. The one that is in now may be another one, with more to beat.
    pub fn keep(&mut self, files: &mut dyn Files, score: u32) -> Result<(), Trouble> {
        let most = self.with(score);
        if most <= self.kept {
            return Ok(());
        }
        let there = self.file.read(files)?;
        if there > self.kept {
            self.count(there);
        }
        self.kept = self.file.keep(files, most)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_files::Kind;
    use oxiflipper_kit::Card;
    use oxiflipper_stage::Slot;

    use super::*;

    const FILE: Best = Best::Ours(&[Kind { name: "Best", versions: 1..=1, kind: () }]);
    const FIVE: Card = Card::In(&[("best.txt", "Filetype: Best\nVersion: 1\nBest: 5\n")]);

    /// Each pause saves it, and the end still has to say that it is a new one.
    #[test]
    fn a_game_can_still_beat_the_best_after_it_was_saved() {
        let mut slot = Slot::new(FIVE);
        let mut record = Record::open(FILE, &mut slot);
        for score in [5, 6, 6] {
            assert_eq!(record.is_beaten_by(score), score > 5);
            assert_eq!(record.keep(&mut slot, score), Ok(()));
            assert_eq!(FILE.read(&mut slot), Ok(score));
        }
        assert!(record.is_beaten_by(6));
        record.count(6);
        assert!(!record.is_beaten_by(6));
    }

    #[test]
    fn a_card_that_comes_later_may_have_more() {
        let mut record = Record::open(FILE, &mut Slot::new(Card::Out));
        assert_eq!(record.keep(&mut Slot::new(Card::Out), 5), Err(Trouble::NoCard));
        assert!(record.is_beaten_by(5));
        assert_eq!(record.keep(&mut Slot::new(FIVE), 5), Ok(()));
        assert!(!record.is_beaten_by(5));
    }
}
