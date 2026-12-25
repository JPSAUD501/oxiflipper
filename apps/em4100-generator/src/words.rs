// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub heading: &'static str,
    pub body: &'static str,
    pub choose: &'static str,
    /// Over the list of files.
    pub card: &'static str,
    pub no_cards: &'static str,
    pub is_there: &'static str,
    pub keep: &'static str,
    pub replace: &'static str,
    pub saved: &'static str,
    /// The name of the list goes between them.
    pub saved_body: [&'static str; 2],
    pub another: &'static str,
    pub other_type: &'static str,
    pub other_type_body: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "EM4100 Generator",
        heading: "Codes like your card",
        body: "Makes a list of 38 codes to try with RFID Fuzzer",
        choose: "Choose",
        card: "Which card?",
        no_cards: "Read one with RFID first",
        is_there: "There is a list",
        keep: "Keep both",
        replace: "Replace it",
        saved: "38 codes saved",
        saved_body: ["Open ", " with RFID Fuzzer"],
        another: "Another",
        other_type: "Not an EM4100 card",
        other_type_body: "Its codes are not like these",
    },
    portuguese: Words {
        title: "Gerador EM4100",
        heading: "Códigos do seu cartão",
        body: "Cria uma lista de 38 códigos para testar no RFID Fuzzer",
        choose: "Escolher",
        card: "Qual cartão?",
        no_cards: "Leia um no RFID antes",
        is_there: "Já existe uma lista",
        keep: "Manter as duas",
        replace: "Substituir",
        saved: "38 códigos salvos",
        saved_body: ["Abra ", " no RFID Fuzzer"],
        another: "Outro",
        other_type: "Não é um EM4100",
        other_type_body: "Os códigos dele são de outro tipo",
    },
};
