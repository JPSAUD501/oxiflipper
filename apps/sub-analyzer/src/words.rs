// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub heading: &'static str,
    pub body: &'static str,
    pub choose: &'static str,
    /// Over the list of files.
    pub which: &'static str,
    pub no_files: &'static str,
    pub open: &'static str,
    pub another: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Sub-GHz Analyzer",
        heading: "Look into a file",
        body: "See what a saved signal says. Nothing is sent.",
        choose: "Choose a file",
        which: "Which signal?",
        no_files: "Save a signal with Sub-GHz first",
        open: "Open",
        another: "Another file",
    },
    portuguese: Words {
        title: "Analisador Sub-GHz",
        heading: "Ver um arquivo",
        body: "Veja o que um sinal salvo diz. Nada é enviado.",
        choose: "Escolher",
        which: "Qual sinal?",
        no_files: "Salve antes um sinal com o Sub-GHz",
        open: "Abrir",
        another: "Outro arquivo",
    },
};
