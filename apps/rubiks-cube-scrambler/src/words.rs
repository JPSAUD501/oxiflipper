// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub new: &'static str,
    pub more: &'static str,
    pub vibrate: &'static str,
    pub change: &'static str,
    pub before: &'static str,
    pub show: &'static str,
    pub letters: &'static str,
    pub read: &'static str,
    pub text: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        new: "New",
        more: "More",
        vibrate: "Vibrate",
        change: "Change",
        before: "Previous",
        show: "Show",
        letters: "The letters",
        read: "Read",
        text: "Start with a solved cube, and do the moves line by line. Each letter is a side of the cube:\n\
               R is right, L is left\n\
               U is the top, D the bottom\n\
               F is the front, B the back\n\
               A letter alone turns its side a quarter clockwise, as if you looked right at it.\n\
               With ' it turns the other way.\n\
               With 2 it turns twice.",
    },
    portuguese: Words {
        new: "Novo",
        more: "Mais",
        vibrate: "Vibrar",
        change: "Mudar",
        before: "O anterior",
        show: "Mostrar",
        letters: "As letras",
        read: "Ler",
        text: "Comece com o cubo resolvido e faça os movimentos linha por linha. Cada letra é um lado do cubo:\n\
               R é a direita, L a esquerda\n\
               U é o topo, D a base\n\
               F é a frente, B o fundo\n\
               Uma letra sozinha gira o lado um quarto de volta em sentido horário, como se você olhasse de frente para ele.\n\
               Com ' ele gira para o outro lado.\n\
               Com 2 ele gira duas vezes.",
    },
};
