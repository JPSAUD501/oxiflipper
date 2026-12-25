// SPDX-License-Identifier: GPL-3.0-only

//! The rules of Momentum's app: six packs that are shuffled for each round, and a dealer who draws until 17.

use oxiflipper_cards::{Card, Deck, Pile, Rank};
use oxiflipper_kit::Random;

/// Nobody draws with 21 or more, and in six packs that takes 21 aces at the most, and one more card.
pub type Hand = Pile<22>;

const PACKS: usize = 6;
pub const MOST: u8 = 21;
/// The dealer draws with less than this.
const DEALER: u8 = 17;

#[derive(Clone)]
pub struct Round {
    deck: Deck<PACKS>,
    /// The first card is face down until the player is done.
    pub dealer: Hand,
    pub player: Hand,
    /// All that the player put in, which is already out of their money.
    pub bet: u32,
    /// The player draws no more.
    pub is_dealers: bool,
}

/// What a game is about.
pub struct Play {
    /// Without what is on the table.
    pub money: u32,
    pub round: Option<Round>,
}

/// Who is next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    Player,
    Dealer,
    Over(Outcome),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Won,
    Lost,
    /// Lost with more than 21, before the dealer did anything.
    Busted,
    Drawn,
}

/// What the cards count. An ace is 11 when that is not too much, and 1 when it is.
pub fn total(cards: &[Card]) -> u8 {
    let least = cards.iter().map(|card| card.rank.number().min(10)).sum();
    let has_ace = cards.iter().any(|card| card.rank == Rank::Ace);
    if has_ace && least + 10 <= MOST { least + 10 } else { least }
}

impl Play {
    /// Whether there is another round for this price. The game is over when there is none.
    pub const fn can_begin(&self, price: u32) -> bool {
        self.money >= price
    }

    pub fn begin(&mut self, price: u32, deck: Deck<PACKS>) {
        self.money -= price.min(self.money);
        self.round = Some(Round::new(price, deck));
    }

    /// Whether the player has as much again as they put in.
    pub fn can_double(&self) -> bool {
        self.round.as_ref().is_some_and(|round| self.money >= round.bet)
    }

    /// Puts as much in again for just one more card.
    pub fn double(&mut self) {
        let Some(round) = &mut self.round else { return };
        self.money -= round.bet.min(self.money);
        round.bet = round.bet.saturating_mul(2);
        round.draw();
        round.is_dealers = true;
    }

    /// The player gets back what this pays.
    pub fn end(&mut self, outcome: Outcome) {
        let bet = self.round.as_ref().map_or(0, |round| round.bet);
        let pays = match outcome {
            Outcome::Won => bet.saturating_mul(2),
            Outcome::Drawn => bet,
            Outcome::Lost | Outcome::Busted => 0,
        };
        self.money = self.money.saturating_add(pays);
    }
}

impl Round {
    fn new(bet: u32, deck: Deck<PACKS>) -> Self {
        let mut round = Self { deck, dealer: Pile::EMPTY, player: Pile::EMPTY, bet, is_dealers: false };
        for _ in 0..2 {
            round.deal(true);
            round.deal(false);
        }
        round
    }

    /// The round of a file, with what is not on the table shuffled again. As six packs are shuffled for each round,
    /// nobody could know what was next. There is none when these cards cannot be on a table.
    pub fn from_table(dealer: Hand, player: Hand, bet: u32, is_dealers: bool, random: &mut Random) -> Option<Self> {
        let mut deck = Deck::new(random);
        let are_there = dealer.iter().chain(player.iter()).all(|card| deck.take(*card));
        let is_dealt = dealer.len() >= 2 && player.len() >= 2;
        (are_there && is_dealt).then_some(Self { deck, dealer, player, bet, is_dealers })
    }

    fn deal(&mut self, is_for_dealer: bool) {
        let hand = if is_for_dealer { &mut self.dealer } else { &mut self.player };
        if let Some(card) = self.deck.deal() {
            hand.push(card);
        }
    }

    pub fn turn(&self) -> Turn {
        let (player, dealer) = (total(&self.player), total(&self.dealer));
        match () {
            () if player > MOST => Turn::Over(Outcome::Busted),
            () if player < MOST && !self.is_dealers => Turn::Player,
            () if dealer < DEALER => Turn::Dealer,
            () if dealer > MOST || dealer < player => Turn::Over(Outcome::Won),
            () if dealer == player => Turn::Over(Outcome::Drawn),
            () => Turn::Over(Outcome::Lost),
        }
    }

    /// One more card for whoever is next.
    pub fn draw(&mut self) {
        match self.turn() {
            Turn::Player => self.deal(false),
            Turn::Dealer => self.deal(true),
            Turn::Over(_) => {}
        }
    }
}

#[cfg(test)]
mod tests;
