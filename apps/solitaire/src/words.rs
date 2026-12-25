// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub paused: &'static str,
    pub solved: &'static str,
    pub best_time: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub time: &'static str,
    pub best: &'static str,
    pub home: &'static str,
    pub not_saved: &'static str,
    /// What a held OK does once every card can be seen.
    pub finish: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Solitaire",
        paused: "Paused",
        solved: "Solved!",
        best_time: "Best time!",
        go_on: "Go on",
        new_game: "New game",
        time: "Time",
        best: "Best",
        home: "Home",
        not_saved: "Not saved",
        finish: "Hold OK to finish",
    },
    portuguese: Words {
        title: "Paciência",
        paused: "Em pausa",
        solved: "Resolvido!",
        best_time: "Melhor tempo!",
        go_on: "Continuar",
        new_game: "Novo jogo",
        time: "Tempo",
        best: "Recorde",
        home: "Na base",
        not_saved: "Não salvo",
        finish: "Segure OK para terminar",
    },
};
