// SPDX-License-Identifier: GPL-3.0-only

use crate::{Amount, Id, Message, Number, Word};

/// One value that a message has in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Signal {
    pub name: Word,
    pub id: Id,
    pub bits: Bits,
    pub is_signed: bool,
    /// The number in the message times this, and then the offset, is the value.
    pub factor: Number,
    pub offset: Number,
    /// It may have none.
    pub unit: Word,
    /// Where the value should be. As in a `.dbc` file, it can be anywhere when `least` is not below `most`.
    pub least: Number,
    pub most: Number,
}

/// Which bits of the message. Bit 0 is the lowest of the first byte, 7 is its highest, and 8 is the lowest of the next
/// one, in both orders.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bits {
    start: u8,
    length: u8,
    order: Order,
}

/// Which end of the number `start` is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// Little-endian, or Intel: the lowest bit. It goes up from there.
    Little,
    /// Big-endian, or Motorola: the highest bit. It goes down to the lowest of its byte, and on at the highest of the
    /// next one.
    Big,
}

/// Where a value is, seen from where it should be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Within,
    Under,
    Over,
}

impl Bits {
    /// How many a message has at most.
    pub const MOST: u8 = 64;

    /// None when a message does not have such a start, or a number not so many bits. Both together can still go past
    /// the end: see [`Bits::fits`].
    pub const fn new(start: u8, length: u8, order: Order) -> Option<Self> {
        let is_right = start < Self::MOST && length >= 1 && length <= Self::MOST;
        if is_right { Some(Self { start, length, order }) } else { None }
    }

    pub const fn start(self) -> u8 {
        self.start
    }

    pub const fn length(self) -> u8 {
        self.length
    }

    pub const fn order(self) -> Order {
        self.order
    }

    /// Whether a message of this many bytes has all of them.
    pub const fn fits(self, bytes: usize) -> bool {
        (self.before() + self.length) as usize <= 8 * bytes
    }

    /// How many bits come before the first one, counted in the direction in which the number goes on.
    const fn before(self) -> u8 {
        match self.order {
            Order::Little => self.start,
            Order::Big => self.start / 8 * 8 + 7 - self.start % 8,
        }
    }

    /// The number that they make, or none when the message is too short for it.
    fn take(self, message: &Message) -> Option<u64> {
        let message = message.bytes();
        if !self.fits(message.len()) {
            return None;
        }
        let mut bytes = [0; Message::LONGEST];
        bytes[..message.len()].copy_from_slice(message);
        let number = match self.order {
            Order::Little => u64::from_le_bytes(bytes) >> self.before(),
            Order::Big => u64::from_be_bytes(bytes) >> (Self::MOST - self.before() - self.length),
        };
        Some(number & (u64::MAX >> (Self::MOST - self.length)))
    }
}

impl Signal {
    /// The number in this message, or none when it is another message or too short for the signal.
    pub fn raw(&self, message: &Message) -> Option<u64> {
        if message.id == self.id { self.bits.take(message) } else { None }
    }

    /// What such a number says.
    pub fn amount(&self, raw: u64) -> Amount {
        let is_negative = self.is_signed && raw >> (self.bits.length - 1) == 1;
        let whole = i128::from(raw) - if is_negative { 1 << self.bits.length } else { 0 };
        Amount::new(whole, self.factor, self.offset)
    }

    pub fn read(&self, message: &Message) -> Option<Amount> {
        self.raw(message).map(|raw| self.amount(raw))
    }

    pub fn has_range(&self) -> bool {
        Amount::from(self.least) < Amount::from(self.most)
    }

    pub fn side(&self, amount: Amount) -> Side {
        match self.has_range() {
            true if amount < self.least.into() => Side::Under,
            true if amount > self.most.into() => Side::Over,
            _ => Side::Within,
        }
    }
}
