// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub how: &'static str,
    pub play: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub rows: &'static str,
    pub best: &'static str,
    pub not_saved: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        how: "Push boxes to fill rows. Up breaks one",
        play: "Play",
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        rows: "Rows",
        best: "Best",
        not_saved: "Not saved",
    },
    portuguese: Words {
        how: "Encha linhas com as caixas. Cima quebra uma",
        play: "Jogar",
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        rows: "Linhas",
        best: "Recorde",
        not_saved: "Não salvo",
    },
};
