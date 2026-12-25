// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub type_a_text: &'static str,
    pub type_a_text_body: &'static str,
    pub text: &'static str,
    pub write: &'static str,
    pub shifts: &'static str,
    /// Its number comes after it.
    pub shift: &'static str,
    pub see: &'static str,
    pub read: &'static str,
    /// The other shift goes between them.
    pub way_back: [&'static str; 2],
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Caesar Cipher",
        type_a_text: "Type a text",
        type_a_text_body: "You see it with all 25 shifts",
        text: "Text",
        write: "Type",
        shifts: "Shifts",
        shift: "Shift",
        see: "See",
        read: "Read",
        way_back: ["Shift ", " turns it back."],
    },
    portuguese: Words {
        title: "Cifra de César",
        type_a_text: "Digite um texto",
        type_a_text_body: "Ele aparece com os 25 avanços",
        text: "Texto",
        write: "Digitar",
        shifts: "Avanços",
        shift: "Avanço",
        see: "Ver",
        read: "Ler",
        way_back: ["O avanço ", " desfaz este."],
    },
};
