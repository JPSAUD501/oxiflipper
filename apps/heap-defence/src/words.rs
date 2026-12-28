// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub how: &'static str,
    pub play: &'static str,
    pub paused: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub rows: &'static str,
    pub best: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        how: "Push boxes to fill rows. Up breaks one",
        play: "Play",
        paused: "Paused",
        go_on: "Go on",
        new_game: "New game",
        rows: "Rows",
        best: "Best",
    },
    portuguese: Words {
        how: "Encha linhas com as caixas. Cima quebra uma",
        play: "Jogar",
        paused: "Em pausa",
        go_on: "Continuar",
        new_game: "Novo jogo",
        rows: "Linhas",
        best: "Recorde",
    },
};
