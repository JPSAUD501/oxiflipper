// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;
use core::future::Future;

use oxiflipper_signal::Pulse;

use crate::{Ear, Fault, Late, Permit};

/// The pins that a contact key is held to. It is one wire that anybody can pull low, so whoever has it does one of these
/// at a time.
///
/// It is not a `dyn`, as the other ports are: a key answers in an interrupt, and which one it is has to be known there.
pub trait Contact {
    /// Pulls the wire once, and says whether it was high at the look. Without a look it says yes.
    fn pull(&mut self, pull: Pull) -> impl Future<Output = bool>;

    /// Is a key for whoever pulls the wire, until this is dropped.
    fn be<K: Answering + Send>(&mut self, permit: &impl Permit, key: &mut K) -> impl Future<Output = Infallible>;

    /// Is a key that talks by itself: it says all of these pulses, and lets go of the wire while one is high.
    fn talk(
        &mut self,
        permit: &impl Permit,
        pulses: &mut impl Iterator<Item = Pulse>,
    ) -> impl Future<Output = Result<(), Late>>;

    /// Hears the keys that talk by themselves.
    fn ear(&mut self) -> &mut dyn Ear;

    /// Why pin 1 has no 5 V, which it should have while this pulls the wire. It goes on without them, because most keys need
    /// none. One that does looks like no key at all, or one that cannot be written.
    fn fault(&self) -> Option<Fault>;
}

/// What the wire does next, in microseconds. It may stay high for longer than `rest` asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pull {
    /// Not at all when it is zero: this is only a look.
    pub low: u32,
    /// When to look at the wire, counted from when it was let go.
    pub look: Option<u32>,
    /// For how long nothing happens after that.
    pub rest: u32,
}

/// A key, as whoever pulls the wire sees it.
pub trait Answering {
    /// For how long to pull the wire too when somebody pulls it the next time, in microseconds.
    fn answer(&self) -> Option<u32>;

    /// The wire is high again after it was low for this long. Gives how long to wait then, and for how long to pull it.
    fn rose(&mut self, low: u32) -> Option<(u32, u32)>;

    /// Whether the next answer has to be there within 2 us, and not 15.
    fn is_fast(&self) -> bool;
}
