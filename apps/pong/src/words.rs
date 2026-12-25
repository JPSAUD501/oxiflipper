// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub play: &'static str,
    pub paused: &'static str,
    pub won: &'static str,
    pub lost: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    /// The points that end a game.
    pub ends_at: &'static str,
    pub never: &'static str,
    pub change: &'static str,
    pub you: &'static str,
    pub not_saved: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        play: "Play",
        paused: "Paused",
        won: "You won",
        lost: "You lost",
        go_on: "Go on",
        new_game: "New game",
        ends_at: "Ends at",
        never: "Never",
        change: "Change",
        you: "You",
        not_saved: "Not saved",
    },
    portuguese: Words {
        play: "Jogar",
        paused: "Em pausa",
        won: "Você venceu",
        lost: "Você perdeu",
        go_on: "Continuar",
        new_game: "Novo jogo",
        ends_at: "Acaba em",
        never: "Nunca",
        change: "Mudar",
        you: "Você",
        not_saved: "Não salvo",
    },
};
