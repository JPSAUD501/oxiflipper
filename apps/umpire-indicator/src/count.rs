// SPDX-License-Identifier: GPL-3.0-only

//! What an umpire counts, and the way back when it was the wrong key.

/// The most of each that the count shows. One more ends the turn of the batter, or the half of the inning.
pub const BALLS: u8 = 3;
pub const STRIKES: u8 = 2;
pub const OUTS: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Count {
    pub balls: u8,
    pub strikes: u8,
    pub outs: u8,
}

/// What a count brought to its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ended {
    Walk,
    Strikeout,
    /// The third out.
    Half,
}

/// How many counts there are to go back to, with the one that is there.
const KEPT: usize = 24;

/// The counts one after the other. The last one is there now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Counts {
    all: [Count; KEPT],
    /// How many of them came before the one that is there.
    before: usize,
}

impl Count {
    pub const ZERO: Self = Self { balls: 0, strikes: 0, outs: 0 };

    pub const fn is_real(self) -> bool {
        self.balls <= BALLS && self.strikes <= STRIKES && self.outs <= OUTS
    }

    /// Another batter, with the same outs.
    pub const fn next_batter(self) -> Self {
        Self { outs: self.outs, ..Self::ZERO }
    }

    pub const fn ball(self) -> (Self, Option<Ended>) {
        if self.balls < BALLS {
            (Self { balls: self.balls + 1, ..self }, None)
        } else {
            (self.next_batter(), Some(Ended::Walk))
        }
    }

    pub const fn strike(self) -> (Self, Option<Ended>) {
        if self.strikes < STRIKES {
            return (Self { strikes: self.strikes + 1, ..self }, None);
        }
        match self.next_batter().out() {
            (count, None) => (count, Some(Ended::Strikeout)),
            half => half,
        }
    }

    /// It may be a runner, so the count of the batter stays.
    pub const fn out(self) -> (Self, Option<Ended>) {
        if self.outs < OUTS { (Self { outs: self.outs + 1, ..self }, None) } else { (Self::ZERO, Some(Ended::Half)) }
    }
}

impl Counts {
    pub const fn new() -> Self {
        Self { all: [Count::ZERO; KEPT], before: 0 }
    }

    pub const fn now(&self) -> Count {
        self.all[self.before]
    }

    pub fn all(&self) -> &[Count] {
        &self.all[..=self.before]
    }

    /// The oldest one goes away when there is no room.
    pub fn add(&mut self, count: Count) {
        if self.before + 1 < KEPT {
            self.before += 1;
        } else {
            self.all.rotate_left(1);
        }
        self.all[self.before] = count;
    }

    pub const fn can_undo(&self) -> bool {
        self.before > 0
    }

    pub fn undo(&mut self) {
        self.before = self.before.saturating_sub(1);
    }

    /// Those of a file. None when there is none, or one that cannot be.
    pub fn from_all(all: impl Iterator<Item = Option<Count>>) -> Option<Self> {
        let mut counts: Option<Self> = None;
        for count in all {
            let count = count.filter(|count| count.is_real())?;
            match &mut counts {
                Some(counts) => counts.add(count),
                None => counts = Some(Self { all: [count; KEPT], before: 0 }),
            }
        }
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_go_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/umpire").cases() {
            let digits: Vec<u8> = case.name().bytes().map(|digit| digit - b'0').collect();
            let count = Count { balls: digits[0], strikes: digits[1], outs: digits[2] };
            let (ball, strike, out) = (count.ball().0, count.strike().0, count.out().0);
            for (after, key) in [(ball, "ball"), (strike, "strike"), (out, "out"), (Count::ZERO, "clear")] {
                let Count { balls, strikes, outs } = after;
                assert_eq!(format!("{balls}{strikes}{outs}"), case.get(key), "{} {key}", case.name());
            }
        }
    }

    #[test]
    fn the_way_back_ends_where_the_oldest_one_went_away() {
        let mut counts = Counts::new();
        for at in 0..100 {
            counts.add(Count { balls: at % 4, ..Count::ZERO });
        }
        let mut back = 0;
        while counts.can_undo() {
            assert_eq!(counts.now().balls, (99 - back) % 4);
            counts.undo();
            back += 1;
        }
        assert_eq!(usize::from(back), KEPT - 1);
    }
}
