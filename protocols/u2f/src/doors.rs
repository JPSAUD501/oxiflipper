// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Debug;

use crate::File;

/// The SD card.
pub trait Card {
    type Fault: Debug;

    /// Reads a file from its start and says how long it is, which can be more than there was room for. None when there
    /// is no such file.
    fn read(&mut self, file: File, into: &mut [u8]) -> impl Future<Output = Result<Option<usize>, Self::Fault>>;

    /// Writes a file whole, with its folders. Whenever the power goes, the card has the old file or the new one, and
    /// when this returns it has the new one. The counter depends on both.
    fn save(&mut self, file: File, text: &[u8]) -> impl Future<Output = Result<(), Self::Fault>>;

    /// Gives a file a name that no other has, so that it is out of the way and not lost. It may not be there.
    fn set_aside(&mut self, file: File) -> impl Future<Output = Result<(), Self::Fault>>;
}

/// What the chip does for a key.
pub trait Chip {
    /// Fills this with random numbers that nobody can guess.
    fn random(&mut self, into: &mut [u8]) -> impl Future<Output = Result<(), ChipFault>>;

    /// AES-256 in CBC mode, in the usual order of bytes, with a key that never leaves the chip. The data is whole blocks
    /// of 16 bytes. A slot that is empty is [`ChipFault::NoKey`]: filling it is for the person to decide, since a slot is
    /// written once in the life of the device.
    fn encrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> impl Future<Output = Result<(), ChipFault>>;

    /// The way back from [`encrypt`](Self::encrypt).
    fn decrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> impl Future<Output = Result<(), ChipFault>>;

    /// The point of P-256 that belongs to a private key: x and then y, each with the largest byte first.
    ///
    /// This and [`sign`](Self::sign) take as long for one key as for another, or what they take gives the key away. The
    /// accelerator of the STM32WB55 does not: its times "depend on the number of 1s" in the key (RM0434, table 152).
    fn public_key(&mut self, private: &[u8; 32]) -> impl Future<Output = Result<[u8; 64], ChipFault>>;

    /// An ECDSA signature with P-256: r and then s. `number` is the secret number k. None when it is one of the few that
    /// cannot sign this, and another one comes.
    fn sign(
        &mut self,
        private: &[u8; 32],
        digest: &[u8; 32],
        number: &[u8; 32],
    ) -> impl Future<Output = Result<Option<[u8; 64]>, ChipFault>>;
}

/// The places for keys inside the chip that the files use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    /// The same in every Flipper, written at the factory. Only the certificate that upstream ships uses it.
    Factory,
    /// This device's own, made at random the first time it is needed.
    Own,
}

impl Slot {
    /// Counted from 1, as ST does.
    pub const fn number(self) -> u8 {
        match self {
            Self::Factory => 2,
            Self::Own => 11,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChipFault {
    /// There is no key in this slot.
    NoKey(Slot),
    /// The hardware gave an error.
    Failed,
}
