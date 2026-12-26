// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Random;

/// The most dice at once.
pub const MOST: u8 = 6;

/// What can be rolled.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// With so many faces.
    Die(u8),
    War,
    Ball,
    DevilBall,
    Dare,
}

impl Kind {
    /// In the order in which Right goes through them, which goes round.
    pub const ALL: [Self; 15] = [
        Self::Die(20),
        Self::Die(100),
        Self::War,
        Self::Ball,
        Self::DevilBall,
        Self::Dare,
        Self::Die(59),
        Self::Die(69),
        Self::Die(2),
        Self::Die(3),
        Self::Die(4),
        Self::Die(6),
        Self::Die(8),
        Self::Die(10),
        Self::Die(12),
    ];

    pub fn roll(self, count: u8, random: &mut Random) -> Fell {
        match self {
            Self::Die(faces) => {
                let mut dice = [None; MOST as usize];
                for die in &mut dice[..usize::from(count)] {
                    *die = Some(random.below(faces.into()) as u8 + 1);
                }
                Fell::Dice(dice)
            }
            Self::War => {
                let one = random.below(52) as u8;
                let other = random.below(51) as u8;
                // One of the others.
                Fell::Cards([Card(one), Card(other + u8::from(other >= one))])
            }
            Self::Ball | Self::DevilBall => Fell::Answer(random.below(20) as usize),
            Self::Dare => Fell::Dare([(); 4].map(|()| random.below(6) as usize)),
        }
    }
}

/// What came of a roll.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fell {
    Dice([Option<u8>; MOST as usize]),
    /// Of the first player and of the second one.
    Cards([Card; 2]),
    Answer(usize),
    Dare([usize; 4]),
}

/// A card of a deck of 52, from the lowest to the highest.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Card(pub u8);

/// From the lowest to the highest, for two cards of the same rank.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Suit {
    Hearts,
    Clubs,
    Diamonds,
    Spades,
}

impl Card {
    pub fn rank(self) -> &'static str {
        const RANKS: [&str; 13] = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A"];
        RANKS[usize::from(self.0 / 4) % RANKS.len()]
    }

    pub const fn suit(self) -> Suit {
        match self.0 % 4 {
            0 => Suit::Hearts,
            1 => Suit::Clubs,
            2 => Suit::Diamonds,
            _ => Suit::Spades,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kinds_and_their_faces_are_those_of_momentum() {
        let golden = oxiflipper_golden::open("apps/multi-dice");
        let cases = golden.cases();
        let named = |kind: Kind| match kind {
            Kind::Die(faces) => format!("d{faces}, OK says Roll"),
            Kind::War => "WAR, OK says Draw".to_owned(),
            Kind::Ball => "8BALL, OK says Shake".to_owned(),
            Kind::DevilBall => "DBALL, OK says Shake".to_owned(),
            Kind::Dare => "WEED, OK says Roll".to_owned(),
        };
        let kinds: Vec<_> = cases[0].all("kind").map(str::to_owned).collect();
        assert_eq!(Kind::ALL.map(named).to_vec(), kinds);

        let mut random = Random::new(2026);
        for kind in Kind::ALL {
            let Kind::Die(faces) = kind else { continue };
            let case = cases.iter().find(|case| case.name() == format!("d{faces}")).expect("a case for each die");
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..2_000 {
                let Fell::Dice(dice) = kind.roll(MOST, &mut random) else { panic!("{kind:?} is a die") };
                seen.extend(dice.map(|die| die.expect("six of them")));
            }
            let bounds = [case.get("lowest"), case.get("highest")].map(|face| face.parse::<u8>().expect("a face"));
            assert_eq!([*seen.first().expect("one"), *seen.last().expect("one")], bounds);
            assert_eq!(seen.len(), usize::from(faces), "every face comes");
        }
    }

    #[test]
    fn the_higher_card_is_the_one_that_wins_in_momentum() {
        let golden = oxiflipper_golden::open("apps/multi-dice");
        let name = |card: Card| {
            let suit = match card.suit() {
                Suit::Hearts => 'H',
                Suit::Clubs => 'C',
                Suit::Diamonds => 'D',
                Suit::Spades => 'S',
            };
            format!("{}{suit}", card.rank())
        };
        for one in (0..52).map(Card) {
            let case = golden.cases().iter().find(|case| case.name() == name(one)).expect("a case for each card");
            let signs: String = (0..52)
                .map(|other| match one.cmp(&Card(other)) {
                    std::cmp::Ordering::Less => '<',
                    std::cmp::Ordering::Equal => '-',
                    std::cmp::Ordering::Greater => '>',
                })
                .collect();
            assert_eq!(signs, case.get("against each"), "{}", case.name());
        }
    }

    #[test]
    fn a_draw_never_has_the_same_card_twice() {
        let mut random = Random::new(2026);
        for _ in 0..20_000 {
            let Fell::Cards([one, other]) = Kind::War.roll(1, &mut random) else { panic!("cards") };
            assert!(one != other && one.0 < 52 && other.0 < 52);
        }
    }
}
