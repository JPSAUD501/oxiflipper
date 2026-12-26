// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

use crate::game::Kind;

pub struct Words {
    pub paused: &'static str,
    pub over: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub score: &'static str,
    pub best: &'static str,
    pub how_to_play: &'static str,
    pub rules: &'static str,
    pub not_saved: &'static str,
    shield: &'static str,
    ship: &'static str,
    burst: &'static str,
    bomb: &'static str,
    drone: &'static str,
}

impl Words {
    pub const fn gift(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Shield => self.shield,
            Kind::Ship => self.ship,
            Kind::Burst => self.burst,
            Kind::Bomb => self.bomb,
            Kind::Drone => self.drone,
        }
    }
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        score: "Score",
        best: "Best",
        how_to_play: "How to play",
        rules: "Left and Right turn the ship. Up speeds it up, and Down slows it down. OK shoots, again and again while \
                it is held.\n\nLarge rocks break into smaller ones. Each small one that you hit is a point.\n\nFly over what \
                lies in space to use it. Shield: rocks break on you. New ship: one more. Rapid fire: shoot twice as \
                often. Bomb: every rock is gone. Drone: it shoots for you.",
        not_saved: "Not saved",
        shield: "Shield",
        ship: "New ship",
        burst: "Rapid fire",
        bomb: "Bomb",
        drone: "Drone",
    },
    portuguese: Words {
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        score: "Pontos",
        best: "Recorde",
        how_to_play: "Como jogar",
        rules: "Esquerda e Direita giram a nave. Cima acelera e Baixo freia. OK atira, sem parar enquanto você \
                segura.\n\nPedras grandes se partem em menores. Cada pequena que você acerta vale um ponto.\n\nVoe por \
                cima do que está no espaço para usar. Escudo: as pedras se partem em você. Nave extra: mais uma. Tiro \
                rápido: atire duas vezes mais. Bomba: todas as pedras somem. Drone: ele atira por você.",
        not_saved: "Não salvo",
        shield: "Escudo",
        ship: "Nave extra",
        burst: "Tiro rápido",
        bomb: "Bomba",
        drone: "Drone",
    },
};
