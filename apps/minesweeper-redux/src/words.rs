// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Both, Trouble};

pub struct Words {
    pub title: &'static str,
    pub play: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    /// The field again, after the game.
    pub look: &'static str,
    pub settings: &'static str,
    pub help: &'static str,
    pub all_help: &'static str,
    pub paused: &'static str,
    pub won: &'static str,
    pub lost: &'static str,
    pub new_best: &'static str,
    pub time: &'static str,
    pub best: &'static str,
    /// The settings are for the game after this one.
    pub next_game: &'static str,
    pub difficulty: &'static str,
    pub difficulties: [&'static str; 3],
    pub width: &'static str,
    pub height: &'static str,
    pub mines: &'static str,
    pub no_guess: &'static str,
    pub effects: &'static str,
    pub change: &'static str,
    /// What the field says over it. None of these has a letter that goes under its line.
    pub has_won: &'static str,
    pub has_lost: &'static str,
    pub makes: &'static str,
    pub ok: &'static str,
    not_saved: &'static str,
    no_card: &'static str,
    full: &'static str,
    protected: &'static str,
    in_use: &'static str,
    card_error: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Mine Sweeper",
        play: "Play",
        go_on: "Go on",
        new_game: "New game",
        look: "See the field",
        settings: "Settings",
        help: "How to play",
        all_help: "Open every tile that has no mine. The first one that you open never has one.\n\n\
            A number says how many mines are in the eight tiles around it.\n\n\
            OK opens a tile. Hold OK to put a flag on a mine, and again to take it away.\n\n\
            OK on a number with all its flags opens the rest around it. A wrong flag loses.\n\n\
            Hold OK on an open tile to go to the closest one that is covered.\n\n\
            With No guess on, every field can be solved by thinking.\n\n\
            After a game, an X is a flag that had no mine under it.",
        paused: "Paused",
        won: "You won",
        lost: "You lost",
        new_best: "New best time",
        time: "Time",
        best: "Best",
        next_game: "Next game",
        difficulty: "Level",
        difficulties: ["Easy", "Medium", "Hard"],
        width: "Width",
        height: "Height",
        mines: "Mines",
        no_guess: "No guess",
        effects: "Effects",
        change: "Change",
        has_won: "You won",
        has_lost: "You lost",
        makes: "One moment",
        ok: "OK: menu",
        not_saved: "Not saved",
        no_card: "No SD card",
        full: "Card is full",
        protected: "Read only",
        in_use: "Card in use",
        card_error: "Card error",
    },
    portuguese: Words {
        title: "Campo Minado",
        play: "Jogar",
        go_on: "Continuar",
        new_game: "Novo jogo",
        look: "Ver o campo",
        settings: "Ajustes",
        help: "Como jogar",
        all_help: "Abra todas as casas sem mina. A primeira nunca tem uma.\n\n\
            Um número diz quantas minas há nas oito casas em volta dele.\n\n\
            OK abre uma casa. Segure OK para pôr uma bandeira em uma mina, e de novo para tirar.\n\n\
            OK em um número com todas as bandeiras abre o resto em volta. Com uma bandeira errada, você perde.\n\n\
            Segure OK em uma casa aberta para ir até a fechada mais próxima.\n\n\
            Com Sem chute ligado, todo campo se resolve só pensando.\n\n\
            Depois do jogo, um X é uma bandeira que não tinha mina embaixo.",
        paused: "Em pausa",
        won: "Você venceu",
        lost: "Você perdeu",
        new_best: "Novo recorde",
        time: "Tempo",
        best: "Recorde",
        next_game: "Próximo jogo",
        difficulty: "Nível",
        difficulties: ["Fácil", "Médio", "Difícil"],
        width: "Largura",
        height: "Altura",
        mines: "Minas",
        no_guess: "Sem chute",
        effects: "Efeitos",
        change: "Mudar",
        has_won: "Venceu",
        has_lost: "Perdeu",
        makes: "Um momento",
        ok: "OK: menu",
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
