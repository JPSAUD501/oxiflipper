// SPDX-License-Identifier: GPL-3.0-only

//! The most zombies of any game, in a file of its own. Momentum's Zombiez keeps nothing, so there is no format to
//! follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "best.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Zombiez Best", versions: 1..=1, kind: () }];

/// The game that goes on is not in it, so that it can still beat it at its end, however often it was saved before.
pub struct Best {
    /// Of the games before this one, as far as this app knows.
    before: u16,
    /// What the card has, as far as this app knows.
    kept: u16,
}

impl Best {
    /// With no card there is still a game. It is only said when there is something to keep.
    pub fn open(files: &mut dyn Files) -> Self {
        let kept = read(files).unwrap_or(0);
        Self { before: kept, kept }
    }

    pub fn with(&self, score: u16) -> u16 {
        self.before.max(score)
    }

    pub const fn is_beaten_by(&self, score: u16) -> bool {
        score > self.before
    }

    /// The game with this many is over for good, and the next one has it to beat.
    pub fn count(&mut self, score: u16) {
        self.before = self.with(score);
    }

    /// Saves what the card does not have yet. The card is asked again, because the one that was in when the app opened
    /// may be another one.
    pub fn keep(&mut self, files: &mut dyn Files, score: u16) -> Result<(), Trouble> {
        let most = self.with(score);
        if most <= self.kept {
            return Ok(());
        }
        let there = read(files)?;
        if there > self.kept {
            self.count(there);
        }
        if most > there {
            let count = Line::Field("Zombies", Data::Number(most.into()));
            save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([count]))?;
        }
        self.kept = most.max(there);
        Ok(())
    }
}

/// Zero when there is none yet, or when what the file says is not one.
fn read(files: &mut dyn Files) -> Result<u16, Trouble> {
    let mut start = Header::new(KINDS);
    let mut best = 0;
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Zombies") {
            best = field.value.beginning().trim().parse().unwrap_or(0);
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Ok(best),
        Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(0),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_kit::Card;
    use oxiflipper_stage::Slot;

    use super::*;

    /// Each pause saves it, and the end still has to say that it is a new one.
    #[test]
    fn a_game_can_still_beat_the_best_after_it_was_saved() {
        const THREE: &str = "Filetype: Oxiflipper Zombiez Best\nVersion: 1\nZombies: 3\n";
        let mut slot = Slot::new(Card::In(&[(FILE, THREE)]));
        let mut best = Best::open(&mut slot);
        for score in [3, 4, 4] {
            assert_eq!(best.is_beaten_by(score), score > 3);
            assert_eq!(best.keep(&mut slot, score), Ok(()));
            assert_eq!(read(&mut slot), Ok(score));
        }
        assert!(best.is_beaten_by(4));
        best.count(4);
        assert!(!best.is_beaten_by(4));
    }

    #[test]
    fn a_card_that_comes_later_may_have_more() {
        const FIVE: &str = "Filetype: Oxiflipper Zombiez Best\nVersion: 1\nZombies: 5\n";
        let mut best = Best::open(&mut Slot::new(Card::Out));
        assert_eq!(best.keep(&mut Slot::new(Card::Out), 5), Err(Trouble::NoCard));
        assert!(best.is_beaten_by(5));
        assert_eq!(best.keep(&mut Slot::new(Card::In(&[(FILE, FIVE)])), 5), Ok(()));
        assert!(!best.is_beaten_by(5));
    }
}
