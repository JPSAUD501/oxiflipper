// SPDX-License-Identifier: GPL-3.0-only

//! The same for the package of an app, which is read by a job that has no stack of its own.

use core::future::Future;

use embassy_futures::{join::join, yield_now};
use oxiflipper_hash::Sha256;

use crate::load::{AT_ONCE, PIECE};

/// Where the file comes from. This is all that loading asks of a card.
pub trait Bytes {
    /// Why there are no bytes, such as a card that was pulled out.
    type Error;

    /// Writes the bytes that come next at the start of `into`, and says how many. The file is over when it is none.
    fn read(&mut self, into: &mut [u8]) -> impl Future<Output = Result<usize, Self::Error>>;
}

/// Why there are not as many bytes as were asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unfilled<E> {
    /// The file ends too early.
    Cut,
    Unread(E),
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
async fn add(hash: &mut Sha256, bytes: &[u8]) {
    for piece in bytes.chunks(PIECE) {
        hash.update(piece);
        yield_now().await;
    }
}
