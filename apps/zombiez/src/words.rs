// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub how: &'static str,
    pub play: &'static str,
    /// Over "OK", in the place of the shots.
    pub hold: &'static str,
    pub hold_ok: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub zombies: &'static str,
    pub best: &'static str,
    pub not_saved: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        how: "Arrows aim and OK shoots. Out of shots? Hold OK",
        play: "Play",
        hold: "Hold",
        hold_ok: "Hold OK",
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        zombies: "Zombies",
        best: "Best",
        not_saved: "Not saved",
    },
    portuguese: Words {
        how: "Setas miram e OK atira. Sem tiros? Segure OK",
        play: "Jogar",
        hold: "Segure",
        hold_ok: "Segure OK",
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        zombies: "Zumbis",
        best: "Recorde",
        not_saved: "Não salvo",
    },
};
