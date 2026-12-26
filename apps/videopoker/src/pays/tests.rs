// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const NAMES: [&str; 10] = [
    "Royal Flush",
    "Straight Flush",
    "Four of a Kind",
    "Full House",
    "Flush",
    "Straight",
    "Three of a Kind",
    "Two Pair",
    "Pair",
    "Nothing",
];

const fn place(hand: Hand) -> usize {
    match hand {
        Hand::RoyalFlush => 0,
        Hand::StraightFlush => 1,
        Hand::Four { .. } => 2,
        Hand::FullHouse => 3,
        Hand::Flush => 4,
        Hand::Straight => 5,
        Hand::ThreeOfAKind => 6,
        Hand::TwoPair => 7,
        Hand::Pair => 8,
        Hand::Nothing => 9,
    }
}

/// Momentum pays the 9/6 table whatever the game is called, so the price is only that of this one.
#[test]
fn a_hand_is_and_pays_what_it_does_in_momentum() {
    let golden = oxiflipper_golden::open("apps/videopoker");
    for game in [Game::JacksOrBetter, Game::TensOrBetter] {
        let case = golden.cases().iter().find(|case| case.name() == game.name()).expect("the game");
        for (theirs, hand) in case.fields() {
            let cards: Vec<Card> = hand.split(' ').map(|card| card.parse().expect("a card")).collect();
            let is = game.read(&cards.try_into().expect("five cards"));
            let ours = format!("{} {}", NAMES[place(is)], Game::JacksOrBetter.pays(is));
            assert_eq!(ours, theirs, "{hand}");
        }
    }
}

/// All the 2,598,960 hands that there are.
#[test]
fn there_are_as_many_of_each_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/videopoker");
    let pack = Card::PACK;
    for game in [Game::JacksOrBetter, Game::TensOrBetter] {
        let mut counts = [0; 10];
        for a in 0..52 {
            for b in a + 1..52 {
                for c in b + 1..52 {
                    for d in c + 1..52 {
                        for e in d + 1..52 {
                            counts[place(game.read(&[pack[a], pack[b], pack[c], pack[d], pack[e]]))] += 1;
                        }
                    }
                }
            }
        }
        let name = format!("how many of each, {}", game.name());
        let case = golden.cases().iter().find(|case| case.name() == name).expect("the counts");
        for (name, count) in NAMES.iter().zip(counts) {
            assert_eq!(case.get(name), count.to_string(), "{name}, {}", game.name());
        }
    }
}
