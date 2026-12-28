// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub paused: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub next: &'static str,
    pub lines: &'static str,
    pub best: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        paused: "Paused",
        go_on: "Go on",
        new_game: "New game",
        next: "Next",
        lines: "Lines",
        best: "Best",
    },
    portuguese: Words {
        paused: "Em pausa",
        go_on: "Continuar",
        new_game: "Novo jogo",
        next: "Próxima",
        lines: "Linhas",
        best: "Recorde",
    },
};
