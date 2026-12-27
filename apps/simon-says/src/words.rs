// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Both, Trouble};

pub struct Words {
    pub play: &'static str,
    pub how: &'static str,
    /// Simon plays.
    pub listen: &'static str,
    /// The person plays.
    pub your_turn: &'static str,
    pub right: &'static str,
    pub wrong: &'static str,
    pub round: &'static str,
    /// No mistake is forgiven any more.
    pub last_try: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub new_best: &'static str,
    /// The person got through every round that there is.
    pub all: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    /// The rounds that the person got through.
    pub rounds: &'static str,
    pub best: &'static str,
    /// Up, down, left and right.
    pub ways: [&'static str; 4],
    not_saved: &'static str,
    no_card: &'static str,
    full: &'static str,
    protected: &'static str,
    in_use: &'static str,
    card_error: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        play: "Play",
        how: "Listen to Simon, then play it again with the arrows",
        listen: "Listen",
        your_turn: "Your turn",
        right: "Right!",
        wrong: "Wrong",
        round: "Round",
        last_try: "Last try",
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        all: "All rounds done",
        go_on: "Go on",
        new_game: "New game",
        rounds: "Rounds",
        best: "Best",
        ways: ["up", "down", "left", "right"],
        not_saved: "Not saved",
        no_card: "No SD card",
        full: "Card is full",
        protected: "Read only",
        in_use: "Card in use",
        card_error: "Card error",
    },
    portuguese: Words {
        play: "Jogar",
        how: "Escute o Simon e repita com as setas",
        listen: "Escute",
        your_turn: "Sua vez",
        right: "Isso!",
        wrong: "Errou",
        round: "Rodada",
        last_try: "Última vez",
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        all: "Fim das rodadas",
        go_on: "Continuar",
        new_game: "Novo jogo",
        rounds: "Rodadas",
        best: "Recorde",
        ways: ["cima", "baixo", "esquerda", "direita"],
        not_saved: "Não salvo",
        no_card: "Sem cartão",
        full: "Cartão cheio",
        protected: "Só leitura",
        in_use: "SD em uso",
        card_error: "Erro no SD",
    },
};

impl Words {
    /// In rows of their own, because side by side they do not fit in portrait.
    pub const fn not_saved(&self, trouble: Trouble) -> [&'static str; 2] {
        let why = match trouble {
            Trouble::NoCard => self.no_card,
            Trouble::Full => self.full,
            Trouble::Protected => self.protected,
            Trouble::InUse => self.in_use,
            Trouble::Taken | Trouble::Gone | Trouble::BadName | Trouble::NotAllowed | Trouble::Damaged => {
                self.card_error
            }
        };
        [self.not_saved, why]
    }
}
