// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub letters: &'static str,
    pub length: &'static str,
    pub another: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words { title: "Password", letters: "Letters", length: "Length", another: "Another" },
    portuguese: Words { title: "Senha", letters: "Letras", length: "Tamanho", another: "Outra" },
};
