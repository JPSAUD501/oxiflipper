// SPDX-License-Identifier: GPL-3.0-only

//! What the colors on a resistor say, by IEC 60062:2016.

use oxiflipper_kit::Both;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    Black,
    Brown,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Violet,
    Gray,
    White,
    Gold,
    Silver,
}

/// What a band is there for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// The first is 0.
    Digit(usize),
    Multiplier,
    Tolerance,
    /// How much the value changes with the temperature.
    Coefficient,
}

/// How many bands the resistor has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Count {
    Three,
    Four,
    Five,
    Six,
}

impl Color {
    pub const ALL: [Self; 12] = [
        Self::Black,
        Self::Brown,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Violet,
        Self::Gray,
        Self::White,
        Self::Gold,
        Self::Silver,
    ];

    pub const fn name(self) -> Both<&'static str> {
        match self {
            Self::Black => Both { english: "Black", portuguese: "Preto" },
            Self::Brown => Both { english: "Brown", portuguese: "Marrom" },
            Self::Red => Both { english: "Red", portuguese: "Vermelho" },
            Self::Orange => Both { english: "Orange", portuguese: "Laranja" },
            Self::Yellow => Both { english: "Yellow", portuguese: "Amarelo" },
            Self::Green => Both { english: "Green", portuguese: "Verde" },
            Self::Blue => Both { english: "Blue", portuguese: "Azul" },
            Self::Violet => Both { english: "Violet", portuguese: "Violeta" },
            Self::Gray => Both { english: "Gray", portuguese: "Cinza" },
            Self::White => Both { english: "White", portuguese: "Branco" },
            Self::Gold => Both { english: "Gold", portuguese: "Dourado" },
            Self::Silver => Both { english: "Silver", portuguese: "Prata" },
        }
    }

    /// For a band that is too narrow for the name. No two are the same.
    pub const fn short(self) -> Both<&'static str> {
        match self {
            Self::Black => Both { english: "Bk", portuguese: "Pt" },
            Self::Brown => Both { english: "Br", portuguese: "Ma" },
            Self::Red => Both { english: "Re", portuguese: "Vm" },
            Self::Orange => Both { english: "Or", portuguese: "La" },
            Self::Yellow => Both { english: "Ye", portuguese: "Am" },
            Self::Green => Both { english: "Gr", portuguese: "Vd" },
            Self::Blue => Both { english: "Bl", portuguese: "Az" },
            Self::Violet => Both { english: "Vi", portuguese: "Vi" },
            Self::Gray => Both { english: "Gy", portuguese: "Cz" },
            Self::White => Both { english: "Wh", portuguese: "Br" },
            Self::Gold => Both { english: "Go", portuguese: "Do" },
            Self::Silver => Both { english: "Si", portuguese: "Pr" },
        }
    }

    pub const fn digit(self) -> Option<u8> {
        match self {
            Self::Gold | Self::Silver => None,
            _ => Some(self as u8),
        }
    }

    /// What the digits are multiplied with, as a power of ten.
    pub const fn power(self) -> i32 {
        match self {
            Self::Gold => -1,
            Self::Silver => -2,
            _ => self as i32,
        }
    }

    /// In percent.
    pub const fn tolerance(self) -> Option<&'static str> {
        Some(match self {
            Self::Brown => "1",
            Self::Red => "2",
            Self::Orange => "0.05",
            Self::Yellow => "0.02",
            Self::Green => "0.5",
            Self::Blue => "0.25",
            Self::Violet => "0.1",
            Self::Gray => "0.01",
            Self::Gold => "5",
            Self::Silver => "10",
            Self::Black | Self::White => return None,
        })
    }

    /// In parts of a million for each kelvin.
    pub const fn coefficient(self) -> Option<&'static str> {
        Some(match self {
            Self::Black => "250",
            Self::Brown => "100",
            Self::Red => "50",
            Self::Orange => "15",
            Self::Yellow => "25",
            Self::Green => "20",
            Self::Blue => "10",
            Self::Violet => "5",
            Self::Gray => "1",
            Self::White | Self::Gold | Self::Silver => return None,
        })
    }
}

impl Role {
    pub const fn takes(self, color: Color) -> bool {
        match self {
            Self::Digit(_) => color.digit().is_some(),
            Self::Multiplier => true,
            Self::Tolerance => color.tolerance().is_some(),
            Self::Coefficient => color.coefficient().is_some(),
        }
    }

    /// The color after this one, or before it, that a band like this can have.
    pub fn step(self, color: Color, is_next: bool) -> Color {
        let (at, count) = (color as usize, Color::ALL.len());
        let steps = (1..count).map(|step| if is_next { at + step } else { at + count - step });
        steps.map(|at| Color::ALL[at % count]).find(|color| self.takes(*color)).unwrap_or(color)
    }
}

impl Count {
    pub const ALL: [Self; 4] = [Self::Three, Self::Four, Self::Five, Self::Six];

    pub const fn bands(self) -> usize {
        self.roles().len()
    }

    pub const fn roles(self) -> &'static [Role] {
        use Role::{Coefficient, Digit, Multiplier, Tolerance};
        match self {
            Self::Three => &[Digit(0), Digit(1), Multiplier],
            Self::Four => &[Digit(0), Digit(1), Multiplier, Tolerance],
            Self::Five => &[Digit(0), Digit(1), Digit(2), Multiplier, Tolerance],
            Self::Six => &[Digit(0), Digit(1), Digit(2), Multiplier, Tolerance, Coefficient],
        }
    }
}

/// The colors of a resistor with any number of bands. What it has no band for waits for one that does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Colors {
    pub digits: [Color; 3],
    pub multiplier: Color,
    pub tolerance: Color,
    pub coefficient: Color,
}

impl Colors {
    pub const fn of(&self, role: Role) -> Color {
        match role {
            Role::Digit(at) => self.digits[at],
            Role::Multiplier => self.multiplier,
            Role::Tolerance => self.tolerance,
            Role::Coefficient => self.coefficient,
        }
    }

    pub const fn of_mut(&mut self, role: Role) -> &mut Color {
        match role {
            Role::Digit(at) => &mut self.digits[at],
            Role::Multiplier => &mut self.multiplier,
            Role::Tolerance => &mut self.tolerance,
            Role::Coefficient => &mut self.coefficient,
        }
    }

    /// The digits as a number, before the multiplier.
    pub fn number(&self, count: Count) -> u32 {
        let digits = count.roles().iter().filter(|role| matches!(role, Role::Digit(_)));
        digits.fold(0, |number, role| 10 * number + u32::from(self.of(*role).digit().unwrap_or(0)))
    }

    /// In percent. Without a band for it, it is the widest there is.
    pub fn tolerance(&self, count: Count) -> &'static str {
        let has_band = count.roles().contains(&Role::Tolerance);
        if has_band { self.tolerance.tolerance().unwrap_or_default() } else { "20" }
    }

    pub fn coefficient(&self, count: Count) -> Option<&'static str> {
        if count.roles().contains(&Role::Coefficient) { self.coefficient.coefficient() } else { None }
    }
}
