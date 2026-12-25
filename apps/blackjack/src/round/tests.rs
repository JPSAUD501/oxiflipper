// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn cards(text: &str) -> Vec<Card> {
    text.split_whitespace().map(|card| card.parse().expect("a card")).collect()
}

#[test]
fn a_hand_is_worth_what_it_is_in_momentum() {
    let golden = oxiflipper_golden::open("apps/blackjack");
    for (count, hand) in golden.cases()[0].fields() {
        assert_eq!(total(&cards(hand)).to_string(), count, "{hand}");
    }
}

/// The same cards come from the deck, and the player does the same. In the end each has as many cards as there, and the
/// money is the same.
#[test]
fn a_game_goes_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/blackjack");
    for case in &golden.cases()[1..] {
        let number = |field| case.get(field).parse::<u32>().expect("a number");
        let (mut money, price) = (number("money"), number("price"));
        let mut actions = case.get("actions").chars();
        for (at, (given, ends)) in case.all("round").zip(case.all("ends")).enumerate() {
            let mut packs = [Card::PACK; PACKS];
            let given = cards(given);
            packs.as_flattened_mut()[..given.len()].copy_from_slice(&given);
            money -= price;
            let mut round = Round::with(Deck::of(packs), price);
            let outcome = loop {
                match round.turn() {
                    Turn::Player => match actions.next() {
                        Some('d') if money >= round.bet => {
                            money -= round.bet;
                            round.double();
                        }
                        Some('s') | None => round.is_dealers = true,
                        Some(_) => round.draw(),
                    },
                    Turn::Dealer => round.draw(),
                    Turn::Over(outcome) => break outcome,
                }
            };
            money += round.pays(outcome);
            let ours = format!("{} {} {money}", round.player.len(), round.dealer.len());
            assert_eq!(ours, ends, "{}, round {at}, {outcome:?}", case.name());
        }
        assert_eq!(u8::from(money < price).to_string(), case.get("over"), "{}", case.name());
    }
}
