// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub open: &'static str,
    pub open_file: &'static str,
    pub no_file: &'static str,
    /// On a card with no file at all, or with none of those that the app opens.
    pub none_yet: &'static str,
    pub details: &'static str,
    pub name: &'static str,
    pub folder: &'static str,
    pub size: &'static str,
    pub bytes: &'static str,
    pub empty: &'static str,
    pub empty_body: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        open: "Open",
        open_file: "Open a file",
        no_file: "No file is open",
        none_yet: "Copy one to the SD card",
        details: "Details",
        name: "Name",
        folder: "Folder",
        size: "Size",
        bytes: "bytes",
        empty: "The file is empty",
        empty_body: "There is nothing in it to show",
    },
    portuguese: Words {
        open: "Abrir",
        open_file: "Abrir arquivo",
        no_file: "Nenhum arquivo aberto",
        none_yet: "Copie um para o cartão SD",
        details: "Detalhes",
        name: "Nome",
        folder: "Pasta",
        size: "Tamanho",
        bytes: "bytes",
        empty: "O arquivo está vazio",
        empty_body: "Não há nada nele para mostrar",
    },
};
