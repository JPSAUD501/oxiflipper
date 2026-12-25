// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::Both;

use crate::{Notice, round::Outcome};

pub struct Words {
    pub title: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub play: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub settings: &'static str,
    pub open: &'static str,
    pub money: &'static str,
    pub best: &'static str,
    pub not_saved: &'static str,

    pub starts_with: &'static str,
    pub price: &'static str,
    pub card: &'static str,
    pub notice: &'static str,
    /// Of a bet: there would be no other round in the game that is paused.
    pub too_much: &'static str,
    /// A message that goes away when the person says so.
    pub until_ok: &'static str,

    pub dealer: &'static str,
    pub you: &'static str,
    pub hit: &'static str,
    pub stay: &'static str,
    pub double: &'static str,
    pub bet: &'static str,

    new_round: &'static str,
    dealers_turn: &'static str,
    won: &'static str,
    lost: &'static str,
    busted: &'static str,
    drawn: &'static str,
    /// Between a number and its part, as the language has it.
    pub point: char,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Blackjack",
        paused: "Paused",
        over: "Game over",
        play: "Play",
        go_on: "Go on",
        new_game: "New game",
        settings: "Settings",
        open: "Open",
        money: "Money",
        best: "Best",
        not_saved: "Not saved",
        starts_with: "Start with",
        price: "Bet",
        card: "Card takes",
        notice: "Message",
        too_much: "More than you have",
        until_ok: "Until OK",
        dealer: "Dealer",
        you: "You",
        hit: "Hit",
        stay: "Stay",
        double: "Double",
        bet: "Bet",
        new_round: "New round",
        dealers_turn: "Dealer's turn",
        won: "You win",
        lost: "You lose",
        busted: "Over 21",
        drawn: "Draw",
        point: '.',
    },
    portuguese: Words {
        title: "Blackjack",
        paused: "Em pausa",
        over: "Fim de jogo",
        play: "Jogar",
        go_on: "Continuar",
        new_game: "Novo jogo",
        settings: "Ajustes",
        open: "Abrir",
        money: "Saldo",
        best: "Recorde",
        not_saved: "Não salvo",
        starts_with: "Começa com",
        price: "Aposta",
        card: "Carta leva",
        notice: "Aviso",
        too_much: "Mais que o saldo",
        until_ok: "Até o OK",
        dealer: "Banca",
        you: "Você",
        hit: "Pedir",
        stay: "Parar",
        double: "Dobrar",
        bet: "Aposta",
        new_round: "Nova rodada",
        dealers_turn: "Vez da banca",
        won: "Você ganhou",
        lost: "Você perdeu",
        busted: "Passou de 21",
        drawn: "Empate",
        point: ',',
    },
};

impl Words {
    pub(crate) const fn says(&self, notice: Notice) -> &'static str {
        match notice {
            Notice::NewRound => self.new_round,
            Notice::DealersTurn => self.dealers_turn,
            Notice::Outcome(Outcome::Won) => self.won,
            Notice::Outcome(Outcome::Lost) => self.lost,
            Notice::Outcome(Outcome::Busted) => self.busted,
            Notice::Outcome(Outcome::Drawn) => self.drawn,
        }
    }
}

/// Short enough for a corner of the table: "$190", "$12K".
pub fn dollars(amount: u32) -> Line {
    match amount {
        0..10_000 => Line::from_format(format_args!("${amount}")),
        10_000..1_000_000 => Line::from_format(format_args!("${}K", amount / 1000)),
        1_000_000..1_000_000_000 => Line::from_format(format_args!("${}M", amount / 1_000_000)),
        _ => Line::from_format(format_args!("${}B", amount / 1_000_000_000)),
    }
}

/// "0.8 s"
pub fn seconds(time: u32, words: &Words) -> Line {
    Line::from_format(format_args!("{}{}{} s", time / 1000, words.point, time / 100 % 10))
}
