// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_hash::Sha256;

use crate::file::origin;
use crate::{HEADER, Listed, Manifest, Mover, NotAMove, Version};

/// How much is hashed before everything else gets a turn, in bytes. It is less than a third of a millisecond.
pub(crate) const PIECE: usize = 512;

/// How much is read at once, in bytes, while what came before is hashed.
pub(crate) const AT_ONCE: usize = 4096;

/// Something to do while a card is slow. Each call does a little of it, and says whether there is more.
pub type Beside<'b> = &'b mut dyn FnMut() -> bool;

/// Where a file comes from, for plain code that waits where it stands.
pub trait Source {
    /// Why there are no bytes, such as a card that was pulled out.
    type Error;

    /// Writes the bytes that come next at the start of `into`, and says how many. The file is over when it is none. It calls
    /// `beside` until that has no more to do, also when there is no room in `into`, and lets others have a turn after each
    /// call.
    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, Self::Error>;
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

/// For the log.
impl<E: fmt::Debug> fmt::Display for Refusal<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unknown => "this firmware has none of that name",
            Self::NoRoom => "there is no room for it",
            Self::OtherBuild([major, minor, patch]) => {
                return write!(f, "it is of another build, {major}.{minor}.{patch}");
            }
            Self::Cut => "its file ends too early",
            Self::Changed => "its file is another one",
            Self::Unread(why) => {
                f.write_str("its file cannot be read: ")?;
                return why.fmt(f);
            }
        })
    }
}

/// Reads a module to where it will run. Every byte is right when this is `Ok`, and until then none of it may run.
///
/// `into` has [`Listed::room`] bytes, and `base` is the address of the first of them.
pub fn read<S: Source + ?Sized>(
    manifest: &Manifest,
    listed: &Listed,
    file: &mut S,
    into: &mut [u8],
    base: u32,
) -> Result<(), Refusal<S::Error>> {
    let (image, zeros) = into.split_at_mut_checked(listed.image()).ok_or(Refusal::NoRoom)?;
    let zeros = zeros.get_mut(..listed.zeros()).ok_or(Refusal::NoRoom)?;
    let mut hash = Sha256::new();

    let mut header = [0; HEADER];
    fill(file, &mut header, &mut hash)?;
    match origin(&header) {
        None => return Err(Refusal::Changed),
        Some((other, version)) if other != manifest.build => return Err(Refusal::OtherBuild(version)),
        Some(_) => {}
    }

    fill(file, image, &mut hash)?;
    let mut mover = Mover::new(base, manifest.lent);
    let mut is_right = true;
    let mut left = listed.moves();
    let mut piece = [0; 128];
    while left > 0 {
        let piece = &mut piece[..left.min(128)];
        fill(file, piece, &mut hash)?;
        for word in piece.as_chunks().0 {
            // The hash would tell too. Reading on is what tells a changed file from one that is also cut.
            is_right &= mover.feed(u16::from_le_bytes(*word), image) != Err(NotAMove);
        }
        left -= piece.len();
    }
    let is_over = file.read(&mut [0], &mut || false).map_err(Refusal::Unread)? == 0;
    if !(is_right && is_over && mover.is_done() && listed.is(&hash.finish())) {
        return Err(Refusal::Changed);
    }
    zeros.fill(0);
    Ok(())
}

/// Reads this many bytes, and adds them to the hash. What came is hashed while the next bytes come.
pub(crate) fn fill<S: Source + ?Sized>(
    file: &mut S,
    into: &mut [u8],
    hash: &mut Sha256,
) -> Result<(), Refusal<S::Error>> {
    let (mut hashed, mut here) = (0, 0);
    while hashed < into.len() {
        let (before, next) = into.split_at_mut(here);
        let end = next.len().min(AT_ONCE);
        let count = file.read(&mut next[..end], &mut adds(hash, &before[hashed..])).map_err(Refusal::Unread)?;
        if count == 0 && end > 0 {
            return Err(Refusal::Cut);
        }
        (hashed, here) = (here, here + count);
    }
    Ok(())
}

/// Adds these bytes to the hash, [`PIECE`] by piece.
pub(crate) fn adds<'h>(hash: &'h mut Sha256, bytes: &'h [u8]) -> impl FnMut() -> bool + 'h {
    let mut left = bytes;
    move || {
        let (now, rest) = left.split_at(left.len().min(PIECE));
        hash.update(now);
        left = rest;
        !left.is_empty()
    }
}
