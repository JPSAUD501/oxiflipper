// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_keypad::tidy;
use oxiflipper_kit::Both;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quantity {
    Voltage,
    Current,
    Resistance,
}

/// All of a circuit, in volts, amperes and ohms.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Circuit {
    pub voltage: f64,
    pub current: f64,
    pub resistance: f64,
}

/// No resistor lets a current of 0 through, unless there is no voltage either. Then any does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DividedByZero;

impl Quantity {
    pub const ALL: [Self; 3] = [Self::Voltage, Self::Current, Self::Resistance];

    pub const fn name(self) -> Both<&'static str> {
        match self {
            Self::Voltage => Both { english: "Voltage", portuguese: "Tensão" },
            Self::Current => Both { english: "Current", portuguese: "Corrente" },
            Self::Resistance => Both { english: "Resistance", portuguese: "Resistência" },
        }
    }

    pub const fn unit(self) -> &'static str {
        match self {
            Self::Voltage => "V",
            Self::Current => "A",
            Self::Resistance => "Ω",
        }
    }

    /// For the file, and for nothing else.
    pub const fn letter(self) -> &'static str {
        match self {
            Self::Voltage => "V",
            Self::Current => "I",
            Self::Resistance => "R",
        }
    }
}

impl Circuit {
    /// From two that are not the same. A voltage of 0 is a voltage like any other.
    pub fn from_two(one: (Quantity, f64), other: (Quantity, f64)) -> Result<Self, DividedByZero> {
        let of = |quantity| [one, other].into_iter().find(|(of, _)| *of == quantity).map(|(_, value)| value);
        let over = |a: f64, b: f64| if b == 0.0 { Err(DividedByZero) } else { Ok(tidy(a / b)) };
        let (voltage, current, resistance) =
            (of(Quantity::Voltage), of(Quantity::Current), of(Quantity::Resistance).unwrap_or(0.0));
        Ok(match (voltage, current) {
            (Some(voltage), Some(current)) => Self { voltage, current, resistance: over(voltage, current)? },
            (Some(voltage), None) => Self { voltage, current: over(voltage, resistance)?, resistance },
            (None, current) => {
                let current = current.unwrap_or(0.0);
                Self { voltage: tidy(current * resistance), current, resistance }
            }
        })
    }

    pub const fn of(&self, quantity: Quantity) -> f64 {
        match quantity {
            Quantity::Voltage => self.voltage,
            Quantity::Current => self.current,
            Quantity::Resistance => self.resistance,
        }
    }

    /// In watts.
    pub fn power(&self) -> f64 {
        tidy(self.voltage * self.current)
    }
}
