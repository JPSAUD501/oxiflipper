// SPDX-License-Identifier: GPL-3.0-only

use core::future::ready;

use crate::Error;

/// How many bytes a card reads or writes at a time.
pub const BLOCK: usize = 512;
pub type Block = [u8; BLOCK];

/// What can go wrong with the card itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// It is not in the slot, or it no longer answers.
    Gone,
    /// It answers, and says that it could not do it. The other blocks may be fine.
    Damaged,
    /// Nobody waits for the call any more, so it ended at the first place where it would have waited for the card. That
    /// says nothing about the card.
    Stopped,
}

/// A card, as numbered blocks. Its functions come back when the card is done.
///
/// Whoever implements this promises a few things, because the files stand on them:
///
/// - A block is written whole or not at all, also when the power goes.
/// - A call can end with [`Fault::Stopped`] at any point. Each of its blocks then has what it had or what it was to
///   get, and the next call works. A block that was written stays written before a later one.
/// - After [`Fault::Stopped`] every function gives it, until the call of the storage ends.
/// - A card that lost its power is [`Fault::Gone`], also when it is there again, because it may have been in another
///   device meanwhile.
pub trait Blocks {
    /// Whether anybody else waits for the card. If not, nothing is done [in pieces](crate::Volume::in_pieces), and a
    /// program that has the card for itself is smaller.
    const IS_SHARED: bool = true;

    /// Runs a call of the storage, and is ready when that came back. Whoever has others that go on while the card works says
    /// here how. When this is dropped before its end, the call ends with [`Fault::Stopped`], and before anything that it
    /// borrowed is gone.
    ///
    /// Without this the call just runs, and whoever asked for it waits.
    fn run<T>(work: impl FnOnce() -> T) -> impl Future<Output = T> {
        async { work() }
    }

    /// Comes before each call, where it can wait for as long as it takes. What it gives is dropped after the call. It is
    /// for blocks that somebody else has to lend.
    fn lend(&self) -> impl Future<Output = Result<impl Sized + use<Self>, Error>> + use<Self> {
        ready(Ok(()))
    }

    /// Finds the card that is in the slot now. After [`Fault::Gone`] nothing works until this did.
    fn start(&mut self) -> Result<(), Fault>;
    fn count(&self) -> u32;
    /// The card says of itself that it is only to be read. Nothing is written to one that does, and it answers a write
    /// with [`Fault::Damaged`].
    fn is_locked(&self) -> bool {
        false
    }
    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault>;
    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault>;
    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault>;
}
