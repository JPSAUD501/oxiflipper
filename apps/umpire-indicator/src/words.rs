// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub name: &'static str,
    pub balls: &'static str,
    pub strikes: &'static str,
    pub outs: &'static str,
    pub undo: &'static str,
    pub next_batter: &'static str,
    /// The fourth ball.
    pub walk: &'static str,
    pub strikeout: &'static str,
    /// The third out.
    pub half: &'static str,
    /// The title of the list.
    pub count: &'static str,
    pub go_on: &'static str,
    pub clear: &'static str,
    pub not_saved: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        name: "Umpire Indicator",
        balls: "Balls",
        strikes: "Strikes",
        outs: "Outs",
        undo: "Undo",
        next_batter: "Batter",
        walk: "Walk",
        strikeout: "Strikeout",
        half: "Third out",
        count: "Count",
        go_on: "Go on",
        clear: "Clear all",
        not_saved: "Not saved",
    },
    portuguese: Words {
        name: "Contagem do árbitro",
        balls: "Bolas",
        strikes: "Strikes",
        outs: "Outs",
        undo: "Desfazer",
        next_batter: "Rebatedor",
        walk: "Quatro bolas",
        strikeout: "Strikeout",
        half: "Três outs",
        count: "Contagem",
        go_on: "Continuar",
        clear: "Zerar tudo",
        not_saved: "Não salvo",
    },
};
