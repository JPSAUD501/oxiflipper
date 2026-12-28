// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    /// What to do, on the picture that waits for it.
    pub hint: &'static str,
    pub paused: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub distance: &'static str,
    pub meters: &'static str,
    pub coins: &'static str,
    pub best: &'static str,
    pub all_coins: &'static str,
    pub clear: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        hint: "Hold OK to fly",
        paused: "Paused",
        go_on: "Go on",
        new_game: "New game",
        distance: "Flew",
        meters: "Meters",
        coins: "Coins",
        best: "Best",
        all_coins: "In all",
        clear: "Clear all",
    },
    portuguese: Words {
        hint: "Segure OK para voar",
        paused: "Em pausa",
        go_on: "Continuar",
        new_game: "Novo jogo",
        distance: "Voou",
        meters: "Metros",
        coins: "Moedas",
        best: "Melhor",
        all_coins: "Ao todo",
        clear: "Zerar tudo",
    },
};
