// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub name: &'static str,
    pub x_plays: &'static str,
    pub o_plays: &'static str,
    pub x_won: &'static str,
    pub o_won: &'static str,
    pub drawn: &'static str,
    pub take: &'static str,
    /// Another round, with the same score.
    pub again: &'static str,
    pub paused: &'static str,
    pub go_on: &'static str,
    /// From zero.
    pub new_game: &'static str,
    pub not_saved: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        name: "Tic Tac Toe",
        x_plays: "X plays",
        o_plays: "O plays",
        x_won: "X won",
        o_won: "O won",
        drawn: "A draw",
        take: "Place",
        again: "Again",
        paused: "Paused",
        go_on: "Go on",
        new_game: "New game",
        not_saved: "Not saved",
    },
    portuguese: Words {
        name: "Jogo da velha",
        x_plays: "Vez do X",
        o_plays: "Vez do O",
        x_won: "X venceu",
        o_won: "O venceu",
        drawn: "Deu velha",
        take: "Jogar",
        again: "De novo",
        paused: "Em pausa",
        go_on: "Continuar",
        new_game: "Novo jogo",
        not_saved: "Não salvo",
    },
};
