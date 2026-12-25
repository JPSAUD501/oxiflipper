// SPDX-License-Identifier: GPL-3.0-only

/// What the pins do for some pulses of the clock, from 1 to 64 of them.
///
/// In each one the clock falls, the lines take their value, half a pulse goes by, what is heard is read, and the clock
/// rises. The chip reads the lines as it rises. Between pulses the clock stays high and the lines stay as they are. The
/// first bit is the lowest one, also of what is heard, which has no bit above those that were asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pulses {
    /// The data line of SWD, which is TMS of JTAG, follows these bits. TDI stays, and what is heard is 0.
    Drive { bits: u64, count: u8 },
    /// The data line of SWD is let go, and is what is heard.
    Listen { count: u8 },
    /// TMS stays at one level, TDI follows these bits, and TDO is what is heard.
    Shift { tms: bool, tdi: u64, count: u8 },
}

/// What a state wants next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next<T> {
    /// These, and then `next` with what was heard.
    Pulses(Pulses),
    Done(T),
}

/// Whether there is an odd number of ones, which is the bit that SWD puts after a word.
pub(crate) const fn is_odd(value: u32) -> bool {
    value.count_ones() % 2 == 1
}
