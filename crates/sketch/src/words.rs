// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    /// How to draw, for an empty picture.
    pub how: [&'static str; 3],
    pub pencil_up: &'static str,
    pub pencil_down: &'static str,
    pub go_on: &'static str,
    pub save: &'static str,
    pub open: &'static str,
    pub undo: &'static str,
    pub eraser: &'static str,
    pub pencil: &'static str,
    pub clear: &'static str,
    /// The picture is not on the card yet, so it goes away with the app.
    pub not_kept: &'static str,
    pub why: &'static str,
    /// Of the picture.
    pub name: &'static str,
    pub saved: &'static str,
    pub none_yet: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        how: ["OK: a dot", "Hold OK: a line", "Back: menu"],
        pencil_up: "pencil up",
        pencil_down: "pencil down",
        go_on: "Go on",
        save: "Save",
        open: "Open",
        undo: "Undo",
        eraser: "Eraser",
        pencil: "Pencil",
        clear: "Clear",
        not_kept: "Not kept",
        why: "Why",
        name: "Name",
        saved: "Saved",
        none_yet: "The pictures that you save will be here",
    },
    portuguese: Words {
        how: ["OK: um ponto", "Segure OK: linha", "Voltar: menu"],
        pencil_up: "lápis no ar",
        pencil_down: "lápis no papel",
        go_on: "Continuar",
        save: "Salvar",
        open: "Abrir",
        undo: "Desfazer",
        eraser: "Borracha",
        pencil: "Lápis",
        clear: "Limpar",
        not_kept: "Não salvo",
        why: "Motivo",
        name: "Nome",
        saved: "Salvo",
        none_yet: "Os desenhos que você salvar ficam aqui",
    },
};
