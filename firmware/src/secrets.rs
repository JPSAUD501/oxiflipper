// SPDX-License-Identifier: GPL-3.0-only

//! AES with the keys that nobody can read. The second core puts one into AES1 when it is asked, and this uses it there.
//! Nothing here writes a key: a slot is written once in the life of the device. See docs/architecture/hardware.md.

use embassy_stm32::{
    Peri,
    pac::{
        self,
        aes::vals::{Chmod, Datatype, Keysize, Mode},
    },
    peripherals::AES1,
    rcc,
};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    mutex::{Mutex, MutexGuard},
};
use oxiflipper_second_core::system::System;

use crate::second_core::{Fault, SecondCore};

pub type Block = [u8; 16];

/// One of the places for a key, which hold 32 bytes each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, defmt::Format)]
pub struct Slot(u8);

#[derive(Clone, Copy, PartialEq, Eq, Debug, defmt::Format)]
pub enum Direction {
    Encrypt,
    Decrypt,
}

pub struct Secrets(Mutex<CriticalSectionRawMutex, Aes>);

struct Aes {
    part: Peri<'static, AES1>,
    /// The key of this one may still be there.
    loaded: Option<Slot>,
}

impl Slot {
    pub const fn new(number: u8) -> Option<Self> {
        if matches!(number, 1..=100) { Some(Self(number)) } else { None }
    }
}

impl Secrets {
    pub const fn new(part: Peri<'static, AES1>) -> Self {
        Self(Mutex::new(Aes { part, loaded: None }))
    }

    /// With a key of 256 bits, and each block mixed with the one before (CBC). It is [`Fault::Refused`] when the slot is
    /// empty.
    pub async fn open<'s>(
        &'s self,
        core: &'s SecondCore,
        slot: Slot,
        direction: Direction,
        start: &Block,
    ) -> Result<Cipher<'s>, Fault> {
        let mut aes = self.0.lock().await;
        aes.empty(core).await?;
        rcc::enable_and_reset::<AES1>();
        let mut cipher = Cipher { aes, core };
        pac::AES1.cr().write(|w| {
            // Each word is a number that begins with its first byte, as in the standard.
            w.set_datatype(Datatype::None);
            w.set_keysize(Keysize::Bits256);
            w.set_chmod(Chmod::Cbc);
        });
        for (at, word) in words(start).enumerate() {
            pac::AES1.ivr(3 - at).write_value(word);
        }
        cipher.aes.loaded = Some(slot);
        core.line().await.ask(System::LoadKey(slot.0)).await?;
        if direction == Direction::Decrypt {
            // The last keys of the rounds come first, and the chip makes them from the one that it has.
            pac::AES1.cr().modify(|w| w.set_mode(Mode::KeyDerivation));
            pac::AES1.cr().modify(|w| w.set_en(true));
            finish();
            pac::AES1.cr().modify(|w| w.set_en(false));
        }
        pac::AES1
            .cr()
            .modify(|w| w.set_mode(if direction == Direction::Encrypt { Mode::Encryption } else { Mode::Decryption }));
        pac::AES1.cr().modify(|w| w.set_en(true));
        Ok(cipher)
    }

    /// Whether there is a key. It is the only way to know, because no slot can be read.
    pub async fn has_key(&self, core: &SecondCore, slot: Slot) -> Result<bool, Fault> {
        match self.open(core, slot, Direction::Encrypt, &[0; 16]).await {
            Ok(cipher) => cipher.close().await.map(|()| true),
            Err(Fault::Refused(_)) => Ok(false),
            Err(fault) => Err(fault),
        }
    }
}

impl Aes {
    /// Whoever used a key before may have been dropped with it inside.
    async fn empty(&mut self, core: &SecondCore) -> Result<(), Fault> {
        if let Some(slot) = self.loaded {
            match core.line().await.ask(System::UnloadKey(slot.0)).await {
                // It has none when it started over since, or when loading was refused.
                Ok(()) | Err(Fault::Refused(_) | Fault::Off) => self.loaded = None,
                Err(fault) => return Err(fault),
            }
        }
        Ok(())
    }
}

/// AES1 with a key in it. The key leaves with [`Cipher::close`], or before the next one comes.
pub struct Cipher<'s> {
    aes: MutexGuard<'s, CriticalSectionRawMutex, Aes>,
    core: &'s SecondCore,
}

impl Cipher<'_> {
    /// The blocks that follow the ones before.
    pub fn go_on(&mut self, blocks: &mut [Block]) {
        for block in blocks {
            for word in words(block) {
                pac::AES1.dinr().write_value(word);
            }
            finish();
            for bytes in block.as_chunks_mut::<4>().0 {
                *bytes = pac::AES1.doutr().read().to_be_bytes();
            }
        }
    }

    pub async fn close(mut self) -> Result<(), Fault> {
        let core = self.core;
        self.aes.empty(core).await
    }
}

impl Drop for Cipher<'_> {
    fn drop(&mut self) {
        // Nothing of what was worked on stays there.
        crate::turns::reset(&mut self.aes.part);
    }
}

fn words(block: &Block) -> impl Iterator<Item = u32> {
    block.as_chunks::<4>().0.iter().map(|bytes| u32::from_be_bytes(*bytes))
}

/// It takes a few hundred beats at the most.
fn finish() {
    while !pac::AES1.sr().read().ccf() {}
    pac::AES1.cr().modify(|w| w.set_ccfc(true));
}
