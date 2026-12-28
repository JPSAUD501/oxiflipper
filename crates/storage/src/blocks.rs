// SPDX-License-Identifier: GPL-3.0-only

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
}

/// A card, as numbered blocks.
///
/// Whoever implements this promises a few things, because the files stand on them:
///
/// - A block is written whole or not at all, also when the power goes.
/// - A call can be dropped at any point. Each of its blocks then has what it had or what it was to get, and the
///   next call works. A block that was written stays written before a later one.
/// - A card that lost its power is [`Fault::Gone`], also when it is there again, because it may have been in another
///   device meanwhile.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Blocks {
    /// Whether anybody else waits for the card. If not, nothing is done [in pieces](crate::Storage::in_pieces), and a
    /// program that has the card for itself is smaller.
    const IS_SHARED: bool = true;

    /// Finds the card that is in the slot now. After [`Fault::Gone`] nothing works until this did.
    async fn start(&mut self) -> Result<(), Fault>;
    fn count(&self) -> u32;
    /// The card says of itself that it is only to be read. Nothing is written to one that does, and it answers a write
    /// with [`Fault::Damaged`].
    fn is_locked(&self) -> bool {
        false
    }
    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault>;
    async fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault>;
    async fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault>;
}
