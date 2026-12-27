// SPDX-License-Identifier: GPL-3.0-only

//! How fast a card is, measured as upstream does, so that the numbers can be compared: a file of 16 KB, written and then
//! read in pieces of one size.

use oxiflipper_storage::{Blocks, Error, Storage};

/// The first is the one of upstream. What has it may be the person's, and stays: then the next one is taken.
const NAMES: [&str; 4] = ["rwfiletest.bin", "rwfiletest2.bin", "rwfiletest3.bin", "rwfiletest4.bin"];
const LENGTH: u32 = 16 * 1024;

/// The sizes of the pieces, in bytes.
pub const SIZES: [usize; 6] = [1, 8, 32, 256, 512, 1024];

/// Room for the largest piece.
pub type Piece = [u8; SIZES[SIZES.len() - 1]];

/// One measurement of the twelve: each size is written first, and then read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speed {
    pub size: usize,
    pub is_write: bool,
    pub bytes_per_second: u32,
}

pub async fn measure<B: Blocks>(
    storage: &mut Storage<B>,
    left: &mut Option<&'static str>,
    piece: &mut Piece,
    now: &dyn Fn() -> u32,
    each: &mut dyn FnMut(Speed),
) -> Result<(), Error> {
    if let Some(name) = *left {
        match storage.delete(name).await {
            Ok(()) | Err(Error::NotFound) => *left = None,
            Err(error) => return Err(error),
        }
    }
    let name = free_name(storage).await?;
    for size in SIZES {
        let mut tell = |is_write, micros: u32| {
            let bytes_per_second = u64::from(LENGTH) * 1_000_000 / u64::from(micros.max(1));
            each(Speed { size, is_write, bytes_per_second: bytes_per_second.try_into().unwrap_or(u32::MAX) });
        };
        let start = now();
        *left = Some(name);
        let mut save = storage.save(name).await?;
        for at in (0..LENGTH).step_by(size) {
            piece[..size].fill(at as u8);
            save.write(&piece[..size]).await?;
        }
        save.finish().await?;
        tell(true, now().wrapping_sub(start));

        let start = now();
        let mut file = storage.open(name).await?;
        for at in (0..LENGTH).step_by(size) {
            storage.read(&mut file, at.into(), &mut piece[..size]).await?;
        }
        tell(false, now().wrapping_sub(start));
    }
    storage.delete(name).await?;
    *left = None;
    Ok(())
}

async fn free_name<B: Blocks>(storage: &mut Storage<B>) -> Result<&'static str, Error> {
    for name in NAMES {
        match storage.stat(name).await {
            Ok(_) => {}
            Err(Error::NotFound) => return Ok(name),
            Err(error) => return Err(error),
        }
    }
    Err(Error::Exists)
}
