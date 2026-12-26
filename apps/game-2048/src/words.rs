// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub score: &'static str,
    pub moves: &'static str,
    /// The most points of any game.
    pub best: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub not_saved: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        score: "Score",
        moves: "Moves",
        best: "Best",
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        not_saved: "Not saved",
    },
    portuguese: Words {
        score: "Pontos",
        moves: "Jogadas",
        best: "Recorde",
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        not_saved: "Não salvo",
    },
};
