// SPDX-License-Identifier: GPL-3.0-only

/// What an app did that the chip does not let it do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// It read or wrote what is not its own, at this address when the chip knows it.
    Memory(Option<u32>),
    /// It went on where it has no code.
    Code,
    /// Its stack has no room for what an interrupt puts there. It was full, or it was not where it should be.
    Stack,
    /// Something that is no instruction, or one that it may not use, such as a stop for a debugger.
    Instruction,
}

/// The bits of the Configurable Fault Status Register, from the ARMv7-M Architecture Reference Manual, B3.2.15.
mod status {
    pub const FETCHED_FROM_NOWHERE: u32 = 1 << 0 | 1 << 8;
    pub const TOUCHED: u32 = 1 << 1 | 1 << 9 | 1 << 10;
    pub const NO_STACK: u32 = 1 << 3 | 1 << 4 | 1 << 5 | 1 << 11 | 1 << 12 | 1 << 13;
    pub const HAS_MEMORY_ADDRESS: u32 = 1 << 7;
    pub const HAS_BUS_ADDRESS: u32 = 1 << 15;
}

impl Fault {
    /// `memory` and `bus` are the addresses that the chip keeps next to the status.
    pub const fn from_status(status: u32, memory: u32, bus: u32) -> Self {
        // An interrupt that finds no stack comes on top of what the app did just before, and is all that is left to see.
        if status & status::NO_STACK != 0 {
            Self::Stack
        } else if status & status::FETCHED_FROM_NOWHERE != 0 {
            Self::Code
        } else if status & status::TOUCHED != 0 {
            Self::Memory(if status & status::HAS_MEMORY_ADDRESS != 0 {
                Some(memory)
            } else if status & status::HAS_BUS_ADDRESS != 0 {
                Some(bus)
            } else {
                None
            })
        } else {
            Self::Instruction
        }
    }
}
