// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

use crate::game::Difficulty;

pub struct Words {
    pub play: &'static str,
    pub how: &'static str,
    pub score: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub best: &'static str,
    pub not_saved: &'static str,
    pub settings: &'static str,
    pub change: &'static str,
    pub difficulty: &'static str,
    easy: &'static str,
    normal: &'static str,
    hard: &'static str,
    insane: &'static str,
    pub sound: &'static str,
    pub vibration: &'static str,
    pub light: &'static str,
}

impl Words {
    pub const fn name(&self, difficulty: Difficulty) -> &'static str {
        match difficulty {
            Difficulty::Easy => self.easy,
            Difficulty::Normal => self.normal,
            Difficulty::Hard => self.hard,
            Difficulty::Insane => self.insane,
        }
    }
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        play: "Play",
        how: "Take the crosses, not the squares",
        score: "Points",
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        best: "Best",
        not_saved: "Not saved",
        settings: "Settings",
        change: "Change",
        difficulty: "Level",
        easy: "Easy",
        normal: "Normal",
        hard: "Hard",
        insane: "Insane",
        sound: "Sound",
        vibration: "Vibration",
        light: "Light",
    },
    portuguese: Words {
        play: "Jogar",
        how: "Pegue as cruzes, não os quadrados",
        score: "Pontos",
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        best: "Recorde",
        not_saved: "Não salvo",
        settings: "Ajustes",
        change: "Mudar",
        difficulty: "Nível",
        easy: "Fácil",
        normal: "Normal",
        hard: "Difícil",
        insane: "Insano",
        sound: "Som",
        vibration: "Vibração",
        light: "Luz",
    },
};
