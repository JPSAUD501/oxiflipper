// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

use crate::game::BOXES;

pub struct Words {
    pub turn: &'static str,
    /// Which roll of the turn it was.
    pub nth_roll: &'static str,
    pub roll: &'static str,
    pub keep: &'static str,
    pub let_go: &'static str,
    /// What Down opens.
    pub points: &'static str,
    pub score: &'static str,
    pub total: &'static str,
    /// The sum of the first six boxes, which has a bonus.
    pub upper: &'static str,
    pub bonus: &'static str,
    pub rules: &'static str,
    pub read: &'static str,
    pub text: &'static str,
    pub boxes: [&'static str; BOXES],
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        turn: "Turn",
        nth_roll: "Roll",
        roll: "Roll",
        keep: "Keep",
        let_go: "Let go",
        points: "Points",
        score: "Score",
        total: "Total",
        upper: "1s to 6s",
        bonus: "Bonus",
        rules: "Rules",
        read: "Read",
        text: "Each turn has up to three rolls. Keep the dice you like, and roll the others again. Then choose a box \
               for them. Each of the 13 boxes takes one turn, also for no points.\n\
               1s to 6s: the sum of that face. With 63 in all six you get 35 more.\n\
               3 alike, 4 alike and chance: the sum of all dice\n\
               Full house, three and two alike: 25\n\
               4 in a row, the small straight: 30\n\
               5 in a row, the large straight: 40\n\
               Yatzee, five alike: 50, and 100 for each one after it, which takes no turn",
        boxes: [
            "Ones",
            "Twos",
            "Threes",
            "Fours",
            "Fives",
            "Sixes",
            "3 alike",
            "4 alike",
            "Full house",
            "4 in a row",
            "5 in a row",
            "Chance",
            "Yatzee",
        ],
    },
    portuguese: Words {
        turn: "Vez",
        nth_roll: "Rolagem",
        roll: "Rolar",
        keep: "Fixar",
        let_go: "Soltar",
        points: "Pontos",
        score: "Marcar",
        total: "Total",
        upper: "De 1 a 6",
        bonus: "Bônus",
        rules: "Regras",
        read: "Ler",
        text: "Cada vez tem até três rolagens. Fixe os dados de que gostar e role os outros de novo. Depois escolha \
               uma casa para eles. Cada uma das 13 casas vale uma vez, mesmo sem pontos.\n\
               De 1 a 6: a soma dessa face. Com 63 nas seis, você ganha mais 35.\n\
               Trinca, quadra e chance: a soma de todos os dados\n\
               Full house, três e dois iguais: 25\n\
               Seq. de 4, a menor: quatro seguidos, 30\n\
               Seq. de 5, a maior: cinco seguidos, 40\n\
               Yatzee, cinco iguais: 50, e 100 para cada um depois dele, que não gasta a vez",
        boxes: [
            "Uns",
            "Dois",
            "Três",
            "Quatros",
            "Cincos",
            "Seis",
            "Trinca",
            "Quadra",
            "Full house",
            "Seq. de 4",
            "Seq. de 5",
            "Chance",
            "Yatzee",
        ],
    },
};
