// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

/// What the questions of an app say, besides what the app gives them.
pub(super) struct Words {
    pub save: &'static str,
    pub space: &'static str,
    pub erase: &'static str,
    pub all: &'static str,
    pub taken: &'static str,
    pub bad_name: &'static str,
    pub no_day: &'static str,
    pub no_time: &'static str,
    pub open: &'static str,
    pub reading: &'static str,
    pub no_room: &'static str,
    pub no_room_body: &'static str,
    pub nothing: &'static str,
    pub not_shown: &'static str,
    /// Followed by how many files.
    pub hand_over: &'static str,
    pub choose: &'static str,
    pub leave_out: &'static str,
}

pub(super) const WORDS: Both<Words> = Both {
    english: Words {
        save: "Save",
        space: "Space",
        erase: "Erase",
        all: "All",
        taken: "Name in use",
        bad_name: "Not in a name",
        no_day: "No such day",
        no_time: "No such time",
        open: "Open",
        reading: "Reading the card",
        no_room: "No memory left",
        no_room_body: "The app uses all of it.",
        nothing: "Nothing here yet",
        not_shown: "Not shown",
        hand_over: "Use",
        choose: "Choose",
        leave_out: "Leave out",
    },
    portuguese: Words {
        save: "Salvar",
        space: "Espaço",
        erase: "Apagar",
        all: "Tudo",
        taken: "Nome em uso",
        bad_name: "Letra inválida",
        no_day: "Esse dia não existe",
        no_time: "Essa hora não existe",
        open: "Abrir",
        reading: "Lendo o cartão",
        no_room: "Memória cheia",
        no_room_body: "O app está usando toda ela.",
        nothing: "Nada aqui ainda",
        not_shown: "Ocultos",
        hand_over: "Usar",
        choose: "Escolher",
        leave_out: "Tirar",
    },
};
