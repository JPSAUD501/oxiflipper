// SPDX-License-Identifier: GPL-3.0-only

//! What five cards are, and what each game pays for that. Momentum names these eleven games in its source and always
//! plays the 9/6 one of Jacks or Better. The tables of the others are from the pages of each game on
//! <https://wizardofodds.com/games/video-poker/tables/>, for a bet of five coins, where a royal flush pays 800 for each.

use oxiflipper_cards::{Card, Rank};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hand {
    RoyalFlush,
    StraightFlush,
    Four {
        of: Fours,
        has_kicker: bool,
    },
    FullHouse,
    Flush,
    Straight,
    ThreeOfAKind,
    TwoPair,
    /// With this or more, in the game that is played.
    Pair,
    Nothing,
}

/// The games that pay more for some of the hands with four of a kind tell these apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fours {
    Aces,
    /// From 2 to 4.
    Low,
    /// From 5 to the king.
    Rest,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Game {
    AllAmerican,
    TensOrBetter,
    BonusPoker,
    DoubleBonus,
    /// It is known as Double Double Bonus. The name is the one of Momentum.
    DoubleBonusBonus,
    JacksOrBetter,
    JacksOrBetter95,
    JacksOrBetter86,
    JacksOrBetter85,
    JacksOrBetter75,
    JacksOrBetter65,
}

/// The most lines that a table has.
pub const LONGEST: usize = 13;

impl Game {
    /// In the order of Momentum.
    pub const ALL: [Self; 11] = [
        Self::AllAmerican,
        Self::TensOrBetter,
        Self::BonusPoker,
        Self::DoubleBonus,
        Self::DoubleBonusBonus,
        Self::JacksOrBetter,
        Self::JacksOrBetter95,
        Self::JacksOrBetter86,
        Self::JacksOrBetter85,
        Self::JacksOrBetter75,
        Self::JacksOrBetter65,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::AllAmerican => "All American",
            Self::TensOrBetter => "Tens or Better",
            Self::BonusPoker => "Bonus Poker",
            Self::DoubleBonus => "Double Bonus",
            Self::DoubleBonusBonus => "Double Bonus Bonus",
            Self::JacksOrBetter => "Jacks or Better",
            Self::JacksOrBetter95 => "9/5 Jacks or Better",
            Self::JacksOrBetter86 => "8/6 Jacks or Better",
            Self::JacksOrBetter85 => "8/5 Jacks or Better",
            Self::JacksOrBetter75 => "7/5 Jacks or Better",
            Self::JacksOrBetter65 => "6/5 Jacks or Better",
        }
    }

    /// The hands of its table that pay, from the best one. Four of a kind has a line for each price.
    pub fn table(self) -> impl Iterator<Item = Hand> {
        let four = |of, has_kicker| Hand::Four { of, has_kicker };
        let fours = match self {
            Self::DoubleBonusBonus => [
                Some(four(Fours::Aces, true)),
                Some(four(Fours::Aces, false)),
                Some(four(Fours::Low, true)),
                Some(four(Fours::Low, false)),
                Some(four(Fours::Rest, false)),
            ],
            Self::BonusPoker | Self::DoubleBonus => {
                let each = [Fours::Aces, Fours::Low, Fours::Rest].map(|of| Some(four(of, false)));
                [each[0], each[1], each[2], None, None]
            }
            _ => [Some(four(Fours::Rest, false)), None, None, None, None],
        };
        let rest =
            [Hand::FullHouse, Hand::Flush, Hand::Straight, Hand::ThreeOfAKind, Hand::TwoPair, Hand::Pair].map(Some);
        [Some(Hand::RoyalFlush), Some(Hand::StraightFlush)].into_iter().chain(fours).chain(rest).flatten()
    }

    /// The price of four of a kind is not the same for all of them.
    pub const fn tells_fours_apart(self) -> bool {
        matches!(self, Self::BonusPoker | Self::DoubleBonus | Self::DoubleBonusBonus)
    }

    /// How many times the bet comes back.
    pub const fn pays(self, hand: Hand) -> u32 {
        match hand {
            Hand::RoyalFlush => 800,
            Hand::StraightFlush => match self {
                Self::AllAmerican => 200,
                _ => 50,
            },
            Hand::Four { of, has_kicker } => match (self, of) {
                (Self::AllAmerican, _) => 40,
                (Self::BonusPoker, Fours::Aces) => 80,
                (Self::BonusPoker, Fours::Low) => 40,
                (Self::DoubleBonusBonus, Fours::Aces) if has_kicker => 400,
                (Self::DoubleBonusBonus, Fours::Low) if has_kicker => 160,
                (Self::DoubleBonus | Self::DoubleBonusBonus, Fours::Aces) => 160,
                (Self::DoubleBonus | Self::DoubleBonusBonus, Fours::Low) => 80,
                (Self::DoubleBonus | Self::DoubleBonusBonus, Fours::Rest) => 50,
                _ => 25,
            },
            Hand::FullHouse => match self {
                Self::DoubleBonus => 10,
                Self::DoubleBonusBonus | Self::JacksOrBetter | Self::JacksOrBetter95 => 9,
                Self::AllAmerican | Self::BonusPoker | Self::JacksOrBetter86 | Self::JacksOrBetter85 => 8,
                Self::JacksOrBetter75 => 7,
                Self::TensOrBetter | Self::JacksOrBetter65 => 6,
            },
            Hand::Flush => match self {
                Self::AllAmerican => 8,
                Self::DoubleBonus => 7,
                Self::DoubleBonusBonus | Self::JacksOrBetter | Self::JacksOrBetter86 => 6,
                Self::TensOrBetter
                | Self::BonusPoker
                | Self::JacksOrBetter95
                | Self::JacksOrBetter85
                | Self::JacksOrBetter75
                | Self::JacksOrBetter65 => 5,
            },
            Hand::Straight => match self {
                Self::AllAmerican => 8,
                Self::DoubleBonus => 5,
                _ => 4,
            },
            Hand::ThreeOfAKind => 3,
            Hand::TwoPair => match self {
                Self::AllAmerican | Self::DoubleBonus | Self::DoubleBonusBonus => 1,
                _ => 2,
            },
            Hand::Pair => 1,
            Hand::Nothing => 0,
        }
    }

    /// The lowest pair that pays.
    pub const fn least_pair(self) -> Rank {
        match self {
            Self::TensOrBetter => Rank::Ten,
            _ => Rank::Jack,
        }
    }

    pub fn read(self, cards: &[Card; 5]) -> Hand {
        let mut counts = [0; 14];
        for card in cards {
            counts[card.rank as usize] += 1;
        }
        let has = |count: u8| counts.contains(&count);
        let is_flush = cards.iter().all(|card| card.suit == cards[0].suit);
        // Five that are all different and near enough. The ace is also over the king.
        let lowest = cards.iter().map(|card| card.rank as usize).min().unwrap_or(0);
        let highest = cards.iter().map(|card| card.rank as usize).max().unwrap_or(0);
        let is_highest = counts[1] == 1 && counts[10..].iter().all(|count| *count == 1);
        let is_straight = is_highest || !has(2) && !has(3) && !has(4) && highest - lowest == 4;
        if is_flush && is_highest {
            Hand::RoyalFlush
        } else if is_flush && is_straight {
            Hand::StraightFlush
        } else if let Some(rank) = counts.iter().position(|count| *count == 4) {
            let of = match rank {
                1 => Fours::Aces,
                2..=4 => Fours::Low,
                _ => Fours::Rest,
            };
            let kicker = counts.iter().position(|count| *count == 1).unwrap_or(0);
            Hand::Four { of, has_kicker: of != Fours::Rest && kicker <= 4 }
        } else if has(3) && has(2) {
            Hand::FullHouse
        } else if is_flush {
            Hand::Flush
        } else if is_straight {
            Hand::Straight
        } else if has(3) {
            Hand::ThreeOfAKind
        } else if counts.iter().filter(|count| **count == 2).count() == 2 {
            Hand::TwoPair
        } else if counts[1] == 2 || counts[self.least_pair() as usize..].contains(&2) {
            Hand::Pair
        } else {
            Hand::Nothing
        }
    }
}

#[cfg(test)]
mod tests;
