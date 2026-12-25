// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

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
    /// What OK does.
    pub place: &'static str,
    pub swap: &'static str,
    pub end: &'static str,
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
        rules: "Make the root under the tree as large as you can.\n\nThe arrows move the new piece. It fits where one of \
                its ends meets an end of the root, or where they cross without a shared end. Then OK plants it.\n\n\
                Where it does not fit, OK swaps it for another one. The number at the top left says how many swaps \
                there are. When they are gone, the game is over.\n\nThe small rings are water. Grow over them for 100 \
                points and one more swap.",
        not_saved: "Not saved",
        place: "Plant",
        swap: "Swap",
        end: "End",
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
        rules: "Faça a raiz embaixo da árvore crescer o máximo que der.\n\nAs setas movem a peça nova. Ela encaixa \
                onde uma ponta dela encontra uma ponta da raiz, ou onde as duas se cruzam sem pontas em comum. Aí OK \
                planta.\n\nOnde ela não encaixa, OK troca por outra. O número no alto à esquerda diz quantas trocas \
                restam. Quando acabam, o jogo termina.\n\nOs anéis pequenos são água. Cresça por cima deles para \
                ganhar 100 pontos e mais uma troca.",
        not_saved: "Não salvo",
        place: "Plantar",
        swap: "Trocar",
        end: "Encerrar",
    },
};
