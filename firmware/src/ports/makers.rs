// SPDX-License-Identifier: GPL-3.0-only

//! The key that the lists of the makers of remotes are encrypted with, in the place where upstream has it too. Nobody can
//! read it, and what it opens stays in the memory of the firmware for as long as one signal or one command takes.

use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app_air::{Opens, Vault};
use oxiflipper_ports::codes;

use crate::{
    second_core::Fault,
    secrets::{Block, Cipher, Direction, Slot},
    shared::Shared,
};

/// The second core is off for a moment when the device starts and when Bluetooth changes its role.
const ON_WITHIN: Duration = Duration::from_secs(2);
const LOOK_EVERY: Duration = Duration::from_millis(20);

pub struct MakersKey(pub &'static Shared);

impl Vault for MakersKey {
    type Opened<'v> = BlockByBlock;

    async fn open(&self) -> Option<BlockByBlock> {
        BlockByBlock::open(self.0, Direction::Decrypt).await
    }
}

/// The chip mixes each block with the one before it, and the lists begin anew where they want. So that is taken out again.
///
/// The key is in the chip until this is dropped, and nobody else can use a key meanwhile.
pub struct BlockByBlock {
    cipher: Cipher<'static>,
    before: Block,
}

impl BlockByBlock {
    /// None when the device has no such key, or does not give it.
    async fn open(shared: &'static Shared, direction: Direction) -> Option<Self> {
        let slot = Slot::new(1)?;
        let end = Instant::now() + ON_WITHIN;
        loop {
            match shared.secrets.open(&shared.second_core, slot, direction, &[0; 16]).await {
                Ok(cipher) => return Some(Self { cipher, before: [0; 16] }),
                Err(Fault::Off) if Instant::now() < end => Timer::after(LOOK_EVERY).await,
                Err(fault) => {
                    defmt::warn!("the keys of the makers are out of reach: {}", fault);
                    return None;
                }
            }
        }
    }

    fn go_on(&mut self, block: Block) -> Block {
        let mut blocks = [block];
        self.cipher.go_on(&mut blocks);
        let [block] = blocks;
        block
    }
}

impl Opens for BlockByBlock {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        let block = bytes(block);
        let plain = mixed(self.go_on(block), self.before);
        self.before = block;
        words(plain)
    }
}

/// The key for a command, which only reads such files or only makes them: the chip has the key in another form for each.
pub enum Makers {
    /// None when the device has no key. A file that is not encrypted can be read without one.
    Reads(Option<BlockByBlock>),
    Makes(BlockByBlock),
}

impl Makers {
    pub async fn to_read(shared: &'static Shared) -> Self {
        Self::Reads(BlockByBlock::open(shared, Direction::Decrypt).await)
    }

    pub async fn to_make(shared: &'static Shared) -> Option<Self> {
        BlockByBlock::open(shared, Direction::Encrypt).await.map(Self::Makes)
    }
}

impl codes::Cipher for Makers {
    /// What comes out without a key is no secret, and the file is refused for that.
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        match self {
            Self::Reads(Some(cipher)) => cipher.decrypt(block),
            Self::Reads(None) | Self::Makes(_) => block,
        }
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        match self {
            Self::Makes(cipher) => {
                let closed = cipher.go_on(mixed(bytes(block), cipher.before));
                cipher.before = closed;
                words(closed)
            }
            // Nothing that only reads asks for this.
            Self::Reads(_) => [0; 4],
        }
    }
}

fn bytes(words: [u32; 4]) -> Block {
    let mut bytes: Block = [0; 16];
    bytes.as_chunks_mut().0.iter_mut().zip(words).for_each(|(bytes, word)| *bytes = word.to_be_bytes());
    bytes
}

fn words(bytes: Block) -> [u32; 4] {
    let (chunks, _) = bytes.as_chunks();
    core::array::from_fn(|at| u32::from_be_bytes(chunks[at]))
}

fn mixed(block: Block, before: Block) -> Block {
    core::array::from_fn(|at| block[at] ^ before[at])
}
