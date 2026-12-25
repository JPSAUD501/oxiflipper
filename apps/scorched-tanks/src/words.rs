// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub players: [&'static str; 2],
    pub wins: [&'static str; 2],
    pub angle: &'static str,
    pub power: &'static str,
    pub wind: &'static str,
    pub no_wind: &'static str,
    pub paused: &'static str,
    pub go_on: &'static str,
    pub next_round: &'static str,
    pub new_match: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        players: ["Player 1", "Player 2"],
        wins: ["Player 1 wins", "Player 2 wins"],
        angle: "Angle",
        power: "Power",
        wind: "Wind",
        no_wind: "No wind",
        paused: "Paused",
        go_on: "Go on",
        next_round: "Next round",
        new_match: "New match",
    },
    portuguese: Words {
        players: ["Jogador 1", "Jogador 2"],
        wins: ["Vitória do 1", "Vitória do 2"],
        angle: "Ângulo",
        power: "Força",
        wind: "Vento",
        no_wind: "Sem vento",
        paused: "Em pausa",
        go_on: "Continuar",
        next_round: "Revanche",
        new_match: "Novo duelo",
    },
};
