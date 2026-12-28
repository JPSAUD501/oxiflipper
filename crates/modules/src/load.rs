// SPDX-License-Identifier: GPL-3.0-only

use core::future::Future;

use embassy_futures::{join::join, yield_now};
use oxiflipper_hash::Sha256;

use crate::file::origin;
use crate::{HEADER, Listed, Manifest, Mover, NotAMove, Version};

/// How much is hashed before everything else gets a turn, in bytes. It is less than a third of a millisecond.
const PIECE: usize = 512;

/// How much is read at once, in bytes, while what came before is hashed.
const AT_ONCE: usize = 4096;

/// Where the file comes from. This is all that loading asks of a card.
pub trait Bytes {
    /// Why there are no bytes, such as a card that was pulled out.
    type Error;

    /// Writes the bytes that come next at the start of `into`, and says how many. The file is over when it is none.
    fn read(&mut self, into: &mut [u8]) -> impl Future<Output = Result<usize, Self::Error>>;
}

/// Why a module does not run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal<E> {
    /// This firmware was not made with a module of that name.
    Unknown,
    /// There is not enough memory for it beside what is open.
    NoRoom,
    /// The file is of another build of the firmware, whose version had this number.
    OtherBuild(Version),
    /// The file ends too early, as when it was not copied to its end.
    Cut,
    /// The file is not the one that this firmware was made with.
    Changed,
    /// The file could not be read.
    Unread(E),
}

/// Reads a module to where it will run. Every byte is right when this is `Ok`, and until then none of it may run.
/// It gives way after each 512 bytes, also when the file never makes it wait, and can be dropped there.
///
/// `into` has [`Listed::room`] bytes, and `base` is the address of the first of them.
pub async fn read<B: Bytes>(
    manifest: &Manifest,
    listed: &Listed,
    file: &mut B,
    into: &mut [u8],
    base: u32,
) -> Result<(), Refusal<B::Error>> {
    let (image, zeros) = into.split_at_mut_checked(listed.image as usize).ok_or(Refusal::NoRoom)?;
    let zeros = zeros.get_mut(..listed.zeros as usize).ok_or(Refusal::NoRoom)?;
    let mut hash = Sha256::new();

    let mut header = [0; HEADER];
    fill(file, &mut header, &mut hash).await?;
    match origin(&header) {
        None => return Err(Refusal::Changed),
        Some((other, version)) if other != manifest.build => return Err(Refusal::OtherBuild(version)),
        Some(_) => {}
    }

    fill(file, image, &mut hash).await?;
    let mut mover = Mover::new(base, |number| manifest.lent.get(number as usize).copied());
    let mut is_right = true;
    let mut left = listed.moves as usize;
    let mut piece = [0; 128];
    while left > 0 {
        let piece = &mut piece[..left.min(128)];
        fill(file, piece, &mut hash).await?;
        for word in piece.as_chunks().0 {
            // The hash would tell too. Reading on is what tells a changed file from one that is also cut.
            is_right &= mover.feed(u16::from_le_bytes(*word), image) != Err(NotAMove);
        }
        left -= piece.len();
    }
    let is_over = file.read(&mut [0]).await.map_err(Refusal::Unread)? == 0;
    if !(is_right && is_over && mover.is_done() && hash.finish() == listed.hash) {
        return Err(Refusal::Changed);
    }
    zeros.fill(0);
    Ok(())
}

/// Why there are not as many bytes as were asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unfilled<E> {
    /// The file ends too early.
    Cut,
    Unread(E),
}

impl<E> From<Unfilled<E>> for Refusal<E> {
    fn from(unfilled: Unfilled<E>) -> Self {
        match unfilled {
            Unfilled::Cut => Self::Cut,
            Unfilled::Unread(error) => Self::Unread(error),
        }
    }
}

/// Reads this many bytes, and adds them to the hash. What came is hashed while the next bytes come. It gives way after
/// each [`PIECE`].
pub async fn fill<B: Bytes>(file: &mut B, into: &mut [u8], hash: &mut Sha256) -> Result<(), Unfilled<B::Error>> {
    let (mut hashed, mut here) = (0, 0);
    while hashed < into.len() {
        let (before, next) = into.split_at_mut(here);
        let is_last = next.is_empty();
        let end = next.len().min(AT_ONCE);
        let more = async { if is_last { Ok(0) } else { file.read(&mut next[..end]).await } };
        let (count, ()) = join(more, add(hash, &before[hashed..])).await;
        let count = count.map_err(Unfilled::Unread)?;
        if count == 0 && !is_last {
            return Err(Unfilled::Cut);
        }
        (hashed, here) = (here, here + count);
    }
    Ok(())
}

/// It gives way after each [`PIECE`].
pub(crate) async fn add(hash: &mut Sha256, bytes: &[u8]) {
    for piece in bytes.chunks(PIECE) {
        hash.update(piece);
        yield_now().await;
    }
}
