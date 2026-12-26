// SPDX-License-Identifier: GPL-3.0-only

//! What a spin costs and gives. Money is counted in sixths, because a third and a half of a bet go into it, and nothing
//! is ever rounded.

use oxiflipper_kit::Random;

pub const PARTS: u64 = 6;
pub const REELS: usize = 4;
pub const BET_STEP: u32 = 10;
/// With more than this a win would not fit on the display in portrait.
const MOST: u64 = 9_999_999 * PARTS;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Symbol {
    PlainTwo,
    Three,
    Four,
    /// Worth the same as the plain one, but not alike.
    DarkTwo,
    Five,
}

impl Symbol {
    pub const ALL: [Self; 5] = [Self::PlainTwo, Self::Three, Self::Four, Self::DarkTwo, Self::Five];

    const fn worth(self) -> u64 {
        match self {
            Self::PlainTwo | Self::DarkTwo => 2,
            Self::Three => 3,
            Self::Four => 4,
            Self::Five => 5,
        }
    }
}

/// Where the reels stop. The ones that do not turn this time are the last ones.
pub type Reels = [Option<Symbol>; REELS];

#[derive(Clone, Copy, Debug)]
pub struct Spin {
    pub reels: Reels,
    /// In sixths, without the bet.
    pub win: u64,
    /// What the money gets once they stop: the win and the bet.
    pub gets: u64,
}

impl Spin {
    pub fn count(&self) -> usize {
        self.reels.iter().flatten().count()
    }

    /// Whether this reel is one of those that win.
    pub fn has_won(&self, at: usize) -> bool {
        self.reels[at].is_some_and(|symbol| alike(&self.reels, symbol) > 1)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Game {
    /// In sixths.
    pub money: u64,
    pub bet: u32,
}

impl Game {
    pub const NEW: Self = Self { money: 1500 * PARTS, bet: 300 };

    /// None when it cannot be, whatever wrote it.
    pub fn checked(money: u64, bet: u32) -> Option<Self> {
        let game = Self { money, bet };
        let is_step = bet >= BET_STEP && bet.is_multiple_of(BET_STEP);
        (money <= MOST && is_step && (bet <= game.most() || game.is_lost())).then_some(game)
    }

    /// Not even the lowest bet can be paid.
    pub const fn is_lost(&self) -> bool {
        self.money < BET_STEP as u64 * PARTS
    }

    /// The highest bet.
    const fn most(&self) -> u32 {
        (self.money / PARTS) as u32 / BET_STEP * BET_STEP
    }

    pub fn raise(&mut self, by: u32) {
        self.bet = self.bet.saturating_add(by).min(self.most()).max(BET_STEP);
    }

    pub fn lower(&mut self, by: u32) {
        self.bet = self.bet.saturating_sub(by).max(BET_STEP);
    }

    pub fn spin(&mut self, random: &mut Random) -> Option<Spin> {
        let count = 2 + random.below(3) as usize;
        let mut reels = [None; REELS];
        for reel in &mut reels[..count] {
            *reel = Some(Symbol::ALL[random.below(Symbol::ALL.len() as u32) as usize]);
        }
        self.play(reels)
    }

    /// The money is right from here on. While the reels turn, the screen still leaves out what the spin gets.
    fn play(&mut self, reels: Reels) -> Option<Spin> {
        let bet = u64::from(self.bet) * PARTS;
        let left = self.money.checked_sub(bet)?;
        let win = win(&reels, self.bet);
        self.money = if win > 0 { (left + bet + win).min(MOST) } else { left };
        let gets = self.money - left;
        // What was lost may be more than what is left for the next one.
        self.bet = self.bet.min(self.most()).max(BET_STEP);
        Some(Spin { reels, win, gets })
    }
}

fn alike(reels: &Reels, symbol: Symbol) -> usize {
    reels.iter().filter(|reel| **reel == Some(symbol)).count()
}

/// In sixths.
fn win(reels: &Reels, bet: u32) -> u64 {
    let each = Symbol::ALL.map(|symbol| {
        let part = match alike(reels, symbol) {
            0 | 1 => 0,
            2 => PARTS / 3,
            3 => PARTS / 2,
            _ => PARTS,
        };
        u64::from(bet) * symbol.worth() * part
    });
    each.iter().sum()
}

/// A wheel turns by as much as in Momentum: ten steps, slower with each picture, and the next one starts four pictures
/// after it. A picture there is a tenth of a second, and here each one has another in between.
pub const PICTURE: u32 = 50;
const LAST: u32 = 42;
const APART: u32 = 8;
/// From one symbol to the next one, in dots.
pub const PITCH: i32 = 21;
pub const STEPS: i32 = 11;

/// How long all of them turn.
pub const fn lasts(count: usize) -> u32 {
    (LAST + APART * (count as u32 - 1)) * PICTURE
}

/// How far a reel went, in dots, this long after the first one started.
pub const fn turned(at: usize, time: u32) -> i32 {
    let picture = (time / PICTURE).saturating_sub(APART * at as u32);
    let picture = if picture > LAST { LAST } else { picture } as i32;
    (86 - picture) * picture / 8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn symbol(name: &str) -> Symbol {
        match name {
            "x2" => Symbol::PlainTwo,
            "x2_2" => Symbol::DarkTwo,
            "x3" => Symbol::Three,
            "x4" => Symbol::Four,
            "x5" => Symbol::Five,
            _ => panic!("no symbol is called {name}"),
        }
    }

    fn reels(names: &str) -> Reels {
        let mut reels = [None; REELS];
        for (reel, name) in reels.iter_mut().zip(names.split(' ')) {
            *reel = Some(symbol(name));
        }
        reels
    }

    /// As Momentum writes it, rounded to so many decimals.
    fn rounded(sixths: u64, decimals: usize) -> String {
        format!("{:.decimals$}", sixths as f64 / PARTS as f64)
    }

    #[test]
    fn every_spin_gives_what_it_gives_in_momentum() {
        let golden = oxiflipper_golden::open("apps/slotmachine");
        let cases = golden.cases().iter().filter(|case| case.name().contains(" for "));
        let mut count = 0;
        for case in cases {
            let bet = case.get("bet").parse().expect("a bet");
            let mut game = Game { bet, ..Game::NEW };
            let spin = game.play(reels(case.get("reels"))).expect("the bet can be paid");
            let win = case.get("win");
            assert_eq!(rounded(spin.win, if win == "0" { 0 } else { 2 }), win, "{}", case.name());
            assert_eq!(rounded(game.money, 0), case.get("money after"), "{}", case.name());
            // Momentum adds up thirds that are not exact, so a win of 860 is a best of 859 there.
            let (best, whole) = (case.get("best").parse::<u64>().expect("a number"), spin.win / PARTS);
            assert!(best == whole || (spin.win.is_multiple_of(PARTS) && best + 1 == whole), "{}", case.name());
            count += 1;
        }
        assert_eq!(count, 120);
    }

    #[test]
    fn whole_games_go_as_in_momentum() {
        let golden = oxiflipper_golden::open("apps/slotmachine");
        let mut count = 0;
        for case in golden.cases().iter().filter(|case| case.name().starts_with("game")) {
            let (mut game, mut best) = (Game::NEW, 0);
            for line in case.all("spin") {
                let (bet, rest) = line.split_once(" on ").expect("a bet");
                let (names, rest) = rest.split_once(" wins ").expect("reels");
                let (win, rest) = rest.split_once(", money ").expect("a win");
                let (money, high) = rest.split_once(", best ").expect("the money");
                let bet = bet.parse().expect("a bet");
                game = Game::checked(game.money, bet).expect("a bet that Momentum lets through");
                let spin = game.play(reels(names)).expect("the bet can be paid");
                best = best.max(spin.win / PARTS);
                assert_eq!(rounded(spin.win, if win == "0" { 0 } else { 2 }), win, "{line}");
                assert_eq!((rounded(game.money, 0), best.to_string()), (money.to_owned(), high.to_owned()), "{line}");
                count += 1;
            }
        }
        assert!(count > 100);
    }

    #[test]
    fn the_reels_turn_for_as_long_as_in_momentum() {
        let golden = oxiflipper_golden::open("apps/slotmachine");
        for count in 2..=REELS {
            let case = golden.cases().iter().find(|case| case.name() == format!("spin {count}")).expect("a case");
            let pictures: u32 = case.get("pictures").parse().expect("a number");
            // The first picture is of no time at all.
            assert_eq!(lasts(count), (pictures - 1) * 100);
            for at in 0..count {
                assert_eq!(turned(at, lasts(count)), PITCH * STEPS);
                assert!(turned(at, 100 * 4 * at as u32) == 0 && turned(at, 100 * (4 * at as u32 + 1)) > 0);
            }
            assert!(turned(count - 1, lasts(count) - PICTURE) < PITCH * STEPS);
        }
    }

    #[test]
    fn the_bet_can_be_paid_after_any_spin() {
        let mut random = Random::new(2026);
        let mut game = Game::NEW;
        for _ in 0..20_000 {
            if game.is_lost() {
                game = Game::NEW;
            }
            if random.below(2) == 0 {
                game.raise(BET_STEP * random.below(900_000))
            } else {
                game.lower(BET_STEP * random.below(90))
            }
            let before = game.money;
            let spin = game.spin(&mut random).expect("the bet can be paid");
            assert!((2..=REELS).contains(&spin.count()));
            assert!(spin.win > 0 || game.money < before);
            assert_eq!(Game::checked(game.money, game.bet), Some(game));
        }
    }
}
