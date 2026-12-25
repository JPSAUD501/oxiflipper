// SPDX-License-Identifier: GPL-3.0-only

//! The money and the cards on the table, from the bet to what the hand pays.

use oxiflipper_cards::{Card, Deck};
use oxiflipper_kit::Random;

use crate::pays::{Game, Hand};

pub const CARDS: usize = 5;
/// Everyone begins with this much.
pub const FIRST: u32 = 1000;
/// The smallest bet, and how much more the next one is.
pub const BET: u32 = 10;

#[derive(Clone, Debug)]
pub struct Play {
    /// Without the bet, once there are cards for it.
    pub money: u32,
    /// The most that there was in this game.
    pub most: u32,
    pub bet: u32,
    pub stage: Stage,
}

#[derive(Clone, Debug)]
pub enum Stage {
    /// No cards yet.
    Bet,
    Hold {
        hand: [Card; CARDS],
        held: [bool; CARDS],
        selected: usize,
        deck: Deck,
    },
    /// The hand is paid already.
    Paid {
        hand: [Card; CARDS],
        held: [bool; CARDS],
        is: Hand,
    },
}

/// Two hands are 10 cards, so there always is one.
fn deal(deck: &mut Deck) -> Card {
    deck.deal().unwrap_or(Card::PACK[0])
}

impl Play {
    pub const NEW: Self = Self { money: FIRST, most: FIRST, bet: BET, stage: Stage::Bet };

    /// The hand of a file, with the other cards shuffled again: nobody saw them. There is none when a card is there
    /// twice.
    pub fn put_back(&mut self, hand: [Card; CARDS], held: [bool; CARDS], random: &mut Random) -> bool {
        let mut deck = Deck::new(random);
        let are_there = hand.iter().all(|card| deck.take(*card));
        if are_there {
            self.stage = Stage::Hold { hand, held, selected: 0, deck };
        }
        are_there
    }

    /// Ten more or less. At its ends the bet goes round between the smallest one and all the money, but not by itself
    /// while the key stays down.
    pub fn change_bet(&mut self, is_more: bool, is_held: bool) {
        let (least, most) = (BET.min(self.money), self.money);
        self.bet = match is_more {
            true if self.bet < most => (self.bet + BET).min(most),
            false if self.bet >= least + BET => self.bet - BET,
            _ if is_held => self.bet,
            true => least,
            false => most,
        };
    }

    pub fn deal(&mut self, random: &mut Random) {
        let mut deck = Deck::new(random);
        let hand = [(); CARDS].map(|()| deal(&mut deck));
        self.money -= self.bet.min(self.money);
        self.stage = Stage::Hold { hand, held: [false; CARDS], selected: 0, deck };
    }

    /// Other cards for those that are not held, and the money for what that is.
    pub fn draw(&mut self, game: Game) {
        let Stage::Hold { hand, held, deck, .. } = &mut self.stage else { return };
        for (card, _) in hand.iter_mut().zip(*held).filter(|(_, is_held)| !is_held) {
            *card = deal(deck);
        }
        let is = game.read(hand);
        self.stage = Stage::Paid { hand: *hand, held: *held, is };
        self.money = self.money.saturating_add(self.bet.saturating_mul(game.pays(is)));
        self.most = self.most.max(self.money);
    }

    /// The same bet again, as far as the money goes. Says whether there is any.
    pub fn next(&mut self) -> bool {
        self.stage = Stage::Bet;
        self.bet = self.bet.min(self.money);
        self.money > 0
    }

    pub fn is_over(&self) -> bool {
        self.money == 0 && !matches!(self.stage, Stage::Hold { .. })
    }
}
