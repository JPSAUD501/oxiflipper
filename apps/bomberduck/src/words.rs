// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub paused: &'static str,
    pub died: &'static str,
    pub passed: &'static str,
    pub won: &'static str,
    pub go_on: &'static str,
    pub try_again: &'static str,
    pub next_level: &'static str,
    pub new_game: &'static str,
    pub level: &'static str,
    pub furthest: &'static str,
    pub how_to_play: &'static str,
    pub rules: &'static str,
    pub not_saved: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        paused: "Paused",
        died: "You died",
        passed: "Level passed",
        won: "You win!",
        go_on: "Go on",
        try_again: "Try again",
        next_level: "Next level",
        new_game: "New game",
        level: "Level",
        furthest: "Furthest",
        how_to_play: "How to play",
        rules: "The way out is under one of the boxes. Blow them up until you find the flag, and walk to it.\n\nThe arrows \
                move the duck. OK leaves a bomb, and there can be two of them. A bomb reaches one step to each side. \
                Nothing breaks a dark wall.\n\nKeep away from your bombs and from the cats. When two cats meet, one is \
                left: it goes through boxes, and takes more than one bomb.",
        not_saved: "Not saved",
    },
    portuguese: Words {
        paused: "Em pausa",
        died: "Você morreu",
        passed: "Fase completa",
        won: "Você venceu!",
        go_on: "Continuar",
        try_again: "Repetir",
        next_level: "Avançar",
        new_game: "Novo jogo",
        level: "Fase",
        furthest: "Mais longe",
        how_to_play: "Como jogar",
        rules: "A saída está embaixo de uma das caixas. Exploda até achar a bandeira e ande até ela.\n\nAs setas movem o \
                pato. OK deixa uma bomba, e pode haver duas. Ela alcança um passo para cada lado. Nada quebra uma \
                parede escura.\n\nFique longe das suas bombas e dos gatos. Quando dois gatos se encontram, sobra um: \
                ele atravessa caixas e aguenta mais de uma bomba.",
        not_saved: "Não salvo",
    },
};
