// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    /// What to do, on the picture that waits for it.
    pub hint: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub distance: &'static str,
    pub coins: &'static str,
    pub best: &'static str,
    pub all_coins: &'static str,
    pub not_saved: &'static str,
    pub clear: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        hint: "Hold OK to fly",
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        distance: "Flew",
        coins: "Coins",
        best: "Best",
        all_coins: "In all",
        not_saved: "Not saved",
        clear: "Clear all",
    },
    portuguese: Words {
        hint: "Segure OK para voar",
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        distance: "Voou",
        coins: "Moedas",
        best: "Recorde",
        all_coins: "Ao todo",
        not_saved: "Não salvo",
        clear: "Zerar tudo",
    },
};
