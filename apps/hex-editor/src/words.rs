// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    /// What OK does, and what else can be done, under the file.
    pub change: &'static str,
    pub hold: &'static str,
    pub save: &'static str,
    pub cancel: &'static str,
    pub type_bytes: &'static str,
    pub type_text: &'static str,
    pub bytes_title: &'static str,
    pub text_title: &'static str,
    pub undo: &'static str,
    pub as_text: &'static str,
    pub go_to_part: &'static str,
    pub go_to_address: &'static str,
}

pub const WORDS: &Both<Words> = &Both {
    english: Words {
        change: "change",
        hold: "Hold: menu",
        save: "save",
        cancel: "Back: cancel",
        type_bytes: "New hex",
        type_text: "New text",
        bytes_title: "New bytes from here",
        text_title: "New text from here",
        undo: "Undo",
        as_text: "Text",
        go_to_part: "Go to %",
        go_to_address: "Address",
    },
    portuguese: Words {
        change: "mudar",
        hold: "Segure: menu",
        save: "salvar",
        cancel: "Voltar: anula",
        type_bytes: "Hex novo",
        type_text: "Texto novo",
        bytes_title: "Novos bytes daqui",
        text_title: "Novo texto daqui",
        undo: "Desfazer",
        as_text: "Texto",
        go_to_part: "Ir para %",
        go_to_address: "Endereço",
    },
};

pub const TOO_LONG: &Both<[&str; 2]> = &Both {
    english: ["It does not fit", "The file keeps its size, and it ends before that"],
    portuguese: ["Não cabe", "O arquivo não muda de tamanho e acaba antes"],
};
