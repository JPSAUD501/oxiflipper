// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub choose: &'static str,
    pub example: &'static str,
    pub help: &'static str,
    pub open: &'static str,
    pub play: &'static str,
    pub read: &'static str,
    /// How to make a level.
    pub all_help: &'static str,
    pub none_yet: &'static str,
    pub empty: &'static str,
    pub empty_body: &'static str,
    /// What OK does, on the picture that waits for it.
    pub starts: &'static str,
    pub goes_on: &'static str,
    pub paused: &'static str,
    pub crashed: &'static str,
    pub complete: &'static str,
    pub go_on: &'static str,
    pub again: &'static str,
    pub other: &'static str,
    pub level: &'static str,
    pub reached: &'static str,
    pub best: &'static str,
    pub tries: &'static str,
    /// Only this many things of the level are there.
    pub cut: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Geometry Flip",
        choose: "Levels",
        example: "Example",
        help: "Make yours",
        open: "Open",
        play: "Play",
        read: "Read",
        all_help: "A level is a text file that ends in .gflvl, in the folder apps_data/geometry_flip of the SD card.\n\n\
            Each line is a thing, its column and its height. A spike on the ground in column 8 is 2,8,0.\n\n\
            1 is a block. 2 is a spike, and 3, 4 and 5 are spikes that point down, left and right.\n\n\
            6 makes a ship of the cube, and 7 a cube of the ship. After 8 the ship falls up, and after 9 down.\n\n\
            A platform of 15 blocks is b,10,0,15, and w is the same as b. What comes after a # is only for who reads it.",
        none_yet: "Copy .gflvl files to apps_data/geometry_flip on the SD card",
        empty: "Nothing to play here",
        empty_body: "No line in this file is a part of a level",
        starts: "OK jumps",
        goes_on: "OK goes on",
        paused: "Paused",
        crashed: "Crashed",
        complete: "Level complete",
        go_on: "Go on",
        again: "Start over",
        other: "Other level",
        level: "Level",
        reached: "Reached",
        best: "Best",
        tries: "Tries",
        cut: "Cut after",
    },
    portuguese: Words {
        title: "Geometry Flip",
        choose: "Fases",
        example: "Exemplo",
        help: "Criar fase",
        open: "Abrir",
        play: "Jogar",
        read: "Ler",
        all_help: "Uma fase é um arquivo de texto que termina em .gflvl, na pasta apps_data/geometry_flip do cartão SD.\n\n\
            Cada linha é uma coisa, a coluna e a altura dela. Um espinho no chão, na coluna 8, é 2,8,0.\n\n\
            1 é um bloco. 2 é um espinho, e 3, 4 e 5 são espinhos que apontam para baixo, esquerda e direita.\n\n\
            6 faz do cubo uma nave, e 7 faz da nave um cubo. Depois do 8 a nave cai para cima, e depois do 9, para \
            baixo.\n\n\
            Uma plataforma de 15 blocos é b,10,0,15, e w é o mesmo que b. O que vem depois de # é só para quem lê.",
        none_yet: "Copie arquivos .gflvl para apps_data/geometry_flip no cartão SD",
        empty: "Nada para jogar aqui",
        empty_body: "Nenhuma linha deste arquivo é parte de uma fase",
        starts: "OK pula",
        goes_on: "OK continua",
        paused: "Em pausa",
        crashed: "Bateu",
        complete: "Fase completa",
        go_on: "Continuar",
        again: "Recomeçar",
        other: "Outra fase",
        level: "Fase",
        reached: "Chegou a",
        best: "Recorde",
        tries: "Tentativas",
        cut: "Cortada após",
    },
};
