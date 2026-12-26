// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub save: &'static str,
    pub new: &'static str,
    pub open: &'static str,
    pub help: &'static str,
    pub video: &'static str,
    pub read: &'static str,
    pub see: &'static str,
    pub choose: &'static str,
    pub begin: &'static str,
    pub none_yet: &'static str,
    /// Which cut is selected goes after it.
    pub cut: &'static str,
    /// The number goes between them.
    pub too_different: [&'static str; 2],
    pub saved: &'static str,
    pub lose_it: &'static str,
    pub go_on: &'static str,
    pub leave: &'static str,
    pub unknown: &'static str,
    pub unknown_body: &'static str,
    pub how_to: &'static str,
    pub video_about: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Key Copier",
        save: "Save",
        new: "New key",
        open: "Open",
        help: "How to",
        video: "Video",
        read: "Read",
        see: "See",
        choose: "Choose",
        begin: "Start",
        none_yet: "Measure a key and save it",
        cut: "cut",
        too_different: ["At most ", " apart"],
        saved: "Saved",
        lose_it: "Lose the changes?",
        go_on: "Go on",
        leave: "Leave",
        unknown: "Unknown format",
        unknown_body: "The key in this file is not one of those in New key",
        how_to: "Choose the format in New key. It is often stamped on the key.\n\n\
            Lay the key on the display, with its shoulder at the line and its cuts on those of the picture. Look \
            straight down, with one eye closed.\n\n\
            Held sideways, Left and Right choose a cut, and Up and Down change it. Held upright, Up and Down choose \
            it, and Left and Right change it. Go on until the picture is the key. OK saves it.\n\n\
            The numbers are what a locksmith needs. Two cuts side by side may only differ so much, or the key would \
            get stuck. A cut that stops for that has a frame around the number beside it.\n\n\
            By @Torron: github.com/zinongli/KeyCopier",
        video_about: "By Talking Sasquach: from a key to a printed copy",
    },
    portuguese: Words {
        title: "Copiar chave",
        save: "Salvar",
        new: "Nova chave",
        open: "Abrir",
        help: "Como fazer",
        video: "Vídeo",
        read: "Ler",
        see: "Ver",
        choose: "Escolher",
        begin: "Criar",
        none_yet: "Meça uma chave e salve",
        cut: "corte",
        too_different: ["No máximo ", " de diferença"],
        saved: "Salvo",
        lose_it: "Perder as mudanças?",
        go_on: "Continuar",
        leave: "Sair",
        unknown: "Formato não conhecido",
        unknown_body: "A chave deste arquivo não está em Nova chave",
        how_to: "Escolha o formato em Nova chave. Muitas vezes ele vem gravado nela.\n\n\
            Deite a chave na tela, com o ombro na linha e os cortes sobre os do desenho. Olhe bem de cima, com um \
            olho fechado.\n\n\
            Deitado, Esquerda e Direita escolhem um corte, e Cima e Baixo mudam. Em pé, Cima e Baixo escolhem, e \
            Esquerda e Direita mudam. Siga até o desenho ficar igual à chave. OK salva.\n\n\
            Os números são o que um chaveiro precisa. Dois cortes vizinhos só podem diferir até certo ponto, senão a \
            chave prende. Quando um corte para por isso, o número ao lado ganha uma moldura.\n\n\
            Por @Torron: github.com/zinongli/KeyCopier",
        video_about: "De Talking Sasquach: da chave à cópia impressa",
    },
};
