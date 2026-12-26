// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub name: &'static str,
    pub paused: &'static str,
    pub go_on: &'static str,
    /// With other cells.
    pub start_over: &'static str,
    pub speed: &'static str,
    pub slow: &'static str,
    pub normal: &'static str,
    pub fast: &'static str,
    /// When new cells come.
    pub seed: &'static str,
    pub at_rest: &'static str,
    pub always: &'static str,
    pub change: &'static str,
    /// How many generations there were.
    pub age: &'static str,
    /// How many cells live.
    pub alive: &'static str,
    pub not_saved: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        name: "Game of Life",
        paused: "Paused",
        go_on: "Go on",
        start_over: "Start over",
        speed: "Speed",
        slow: "Slow",
        normal: "Normal",
        fast: "Fast",
        seed: "New cells",
        at_rest: "At rest",
        always: "Always",
        change: "Change",
        age: "Age",
        alive: "Alive",
        not_saved: "Not saved",
    },
    portuguese: Words {
        name: "Jogo da vida",
        paused: "Em pausa",
        go_on: "Continuar",
        start_over: "Recomeçar",
        speed: "Ritmo",
        slow: "Lento",
        normal: "Normal",
        fast: "Rápido",
        seed: "Células novas",
        at_rest: "Ao parar",
        always: "Sempre",
        change: "Mudar",
        age: "Idade",
        alive: "Vivas",
        not_saved: "Não salvo",
    },
};
