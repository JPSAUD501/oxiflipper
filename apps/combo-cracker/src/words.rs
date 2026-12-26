// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub grooves: [&'static str; 2],
    pub resistance: &'static str,
    pub dial: &'static str,
    pub dials: [&'static str; 2],
    pub help: &'static str,
    pub find: &'static str,
    pub change: &'static str,
    pub read: &'static str,
    pub choose: &'static str,
    pub which_third: &'static str,
    pub cannot_tell: &'static str,
    /// How many there are comes before it.
    pub codes: &'static str,
    pub dial_it: &'static str,
    pub none_opened: &'static str,
    pub see: &'static str,
    /// The three numbers go after the first three parts.
    pub steps: [&'static str; 4],
    pub no_code: &'static str,
    pub no_code_body: &'static str,
    pub measure_again: &'static str,
    pub measure_again_body: &'static str,
    pub how_to: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Combo Cracker",
        grooves: ["Groove 1", "Groove 2"],
        resistance: "Sticks at",
        dial: "Dial",
        dials: ["Numbers", "Letters"],
        help: "How to",
        find: "Find codes",
        change: "Change",
        read: "Read",
        choose: "Choose",
        which_third: "Which gives more?",
        cannot_tell: "I cannot tell",
        codes: "codes",
        dial_it: "Dial",
        none_opened: "None opened",
        see: "See",
        steps: [
            "Turn right 3 times and stop at ",
            ".\nTurn left, go past it once and stop at ",
            ".\nTurn right and stop at ",
            ".\nPull. If it stays shut, go back and try the next one.",
        ],
        no_code: "This does not add up",
        no_code_body: "Feel for both grooves again",
        measure_again: "Feel for it again",
        measure_again_body: "Where it sticks is often one number off",
        how_to: "Groove 1\n\
            Turn the dial to 0. Pull the shackle hard and turn left, slowly, until the dial catches between two \
            places. If both are whole numbers, pull a little less and go on to the next groove. If both are halves, \
            such as 2.5 and 3.5, the number between them is the one: 3.\n\n\
            Groove 2\n\
            The next one of the same kind. Both come before 11.\n\n\
            Sticks at\n\
            Pull half as hard and turn right until the dial sticks. Do it a few times to be sure. It can be a half, \
            such as 14.5.\n\n\
            Third number\n\
            Find codes shows what it can be. Go to each of them, pull hard, and see how far the dial still moves. The \
            one that gives more is right, and leaves 8 codes to try.\n\n\
            The method is by Samy Kamkar: samy.pl/master",
    },
    portuguese: Words {
        title: "Abrir cadeado",
        grooves: ["Encaixe 1", "Encaixe 2"],
        resistance: "Trava em",
        dial: "Disco",
        dials: ["Números", "Letras"],
        help: "Como fazer",
        find: "Ver códigos",
        change: "Mudar",
        read: "Ler",
        choose: "Escolher",
        which_third: "Qual cede mais?",
        cannot_tell: "Não sei",
        codes: "códigos",
        dial_it: "Girar",
        none_opened: "Nenhum abriu",
        see: "Ver",
        steps: [
            "Gire 3 voltas à direita e pare no ",
            ".\nGire à esquerda, passe por ele uma vez e pare no ",
            ".\nGire à direita e pare no ",
            ".\nPuxe. Se não abrir, volte e tente o próximo.",
        ],
        no_code: "A conta não fecha",
        no_code_body: "Procure os dois encaixes de novo",
        measure_again: "Meça de novo",
        measure_again_body: "O ponto em que trava costuma errar por um número",
        how_to: "Encaixe 1\n\
            Ponha o disco no 0. Puxe a haste com força e gire devagar à esquerda, até o disco prender entre dois \
            pontos. Se os dois forem números inteiros, puxe um pouco menos e vá para o próximo encaixe. Se os dois \
            forem meios, como 2.5 e 3.5, vale o número entre eles: 3.\n\n\
            Encaixe 2\n\
            O próximo do mesmo tipo. Os dois vêm antes do 11.\n\n\
            Trava em\n\
            Puxe com metade da força e gire à direita até o disco travar. Repita para ter certeza. Pode ser um \
            meio, como 14.5.\n\n\
            Terceiro número\n\
            Ver códigos mostra qual pode ser. Vá até cada um, puxe com força e veja quanto o disco ainda anda. O que \
            cede mais é o certo, e sobram 8 códigos para tentar.\n\n\
            O método é de Samy Kamkar: samy.pl/master",
    },
};
