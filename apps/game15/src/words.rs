// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::{Both, Language};

use crate::game::Game;

pub struct Words {
    pub title: &'static str,
    pub moves: &'static str,
    pub time: &'static str,
    pub best: &'static str,
    pub paused: &'static str,
    pub solved: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub not_saved: &'static str,
    pub why: &'static str,
    pub leave: &'static str,
    pub lose_it: &'static str,
    pub damaged: &'static str,
    pub damaged_body: &'static str,
    pub play: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Game 15",
        moves: "Moves",
        time: "Time",
        best: "Best",
        paused: "Paused",
        solved: "Solved!",
        new_best: "New best!",
        go_on: "Go on",
        new_game: "New game",
        not_saved: "Not saved",
        why: "Why?",
        leave: "Leave",
        lose_it: "Lose this game?",
        damaged: "The last game is damaged",
        damaged_body: "A new one is ready",
        play: "Play",
    },
    portuguese: Words {
        title: "Jogo 15",
        moves: "Jogadas",
        time: "Tempo",
        best: "Recorde",
        paused: "Em pausa",
        solved: "Resolvido!",
        new_best: "Novo recorde!",
        go_on: "Continuar",
        new_game: "Novo jogo",
        not_saved: "Não salvo",
        why: "Por quê?",
        leave: "Sair",
        lose_it: "Perder este jogo?",
        damaged: "O último jogo está danificado",
        damaged_body: "Há um novo pronto",
        play: "Jogar",
    },
};

pub fn count(moves: u16) -> Line {
    Line::from_format(format_args!("{moves}"))
}

/// The fewest moves so far.
pub fn best(moves: Option<u16>) -> Line {
    moves.map_or(Line::from_format(format_args!("−")), count)
}

pub fn clock(seconds: u32) -> Line {
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => Line::from_format(format_args!("{minutes}:{rest:02}")),
        1..100 => Line::from_format(format_args!("{hours}:{minutes:02}:{rest:02}")),
        _ => Line::from_format(format_args!("{hours} h")),
    }
}

/// What a new game takes away.
pub fn so_far(game: &Game, language: Language) -> Line {
    let (moves, time) = (game.moves, clock(game.seconds()));
    let word = match (language, moves) {
        (Language::English, 1) => "move",
        (Language::English, _) => "moves",
        (Language::Portuguese, 1) => "jogada",
        (Language::Portuguese, _) => "jogadas",
    };
    Line::from_format(format_args!("{moves} {word}, {}", time.as_str()))
}
