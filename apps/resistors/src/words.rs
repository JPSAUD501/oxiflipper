// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

use crate::band::{Count, Role};

pub struct Words {
    pub title: &'static str,
    pub how_many: &'static str,
    pub read: &'static str,
    digits: [&'static str; 3],
    multiplier: &'static str,
    tolerance: &'static str,
    coefficient: &'static str,
    counts: [&'static str; 4],
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Resistor",
        how_many: "How many bands?",
        read: "Read",
        digits: ["Digit 1", "Digit 2", "Digit 3"],
        multiplier: "Multiplier",
        tolerance: "Tolerance",
        coefficient: "Temperature",
        counts: ["3 bands", "4 bands", "5 bands", "6 bands"],
    },
    portuguese: Words {
        title: "Resistor",
        how_many: "Quantas faixas?",
        read: "Ler",
        digits: ["Dígito 1", "Dígito 2", "Dígito 3"],
        multiplier: "Multiplicador",
        tolerance: "Tolerância",
        coefficient: "Temperatura",
        counts: ["3 faixas", "4 faixas", "5 faixas", "6 faixas"],
    },
};

impl Words {
    pub const fn role(&self, role: Role) -> &'static str {
        match role {
            Role::Digit(at) => self.digits[at],
            Role::Multiplier => self.multiplier,
            Role::Tolerance => self.tolerance,
            Role::Coefficient => self.coefficient,
        }
    }

    pub const fn count(&self, count: Count) -> &'static str {
        self.counts[count as usize]
    }
}
