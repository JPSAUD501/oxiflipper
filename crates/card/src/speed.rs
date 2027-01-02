// SPDX-License-Identifier: GPL-3.0-only

//! How fast a card is, measured as upstream does, so that the numbers can be compared: a file of 16 KB, written and then
//! read in pieces of one size.

use oxiflipper_storage::{Act, Blocks, Error, File, Volume, is_draft};

/// Not the name that upstream has, because a file with that one may be the person's.
pub const NAME: &str = ".oxiflip-speed.part";
const _: () = assert!(is_draft(NAME));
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

pub fn measure<B: Blocks>(
    card: &mut Volume<B>,
    is_left: &mut bool,
    piece: &mut Piece,
    now: &dyn Fn() -> u32,
    each: &mut dyn FnMut(Speed),
) -> Result<(), Error> {
    for size in SIZES {
        let piece = &mut piece[..size];
        let mut file = File::NONE;
        for is_write in [true, false] {
            let start = now();
            if is_write {
                *is_left = true;
                card.act(Act::Save(NAME))?;
            } else {
                card.act(Act::Open(NAME, &mut file))?;
            }
            for at in (0..LENGTH).step_by(size) {
                if is_write {
                    piece.fill(at as u8);
                    card.act(Act::SaveBytes(piece))?;
                } else {
                    card.act(Act::Read(&mut file, at.into(), piece, &mut 0))?;
                }
            }
            if is_write {
                card.act(Act::SaveFinish)?;
            }
            // In steps of four microseconds it all fits in 32 bits.
            let bytes_per_second = LENGTH * 250_000 / (now().wrapping_sub(start) / 4).max(1);
            each(Speed { size, is_write, bytes_per_second });
        }
    }
    card.act(Act::Delete(NAME))?;
    *is_left = false;
    Ok(())
}
