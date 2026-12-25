// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub saved: &'static str,
    pub new: &'static str,
    pub open: &'static str,
    pub write: &'static str,
    pub none_yet: &'static str,
    pub text: &'static str,
    pub name: &'static str,
    pub save: &'static str,
    pub change: &'static str,
    pub mode: &'static str,
    /// In the order of `Mode::ALL`.
    pub modes: [&'static str; 3],
    pub version: &'static str,
    pub level: &'static str,
    /// In the order of `Level::ALL`.
    pub levels: [&'static str; 4],
    pub too_long: &'static str,
    pub too_long_body: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "QR Code",
        saved: "Saved codes",
        new: "New",
        open: "Open",
        write: "Type",
        none_yet: "Make one with New",
        text: "Text",
        name: "Name",
        save: "Save",
        change: "Change",
        mode: "Mode",
        modes: ["Numbers", "Capitals", "Any text"],
        version: "Version",
        level: "Repair",
        levels: ["Low", "Medium", "High", "Highest"],
        too_long: "The text is too long",
        too_long_body: "The display has no room for its code",
    },
    portuguese: Words {
        title: "QR Code",
        saved: "Códigos salvos",
        new: "Novo",
        open: "Abrir",
        write: "Digitar",
        none_yet: "Crie um em Novo",
        text: "Texto",
        name: "Nome",
        save: "Salvar",
        change: "Mudar",
        mode: "Modo",
        modes: ["Números", "Maiúsculas", "Texto"],
        version: "Versão",
        level: "Reparo",
        levels: ["Baixa", "Média", "Alta", "Máxima"],
        too_long: "O texto é longo demais",
        too_long_body: "O código não cabe na tela",
    },
};
