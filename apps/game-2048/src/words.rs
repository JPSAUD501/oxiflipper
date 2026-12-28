// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub score: &'static str,
    pub moves: &'static str,
    /// The most points of any game.
    pub best: &'static str,
    pub paused: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        score: "Score",
        moves: "Moves",
        best: "Best",
        paused: "Paused",
        go_on: "Go on",
        new_game: "New game",
    },
    portuguese: Words {
        score: "Pontos",
        moves: "Jogadas",
        best: "Recorde",
        paused: "Em pausa",
        go_on: "Continuar",
        new_game: "Novo jogo",
    },
};
