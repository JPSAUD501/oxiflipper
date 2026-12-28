// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hash::sha256;
use oxiflipper_kit::{Block, Crypt, NoKey, SLOTS};
use oxiflipper_ports::{KeySlot, Keys, NoCipher, Random, Unkept};
use zeroize::{Zeroize, Zeroizing};

use crate::Allowed;

/// The keys inside the chip, for [`Device::use_slot`](oxiflipper_kit::Device::use_slot). The second core puts one where it is
/// used, so whoever asks waits for it.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Slots {
    /// The slot is one of [`SLOTS`]. After an error nobody looks at the blocks.
    async fn work(&mut self, _slot: u8, _crypt: Crypt, _start: &Block, _blocks: &mut [Block]) -> Result<(), NoKey> {
        Err(NoKey::Silent)
    }
}

impl Slots for Keys<'_> {
    async fn work(&mut self, slot: u8, crypt: Crypt, start: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        // Whoever asks looked already. The keys before these are not for apps, so no way leads to them.
        let slot = KeySlot::new(slot).filter(|slot| SLOTS.contains(&slot.number())).ok_or(NoKey::Empty)?;
        let done = match crypt {
            Crypt::Encrypt => self.encrypt(slot, start, blocks).await,
            Crypt::Decrypt => self.decrypt(slot, start, blocks).await,
        };
        done.map_err(|why| match why {
            NoCipher::NoKey => NoKey::Empty,
            NoCipher::Silent => NoKey::Silent,
        })
    }
}

/// 32 bytes that were made by chance on this device, and from which each app gets a key of its own. They never leave the
/// memory inside the device: not to the card, not to the log and not to whoever talks to the device. So this has no
/// `Debug`, and it is wiped when it is dropped.
pub struct Secret(Zeroizing<[u8; Self::LENGTH]>);

impl Secret {
    pub const LENGTH: usize = 32;

    /// None when there are not 32 of them. They are wiped where they were.
    pub fn take(bytes: &mut [u8]) -> Option<Self> {
        let secret = (&*bytes).try_into().ok().map(|secret| Self(Zeroizing::new(secret)));
        bytes.zeroize();
        secret
    }

    /// What [`Device::own_key`](oxiflipper_kit::Device::own_key) gives to this app. No app gets from its own key to the
    /// secret or to the key of another one.
    fn app_key(&self, app: &Allowed) -> [u8; 32] {
        sha256(&[b"app", &*self.0, app.first()])
    }

    /// A key for a list of what the person allowed that has to lie on the card. With a sum that takes this key, nobody
    /// who only has the card adds a line to it.
    pub fn list_key(&self) -> [u8; 32] {
        sha256(&[b"list", &*self.0])
    }
}

/// How the secret is kept now.
pub enum Kept {
    /// There is none.
    Nothing,
    /// It cannot be used now. When it is not written yet, a battery that comes out would take it along, with all that was
    /// locked meanwhile.
    Later,
    Safe(Secret),
}

/// The memory inside the device, as far as the secret goes.
pub trait Vault {
    fn look(&self) -> Kept;

    /// From now on this is the secret. It is written when there is time for it.
    fn keep(&self, secret: &[u8; Secret::LENGTH]) -> Result<(), Unkept>;
}

/// Why no secret was made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unmade {
    /// The chip gave no random numbers yet. There is no key then, and never one that somebody could guess.
    NoNumbers,
    NoRoom,
}

/// Makes the secret when there is none. One that is there stays, or every app would lose what it locked.
pub fn make_secret(vault: &impl Vault, random: &dyn Random) -> Result<(), Unmade> {
    if !matches!(vault.look(), Kept::Nothing) {
        return Ok(());
    }
    let mut fresh = Zeroizing::new([0; Secret::LENGTH]);
    random.fill(&mut *fresh).map_err(|_| Unmade::NoNumbers)?;
    vault.keep(&fresh).map_err(|_| Unmade::NoRoom)
}

/// Answers [`Device::own_key`](oxiflipper_kit::Device::own_key) for this app.
pub fn own_key(vault: &impl Vault, app: &Allowed) -> Result<[u8; 32], NoKey> {
    match vault.look() {
        Kept::Safe(secret) => Ok(secret.app_key(app)),
        Kept::Nothing | Kept::Later => Err(NoKey::Silent),
    }
}
