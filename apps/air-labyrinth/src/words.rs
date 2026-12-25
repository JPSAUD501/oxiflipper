// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub play: &'static str,
    pub how: &'static str,
    /// The same, for who has the module.
    pub how_tilt: &'static str,
    pub maze: &'static str,
    pub other_maze: &'static str,
    pub paused: &'static str,
    pub out: &'static str,
    pub go_on: &'static str,
    pub again: &'static str,
    pub next: &'static str,
    pub time: &'static str,
    pub bumps: &'static str,
    pub not_saved: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        play: "Play",
        how: "Roll the ball out with the arrows",
        how_tilt: "Tilt the Flipper to roll the ball out",
        maze: "Maze",
        other_maze: "Other",
        paused: "Paused",
        out: "You are out",
        go_on: "Go on",
        again: "Start again",
        next: "Next maze",
        time: "Time",
        bumps: "Bumps",
        not_saved: "Not saved",
    },
    portuguese: Words {
        play: "Jogar",
        how: "Leve a bola para fora com as setas",
        how_tilt: "Incline o Flipper para tirar a bola",
        maze: "Labirinto",
        other_maze: "Outro",
        paused: "Em pausa",
        out: "Você saiu",
        go_on: "Continuar",
        again: "Recomeçar",
        next: "Próximo",
        time: "Tempo",
        bumps: "Batidas",
        not_saved: "Não salvo",
    },
};
