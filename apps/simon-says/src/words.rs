// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub play: &'static str,
    pub how: &'static str,
    /// Simon plays.
    pub listen: &'static str,
    /// The person plays.
    pub your_turn: &'static str,
    pub right: &'static str,
    pub wrong: &'static str,
    pub round: &'static str,
    /// No mistake is forgiven any more.
    pub last_try: &'static str,
    pub paused: &'static str,
    /// The person got through every round that there is.
    pub all: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    /// The rounds that the person got through.
    pub rounds: &'static str,
    pub best: &'static str,
    /// Up, down, left and right.
    pub ways: [&'static str; 4],
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        play: "Play",
        how: "Listen to Simon, then play it again with the arrows",
        listen: "Listen",
        your_turn: "Your turn",
        right: "Right!",
        wrong: "Wrong",
        round: "Round",
        last_try: "Last try",
        paused: "Paused",
        all: "All rounds done!",
        go_on: "Go on",
        new_game: "New game",
        rounds: "Rounds",
        best: "Best",
        ways: ["up", "down", "left", "right"],
    },
    portuguese: Words {
        play: "Jogar",
        how: "Escute o Simon e repita com as setas",
        listen: "Escute",
        your_turn: "Sua vez",
        right: "Isso!",
        wrong: "Errou",
        round: "Rodada",
        last_try: "Última vez",
        paused: "Em pausa",
        all: "Todas as rodadas!",
        go_on: "Continuar",
        new_game: "Novo jogo",
        rounds: "Rodadas",
        best: "Recorde",
        ways: ["cima", "baixo", "esquerda", "direita"],
    },
};
