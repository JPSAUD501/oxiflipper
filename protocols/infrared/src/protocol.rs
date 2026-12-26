// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Carrier;
use oxiflipper_stays::Stays;

/// A protocol, or a variant of one that has other sizes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Protocol {
    Nec,
    NecExt,
    Nec42,
    Nec42Ext,
    Samsung32,
    Rc6,
    Rc5,
    Rc5X,
    Sirc,
    Sirc15,
    Sirc20,
    Kaseikyo,
    Rca,
    Pioneer,
}

/// What a key of a remote says.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Message {
    protocol: Protocol,
    address: u32,
    command: u32,
}

struct Facts {
    name: &'static str,
    address_bits: u32,
    command_bits: u32,
    frequency: u32,
    least_sends: u32,
}

impl Protocol {
    pub const ALL: [Self; 14] = [
        Self::Nec,
        Self::NecExt,
        Self::Nec42,
        Self::Nec42Ext,
        Self::Samsung32,
        Self::Rc6,
        Self::Rc5,
        Self::Rc5X,
        Self::Sirc,
        Self::Sirc15,
        Self::Sirc20,
        Self::Kaseikyo,
        Self::Rca,
        Self::Pioneer,
    ];

    const fn facts(self) -> Facts {
        let (name, address_bits, command_bits, frequency, least_sends) = match self {
            Self::Nec => ("NEC", 8, 8, 38_000, 1),
            Self::NecExt => ("NECext", 16, 16, 38_000, 1),
            Self::Nec42 => ("NEC42", 13, 8, 38_000, 1),
            Self::Nec42Ext => ("NEC42ext", 26, 16, 38_000, 1),
            Self::Samsung32 => ("Samsung32", 8, 8, 38_000, 1),
            Self::Rc6 => ("RC6", 8, 8, 36_000, 1),
            Self::Rc5 => ("RC5", 5, 6, 36_000, 1),
            // Its commands start at 64: the highest bit is what tells it from RC5. Upstream hears and saves them without
            // that bit, so one from a file may not have it, and is sent as if it had.
            Self::Rc5X => ("RC5X", 5, 7, 36_000, 1),
            Self::Sirc => ("SIRC", 5, 7, 40_000, 3),
            Self::Sirc15 => ("SIRC15", 8, 7, 40_000, 3),
            Self::Sirc20 => ("SIRC20", 13, 7, 40_000, 3),
            Self::Kaseikyo => ("Kaseikyo", 26, 10, 38_000, 1),
            Self::Rca => ("RCA", 4, 8, 38_000, 1),
            Self::Pioneer => ("Pioneer", 8, 8, 40_000, 2),
        };
        Facts { name, address_bits, command_bits, frequency, least_sends }
    }

    /// The name it has in files and on the screen.
    pub const fn name(self) -> &'static str {
        self.facts().name
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|protocol| protocol.name() == name)
    }

    pub const fn address_bits(self) -> u32 {
        self.facts().address_bits
    }

    pub const fn command_bits(self) -> u32 {
        self.facts().command_bits
    }

    pub const fn carrier(self) -> Carrier {
        Carrier { frequency: self.facts().frequency, duty: 330_000 }
    }

    /// How often a code goes out even if the key was only touched. Some devices only believe the second or the third.
    pub const fn least_sends(self) -> u32 {
        self.facts().least_sends
    }
}

impl Message {
    /// None when one of the numbers has more bits than the protocol.
    pub fn new(protocol: Protocol, address: u32, command: u32) -> Option<Self> {
        let fits = address >> protocol.address_bits() == 0 && command >> protocol.command_bits() == 0;
        fits.then_some(Self { protocol, address, command })
    }

    pub const fn protocol(&self) -> Protocol {
        self.protocol
    }

    pub const fn address(&self) -> u32 {
        self.address
    }

    pub const fn command(&self) -> u32 {
        self.command
    }
}
