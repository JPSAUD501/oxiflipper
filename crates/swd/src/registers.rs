// SPDX-License-Identifier: GPL-3.0-only

//! What the registers of the debug port and of the access ports say.

/// Where the registers of the debug port are. The one at 4 is another one for each bank that [`debug::SELECT`] has.
///
/// [`debug::SELECT`]: SELECT
pub mod debug {
    /// To read: [`DebugId`](crate::DebugId).
    pub const ID: u8 = 0x0;
    /// To write: clears what went wrong, or stops the access port.
    pub const ABORT: u8 = 0x0;
    /// Bank 0, [`Control`](crate::Control).
    pub const CONTROL: u8 = 0x4;
    /// How the wire is used.
    pub const WIRE_CONTROL_BANK: u8 = 1;
    /// [`TargetId`](crate::TargetId), from version 2 on.
    pub const TARGET_ID_BANK: u8 = 2;
    /// Which version of the wire's protocol, and which of several chips on it, from version 2 on.
    pub const WIRE_ID_BANK: u8 = 3;
    /// Bit 0 is low when something happened, from version 2 on.
    pub const EVENTS_BANK: u8 = 4;
    /// To write: the access port in the top 8 bits, its bank in bits 4 to 7, and the bank of the debug port below.
    pub const SELECT: u8 = 0x8;
    /// To read: what the read before this one gave.
    pub const BUFFER: u8 = 0xC;

    /// Clears a wrong comparison, an error, a word with the wrong parity, and one that came too early.
    pub const CLEAR: u32 = 0x1E;
    /// Stops the access port, when it does not come to an end.
    pub const STOP: u32 = 0x01;
}

/// Where the registers of an access port to memory are.
pub mod access {
    /// How wide a word is, and whether the address goes on by itself.
    pub const CONTROL: u8 = 0x00;
    pub const ADDRESS: u8 = 0x04;
    /// A read of it reads the memory there, and a write writes it.
    pub const DATA: u8 = 0x0C;
    /// [`PortBase`](crate::PortBase).
    pub const BASE: u8 = 0xF8;
    /// [`PortId`](crate::PortId).
    pub const ID: u8 = 0xFC;

    /// Words of 32 bits, as the debugger and with every right.
    pub const WORDS: u32 = 0x2300_0002;
    /// The same, and each word takes the address to the next one.
    pub const WORDS_IN_A_ROW: u32 = 0x2300_0012;
    /// The address goes on by itself only in its lower 10 bits, so this many bytes are the most in a row.
    pub const ROW: u32 = 1 << 10;
}

/// Who made something, as JEDEC numbers them: 7 bits of a number, and above them how many lists came before it.
/// [`maker`](crate::maker) has the names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Designer(pub u16);

impl Designer {
    pub const ARM: Self = Self(0x23B);

    const fn new(bits: u32) -> Self {
        Self((bits & 0x7FF) as u16)
    }
}

/// The first word that a chip gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DebugId(pub u32);

impl DebugId {
    /// Nobody gives one of only zeros or ones. That is a line that is held, or one that nobody holds.
    pub const fn is_real(self) -> bool {
        self.0 != 0 && self.0 != !0
    }

    pub const fn revision(self) -> u8 {
        (self.0 >> 28) as u8
    }

    pub const fn part(self) -> u8 {
        (self.0 >> 20) as u8
    }

    /// The version of the debug port. From 2 on there is a [`TargetId`].
    pub const fn version(self) -> u8 {
        (self.0 >> 12) as u8 & 0x0F
    }

    pub const fn designer(self) -> Designer {
        Designer::new(self.0 >> 1)
    }
}

/// Which chip it is, and not only which debug port.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TargetId(pub u32);

impl TargetId {
    pub const fn revision(self) -> u8 {
        (self.0 >> 28) as u8
    }

    pub const fn part(self) -> u16 {
        (self.0 >> 12) as u16
    }

    pub const fn designer(self) -> Designer {
        Designer::new(self.0 >> 1)
    }
}

/// Whether the parts of the chip that answer a debugger have power, and what went wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Control(pub u32);

impl Control {
    /// Asks for the power of the debugging parts and of the whole chip.
    pub const POWER: u32 = 1 << 30 | 1 << 28;

    pub const fn has_debug_power(self) -> bool {
        self.0 >> 29 & 1 == 1
    }

    pub const fn has_system_power(self) -> bool {
        self.0 >> 31 == 1
    }

    /// An access went wrong, and nothing is taken until that is cleared.
    pub const fn has_error(self) -> bool {
        self.0 & (1 << 7 | 1 << 5) != 0
    }
}

/// What an access port is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PortId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PortClass {
    Undefined,
    Com,
    Memory,
    Other(u8),
}

/// The bus behind it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PortKind {
    /// JTAG, or a line to talk to the chip when its class is [`PortClass::Com`].
    JtagOrCom,
    Ahb3,
    Apb2Or3,
    Axi3Or4,
    Ahb5,
    Apb4Or5,
    Axi5,
    /// With the protection that ARMv8-M has.
    Ahb5Protected,
    Other(u8),
}

impl PortId {
    /// A number that no access port has gives 0.
    pub const fn is_real(self) -> bool {
        self.0 != 0
    }

    pub const fn revision(self) -> u8 {
        (self.0 >> 28) as u8
    }

    pub const fn designer(self) -> Designer {
        Designer::new(self.0 >> 17)
    }

    pub const fn class(self) -> PortClass {
        match self.0 >> 13 & 0x0F {
            0 => PortClass::Undefined,
            1 => PortClass::Com,
            8 => PortClass::Memory,
            other => PortClass::Other(other as u8),
        }
    }

    pub const fn variant(self) -> u8 {
        (self.0 >> 4) as u8 & 0x0F
    }

    pub const fn kind(self) -> PortKind {
        match self.0 & 0x0F {
            0 => PortKind::JtagOrCom,
            1 => PortKind::Ahb3,
            2 => PortKind::Apb2Or3,
            4 => PortKind::Axi3Or4,
            5 => PortKind::Ahb5,
            6 => PortKind::Apb4Or5,
            7 => PortKind::Axi5,
            8 => PortKind::Ahb5Protected,
            other => PortKind::Other(other as u8),
        }
    }
}

/// Where the list of what is behind an access port begins.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PortBase(pub u32);

impl PortBase {
    /// For [`rom`](crate::rom). There is none when the port says so.
    pub const fn address(self) -> Option<u32> {
        // All ones is how the first ones said it, and later ones have a bit for it, with another that says so.
        if self.0 == !0 || self.0 & 3 == 2 { None } else { Some(self.0 & !0xFFF) }
    }
}
