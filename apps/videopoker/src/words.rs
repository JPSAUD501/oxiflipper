// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::Both;

use crate::pays::{Fours, Game, Hand};

pub struct Words {
    pub title: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub play: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub game: &'static str,
    pub pays: &'static str,
    pub open: &'static str,
    pub money: &'static str,
    /// The most that there was in this game.
    pub most: &'static str,
    pub best: &'static str,
    pub not_saved: &'static str,

    pub bet: &'static str,
    pub deal: &'static str,
    pub all_in: &'static str,
    pub hold: &'static str,
    pub draw: &'static str,
    pub next: &'static str,

    royal_flush: &'static str,
    straight_flush: &'static str,
    four: &'static str,
    /// Shorter, as on the machines, because the price goes beside it.
    in_table: [&'static str; 3],
    /// Of aces, from 2 to 4, and from 5.
    fours: [&'static str; 3],
    /// The first two with a small card beside them.
    fours_with: [&'static str; 2],
    full_house: &'static str,
    flush: &'static str,
    straight: &'static str,
    three: &'static str,
    two_pair: &'static str,
    pair: &'static str,
    jacks: &'static str,
    tens: &'static str,
    nothing: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Video Poker",
        paused: "Paused",
        over: "Out of money",
        play: "Play",
        go_on: "Go on",
        new_game: "New game",
        game: "Game",
        pays: "What it pays",
        open: "Open",
        money: "Money",
        most: "You had",
        best: "Best",
        not_saved: "Not saved",
        bet: "Bet",
        deal: "OK: deal",
        all_in: "Up: all in",
        hold: "OK: hold",
        draw: "Down: draw",
        next: "OK: next",
        royal_flush: "Royal flush",
        straight_flush: "Straight flush",
        four: "Four of a kind",
        in_table: ["Str. flush", "4 of a kind", "3 of a kind"],
        fours: ["Four aces", "Four 2 to 4", "Four 5 to K"],
        fours_with: ["Aces with 2-4", "2-4 with A-4"],
        full_house: "Full house",
        flush: "Flush",
        straight: "Straight",
        three: "Three of a kind",
        two_pair: "Two pair",
        pair: "Pair",
        jacks: "Pair, J to A",
        tens: "Pair, 10 to A",
        nothing: "Nothing",
    },
    portuguese: Words {
        title: "Video Poker",
        paused: "Em pausa",
        over: "Sem saldo",
        play: "Jogar",
        go_on: "Continuar",
        new_game: "Novo jogo",
        game: "Jogo",
        pays: "Quanto paga",
        open: "Abrir",
        money: "Saldo",
        most: "Chegou a",
        best: "Recorde",
        not_saved: "Não salvo",
        bet: "Aposta",
        deal: "OK: cartas",
        all_in: "Cima: tudo",
        hold: "OK: manter",
        draw: "Baixo: trocar",
        next: "OK: próxima",
        royal_flush: "Royal flush",
        straight_flush: "Straight flush",
        four: "Quadra",
        in_table: ["Str. flush", "Quadra", "Trinca"],
        fours: ["Quatro ases", "Quatro 2 a 4", "Quatro 5 a K"],
        fours_with: ["Ases com 2-4", "2-4 com A-4"],
        full_house: "Full house",
        flush: "Flush",
        straight: "Sequência",
        three: "Trinca",
        two_pair: "Dois pares",
        pair: "Par",
        jacks: "Par de J a A",
        tens: "Par de 10 a A",
        nothing: "Nada",
    },
};

impl Words {
    /// What the hand on the table is.
    pub const fn hand(&self, hand: Hand) -> &'static str {
        match hand {
            Hand::RoyalFlush => self.royal_flush,
            Hand::StraightFlush => self.straight_flush,
            Hand::Four { .. } => self.four,
            Hand::FullHouse => self.full_house,
            Hand::Flush => self.flush,
            Hand::Straight => self.straight,
            Hand::ThreeOfAKind => self.three,
            Hand::TwoPair => self.two_pair,
            Hand::Pair => self.pair,
            Hand::Nothing => self.nothing,
        }
    }

    /// The same in the table of this game, which says what it takes.
    pub fn line(&self, game: Game, hand: Hand) -> &'static str {
        match hand {
            Hand::Four { of, has_kicker } if game.tells_fours_apart() => match (of, has_kicker) {
                (Fours::Aces, true) => self.fours_with[0],
                (Fours::Low, true) => self.fours_with[1],
                (Fours::Aces, false) => self.fours[0],
                (Fours::Low, false) => self.fours[1],
                (Fours::Rest, _) => self.fours[2],
            },
            Hand::StraightFlush => self.in_table[0],
            Hand::Four { .. } => self.in_table[1],
            Hand::ThreeOfAKind => self.in_table[2],
            Hand::Pair if game == Game::TensOrBetter => self.tens,
            Hand::Pair => self.jacks,
            _ => self.hand(hand),
        }
    }
}

/// All of it up to six digits, because a bet is a part of it, and then "$12M".
pub fn dollars(amount: u32) -> Line {
    match amount {
        0..1_000_000 => Line::from_format(format_args!("${amount}")),
        1_000_000..1_000_000_000 => Line::from_format(format_args!("${}M", amount / 1_000_000)),
        _ => Line::from_format(format_args!("${}B", amount / 1_000_000_000)),
    }
}
