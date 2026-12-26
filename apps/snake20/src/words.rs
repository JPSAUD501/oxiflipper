// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub play: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub won: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    /// The snake only stops where it would die.
    pub endless: &'static str,
    pub change: &'static str,
    pub score: &'static str,
    pub best: &'static str,
    /// How much of the way to a snake that fills the field.
    pub done: &'static str,
    pub time: &'static str,
    pub not_saved: &'static str,
    /// Why, when the card has one that was not seen here, and what OK does then.
    pub other_game: &'static str,
    pub replace: &'static str,
    /// Between a whole number and the rest of it.
    pub point: char,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        play: "Play",
        paused: "Paused",
        over: "Game over",
        won: "You won",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        endless: "Endless",
        change: "Change",
        score: "Score",
        best: "Best",
        done: "Done",
        time: "Time",
        not_saved: "Not saved",
        other_game: "Another game",
        replace: "Replace it",
        point: '.',
    },
    portuguese: Words {
        play: "Jogar",
        paused: "Em pausa",
        over: "Fim de jogo",
        won: "Você venceu",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        endless: "Sem fim",
        change: "Mudar",
        score: "Pontos",
        best: "Recorde",
        done: "Feito",
        time: "Tempo",
        not_saved: "Não salvo",
        other_game: "Há outro jogo",
        replace: "Substituir",
        point: ',',
    },
};
