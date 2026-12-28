// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

use crate::{
    formula::{Refusal, Token},
    function::Function,
    work::Trouble,
};

pub struct Words {
    pub title: &'static str,
    pub functions: &'static str,
    pub insert: &'static str,
    unfinished: &'static str,
    divided_by_zero: &'static str,
    too_large: &'static str,
    almost_zero: &'static str,
    no_answer: &'static str,
    not_here: &'static str,
    full: &'static str,
    /// In the order of [`Function::ALL`].
    about: [&'static str; Function::ALL.len()],
    pi: &'static str,
    e: &'static str,
    last_answer: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Calculator",
        functions: "Functions",
        insert: "Insert",
        unfinished: "Not finished",
        divided_by_zero: "Divided by 0",
        too_large: "Too large",
        almost_zero: "Almost 0",
        no_answer: "No answer",
        not_here: "Not here",
        full: "No more room",
        about: [
            "Square root",
            "Sine, in radians",
            "Cosine, in radians",
            "Tangent, in radians",
            "Arc sine",
            "Arc cosine",
            "Arc tangent",
            "Angle of (y, x)",
            "Hyperbolic sine",
            "Hyperbolic cosine",
            "Hyperbolic tangent",
            "Natural logarithm",
            "Logarithm, base 10",
            "e to a power",
            "Without the sign",
            "Rounds down",
            "Rounds up",
            "Factorial",
            "Ways to pick r of n",
            "Ways to order r of n",
        ],
        pi: "3.14159…",
        e: "2.71828…",
        last_answer: "Last answer",
    },
    portuguese: Words {
        title: "Calculadora",
        functions: "Funções",
        insert: "Inserir",
        unfinished: "Incompleta",
        divided_by_zero: "Dividiu por 0",
        too_large: "Grande demais",
        almost_zero: "Quase 0",
        no_answer: "Sem resposta",
        not_here: "Aqui não",
        full: "Sem espaço",
        about: [
            "Raiz quadrada",
            "Seno, em radianos",
            "Cosseno, em radianos",
            "Tangente, em radianos",
            "Arco seno",
            "Arco cosseno",
            "Arco tangente",
            "Ângulo de (y; x)",
            "Seno hiperbólico",
            "Cosseno hiperbólico",
            "Tangente hiperbólica",
            "Logaritmo natural",
            "Logaritmo, base 10",
            "e elevado a",
            "Sem o sinal",
            "Arredonda para baixo",
            "Arredonda para cima",
            "Fatorial",
            "Escolhas de r em n",
            "Ordens de r em n",
        ],
        pi: "3,14159…",
        e: "2,71828…",
        last_answer: "Última resposta",
    },
};

impl Words {
    pub const fn trouble(&self, trouble: Trouble) -> &'static str {
        match trouble {
            Trouble::Unfinished => self.unfinished,
            Trouble::DividedByZero => self.divided_by_zero,
            Trouble::TooLarge => self.too_large,
            Trouble::AlmostZero => self.almost_zero,
            Trouble::NoAnswer => self.no_answer,
        }
    }

    pub const fn refusal(&self, refusal: Refusal) -> &'static str {
        match refusal {
            Refusal::NotHere => self.not_here,
            Refusal::Full => self.full,
        }
    }

    pub fn about(&self, token: Token) -> &'static str {
        match token {
            Token::Function(function) => self.about[function as usize],
            Token::Pi => self.pi,
            Token::E => self.e,
            _ => self.last_answer,
        }
    }
}
