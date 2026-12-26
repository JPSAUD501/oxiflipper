// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub name: &'static str,
    pub bet: &'static str,
    pub spin: &'static str,
    pub stop: &'static str,
    /// Before the first spin.
    pub hint: &'static str,
    /// Before the amount.
    pub win: &'static str,
    /// The same, when no win was higher.
    pub best_win: &'static str,
    pub nothing: &'static str,
    pub lost: &'static str,
    /// Between the whole part of an amount and its cents.
    pub point: char,
    pub money: &'static str,
    pub clear: &'static str,
    pub prizes: &'static str,
    pub read: &'static str,
    pub rules: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        name: "Slot Machine",
        bet: "Bet",
        spin: "Spin",
        stop: "Stop",
        hint: "Two alike win",
        win: "You win",
        best_win: "New best",
        nothing: "Nothing alike",
        lost: "Out of money",
        point: '.',
        money: "Money",
        clear: "Clear",
        prizes: "Prizes",
        read: "Read",
        rules: "Two, three or four reels turn, by chance. Two or more that are alike win, wherever they are.\n\
                What is on them says how much:\n\
                Two alike: a third of it, times the bet\n\
                Three alike: half of it\n\
                Four alike: all of it\n\
                Two pairs win both. You also get the bet back.\n\
                The dark x2 and the clear one are not alike.\n\
                The best is the highest win of a single spin.\n\
                There is no more money than 9999999.",
    },
    portuguese: Words {
        name: "Caça-níquel",
        bet: "Aposta",
        spin: "Girar",
        stop: "Parar",
        hint: "Dois iguais ganham",
        win: "Ganhou",
        best_win: "Recorde",
        nothing: "Nenhum par",
        lost: "O dinheiro acabou",
        point: ',',
        money: "Dinheiro",
        clear: "Zerar",
        prizes: "Prêmios",
        read: "Ler",
        rules: "Dois, três ou quatro rolos giram, por sorte. Dois ou mais iguais ganham, onde quer que estejam.\n\
                O que está neles diz quanto:\n\
                Dois iguais: um terço disso, vezes a aposta\n\
                Três iguais: metade\n\
                Quatro iguais: tudo\n\
                Dois pares ganham os dois. A aposta também volta.\n\
                O x2 escuro e o claro não são iguais.\n\
                O recorde é o maior prêmio de um só giro.\n\
                Não há mais dinheiro que 9999999.",
    },
};
