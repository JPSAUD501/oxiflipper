// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

/// Around a game: its pause, its end, and what it keeps.
pub struct Game {
    pub paused: &'static str,
    pub over: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub best: &'static str,
    pub not_saved: &'static str,
}

pub const GAME: Both<Game> = Both {
    english: Game {
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        best: "Best",
        not_saved: "Not saved",
    },
    portuguese: Game {
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        best: "Recorde",
        not_saved: "Não salvo",
    },
};
