// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub how: &'static str,
    pub play: &'static str,
    /// Over "OK", in the place of the shots.
    pub hold: &'static str,
    pub hold_ok: &'static str,
    pub paused: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub zombies: &'static str,
    pub best: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        how: "Arrows aim and OK shoots. Out of shots? Hold OK",
        play: "Play",
        hold: "Hold",
        hold_ok: "Hold OK",
        paused: "Paused",
        go_on: "Go on",
        new_game: "New game",
        zombies: "Zombies",
        best: "Best",
    },
    portuguese: Words {
        how: "Setas miram e OK atira. Sem tiros? Segure OK",
        play: "Jogar",
        hold: "Segure",
        hold_ok: "Segure OK",
        paused: "Em pausa",
        go_on: "Continuar",
        new_game: "Novo jogo",
        zombies: "Zumbis",
        best: "Recorde",
    },
};
