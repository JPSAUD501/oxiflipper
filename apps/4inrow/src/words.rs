// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::{Both, Language};

use crate::game::{End, Player};

pub struct Words {
    pub turn: &'static str,
    pub wins: &'static str,
    pub full: &'static str,
    pub x_won: &'static str,
    pub o_won: &'static str,
    pub draw: &'static str,
    pub paused: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub board: &'static str,
    pub player_x: &'static str,
    pub player_o: &'static str,
    pub clear: &'static str,
    pub not_saved: &'static str,
    pub why: &'static str,
    pub lose_it: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        turn: "Turn",
        wins: "Wins",
        full: "Column full",
        x_won: "X wins",
        o_won: "O wins",
        draw: "Draw",
        paused: "Paused",
        go_on: "Go on",
        new_game: "New game",
        board: "See the board",
        player_x: "Player X",
        player_o: "Player O",
        clear: "Score to 0",
        not_saved: "Not saved",
        why: "Why?",
        lose_it: "Lose this game?",
    },
    portuguese: Words {
        turn: "Vez",
        wins: "Vitórias",
        full: "Coluna cheia",
        x_won: "X venceu",
        o_won: "O venceu",
        draw: "Empate",
        paused: "Em pausa",
        go_on: "Continuar",
        new_game: "Novo jogo",
        board: "Ver tabuleiro",
        player_x: "Jogador X",
        player_o: "Jogador O",
        clear: "Zerar placar",
        not_saved: "Não salvo",
        why: "Por quê?",
        lose_it: "Perder este jogo?",
    },
};

impl Words {
    pub const fn end(&self, end: End) -> &'static str {
        match end {
            End::Won(Player::X) => self.x_won,
            End::Won(Player::O) => self.o_won,
            End::Draw => self.draw,
        }
    }
}

/// What a new game takes away.
pub fn pieces(count: usize, language: Language) -> Line {
    match (language, count) {
        (Language::English, 1) => Line::from_format(format_args!("1 piece")),
        (Language::English, _) => Line::from_format(format_args!("{count} pieces")),
        (Language::Portuguese, 1) => Line::from_format(format_args!("1 peça")),
        (Language::Portuguese, _) => Line::from_format(format_args!("{count} peças")),
    }
}
